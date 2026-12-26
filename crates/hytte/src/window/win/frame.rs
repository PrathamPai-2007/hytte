//! Frames: relayout after a change, drawing, rebuilding the GPU renderer, hits.

use super::*;
use crate::ui_state::Tone;

impl Ui {
    pub(super) fn after_model_change(&mut self, hwnd: HWND) {
        let now = Instant::now();
        let wall = crate::timer::now_ms();
        if let Some(kind) = self.model.finish_timer(wall, now) {
            if kind == crate::timer::TimerKind::Focus {
                self.model.focus_summary = self.model.held.take_summary();
                if !self.cfg.general.after_focus.is_empty() {
                    let name = self.cfg.general.after_focus.clone();
                    self.run_flow(&name, true);
                }
                self.model.inbox.last_focus =
                    self.model.inbox.focus_start.take().map(|from| (from, now));
            }
            let t = &self.cfg.timer;
            self.model.timer_break = crate::timer::break_minutes(
                self.model.focus_done,
                t.rounds,
                t.break_min,
                t.long_break_min,
            );
            self.model.timer_panel = false;
            self.model.save_timers();
        }
        if self.model.finish_countdowns(wall, now) {
            self.model.save_timers();
        }
        // 1 Hz redraw for the fuse, only while a timer runs; no timer = no wake-ups.
        match &self.model.timer {
            Some(t) if t.paused_ms.is_none() => unsafe {
                // A Focus line on a bare pill moves a pixel every few seconds: no need to redraw
                // it every one. (A bubble clock or an open pane still wants the second.)
                let quiet = t.kind == crate::timer::TimerKind::Focus
                    && matches!(self.anim.scene, Scene::Idle | Scene::Sentinel);
                let step = if quiet {
                    (t.total_ms / 100).clamp(1000, 30_000)
                } else {
                    1000
                };
                SetTimer(
                    Some(hwnd),
                    T_TIMER,
                    t.remaining_ms(wall).min(step) as u32 + 15,
                    None,
                );
            },
            _ => unsafe {
                let _ = KillTimer(Some(hwnd), T_TIMER);
            },
        }
        self.model.set_idle(input_idle(), now);
        use crate::config::Delivery;
        let reminders = self.model.jot.take_reminders(wall);
        self.model.jot_dirty |= !reminders.is_empty();
        let route = self
            .cfg
            .notifications
            .route(self.cfg.notifications.reminders, self.model.holding());
        for (id, text) in reminders.into_iter().filter(|_| route != Delivery::Mute) {
            let text: String = text.chars().take(160).collect();
            self.model.inbox.record(crate::ui_state::Outcome::new(
                crate::ui_state::OutcomeKey::Reminder(id),
                text.clone(),
                "To-do reminder",
                Tone::Info,
                now,
            ));
            if route == Delivery::Interrupt {
                let mut chip = Chip::new(format!("To-do reminder\n{text}"), now);
                chip.prio = crate::ui_state::Prio::Alert;
                self.model.push_chip(chip, now);
            }
        }
        let mut next = self.model.expire(now);
        self.focus_dnd();
        // Break reminders: only when nothing is in the way; a due one waits for the way to clear.
        let clear = !self.model.holding()
            && !self.quiet()
            && !self.hidden()
            && !(self.model.cam || self.model.mic)
            && self.model.chip.is_none()
            && self.model.timer_done.is_none()
            && self.model.nudge.is_none()
            && !self.model.drop_over
            // The pill is in use right now: the nudge waits.
            && self.model.typing.is_none()
            && self.kb.is_none()
            && !self.hover;
        if let Some(kind) = self.breaks.tick(now, input_idle(), clear) {
            self.model.nudge = Some(crate::ui_state::Nudge { kind, since: now });
            next = self.model.expire(now);
        }
        let idle = input_idle();
        for d in [
            self.breaks.next_deadline(now),
            self.breaks.away_deadline(now, idle),
        ]
        .into_iter()
        .flatten()
        {
            next = Some(next.map_or(d, |n| n.min(d)));
        }
        // A field only keeps focus while its pane is the one showing.
        if let Some(f) = self.model.typing {
            let owner = typing::field_panel(f);
            let owns_focus = if f == crate::ui_state::Field::Preset {
                self.model.preset_edit.is_some()
                    && self.model.scene(self.hover, self.hidden()) == Scene::ExpTimer
            } else {
                self.model.panel() == owner
            };
            if !owns_focus {
                self.end_keyboard(false);
            }
        }
        if self.model.jot_dirty {
            self.save_notes();
        }
        // A calendar heads-up that has come due becomes a card (never over another one).
        // Switched off in settings: a due heads-up is dropped, not saved for later.
        let calendar = self.cfg.calendar.enabled;
        if let Some(ev) = self.model.calendar_due(now).filter(|_| calendar) {
            let route = self
                .cfg
                .notifications
                .route(self.cfg.notifications.meetings, self.model.holding());
            let text =
                crate::calendar::summary(&ev.subject, ev.start_ms, crate::timer::now_ms() as i64);
            if route != Delivery::Mute {
                self.model.inbox.record(crate::ui_state::Outcome::new(
                    crate::ui_state::OutcomeKey::Meeting(ev.start_ms),
                    text.clone(),
                    "Meeting reminder",
                    Tone::Info,
                    now,
                ));
            }
            let mut c = Chip::new(text, now);
            c.prio = crate::ui_state::Prio::Alert;
            c.key = Some("calendar".into());
            c.tone = crate::ui_state::Tone::Info;
            c.hold = Duration::from_secs(60);
            if let Some(url) = ev.url {
                c.extra = vec![("Join".into(), ChipAction::OpenUrl(url))];
            }
            if route == Delivery::Interrupt {
                self.model.push_chip(c, now);
            }
        }
        let inbox_deadline = self.model.inbox.expire(now, wall);
        if self.model.inbox.dirty {
            if let Err(err) = self.model.inbox.save_history(
                self.cfg.panes.inbox_history,
                self.cfg.panes.inbox_keep_errors,
            ) {
                self.model.inbox.dirty = false;
                crate::logging::line(&format!("Inbox history: {err}"));
                self.save_warning("Could not save Inbox history", ChipAction::RetryInbox);
            }
        }
        if self.model.chip.is_none() && !self.asks.is_empty() {
            // The front ask timed out (its agent asked in the terminal): show the next one.
            self.show_ask(now);
            next = self.model.expire(now);
        }
        if self.model.chip.is_none() && self.update_offer.is_some() {
            self.show_update(now);
            next = self.model.expire(now);
        }
        if self.model.chip.is_none() && !self.model.cards.is_empty() && !self.paused && !self.gaming
        {
            self.model.show_card(now);
            next = self.model.expire(now);
        }
        // The welcome tour: on the next hover, when nothing else wants the pill.
        if self.welcome.is_some()
            && self.hover
            && self.model.chip.is_none()
            && self.model.cards.is_empty()
            && self.asks.is_empty()
            && self.update_offer.is_none()
            && !self.model.holding()
            && !self.quiet()
            && !self.hidden()
            && !(self.model.cam || self.model.mic)
            && self.model.typing.is_none()
            && self.model.timer_done.is_none()
            && self.model.nudge.is_none()
        {
            self.show_welcome(now);
            next = self.model.expire(now);
        }
        if let Some(deadline) = inbox_deadline {
            next = Some(next.map_or(deadline, |n| n.min(deadline)));
        }
        if let Some(wait) = self
            .model
            .countdowns
            .iter()
            .filter(|entry| entry.timer.paused_ms.is_none())
            .map(|entry| entry.timer.remaining_ms(wall))
            .min()
        {
            let scene = self.model.scene(self.hover, self.hidden());
            let visible = matches!(
                scene,
                Scene::Idle | Scene::CompactTask | Scene::CompactMedia
            ) || (self.model.timer_view == crate::ui_state::TimerView::Countdowns
                && scene == Scene::ExpTimer);
            let deadline = now + Duration::from_millis(if visible { wait.min(1000) } else { wait });
            next = Some(next.map_or(deadline, |n| n.min(deadline)));
        }
        if self.model.timer_view == crate::ui_state::TimerView::Stopwatch
            && self.model.stopwatch.running()
            && self.model.scene(self.hover, self.hidden()) == Scene::ExpTimer
        {
            let elapsed = self.model.stopwatch.elapsed(now);
            let deadline = now + Duration::from_millis(1000 - u64::from(elapsed.subsec_millis()));
            next = Some(next.map_or(deadline, |n| n.min(deadline)));
        }
        let currency_query = (self.model.panel() == Panel::Search)
            .then(|| crate::render::search::currency_query(&self.model))
            .flatten();
        self.model.currency_lookup.update(currency_query, now);
        if let Some((generation, query)) = self.model.currency_lookup.start(now) {
            let shared = self.shared.clone();
            std::thread::spawn(move || {
                crate::proc::eco_thread();
                push_event(&shared, UiEvent::CurrencyResult(generation, query.fetch()));
            });
        }
        if let Some(deadline) = self.model.currency_lookup.deadline() {
            next = Some(next.map_or(deadline, |n| n.min(deadline)));
        }
        // A card that expired or was dismissed answers its waiting script with a hang-up.
        let model = &self.model;
        self.card_waits.retain(|(id, _)| model.has_card(id));
        match next {
            Some(next) => unsafe {
                let ms = next.saturating_duration_since(now).as_millis() + 20;
                // SetTimer accepts at most USER_TIMER_MAXIMUM; wake and recheck
                // longer deadlines rather than wrapping the delay.
                SetTimer(Some(hwnd), T_EXPIRE, ms.min(0x7fff_ffff) as u32, None);
            },
            None => unsafe {
                let _ = KillTimer(Some(hwnd), T_EXPIRE);
            },
        }
        self.sync_ring();
        // Keep awake: held by this thread, released by Windows if Hytte exits.
        let awake = self.model.awake.active(now);
        if awake != self.awake_on {
            self.awake_on = awake;
            use windows::Win32::System::Power::{
                SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
            };
            let flags = if awake {
                ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
            } else {
                ES_CONTINUOUS
            };
            unsafe { SetThreadExecutionState(flags) };
        }
        self.request_thumbs();
        self.layout();
        // `nav` only applies to the layout it was set for.
        self.anim.nav = 0.0;
        self.kick();
        self.weather_refresh();
        self.ask_refresh();
        self.script_refresh(hwnd);
        self.sleep_tick(now);
        self.lyrics_tick();
    }

    pub(super) fn frame(&mut self, hwnd: HWND) {
        let now = Instant::now();
        if self.monitor_follow_pending && self.follow_monitor() {
            self.evaluate_fullscreen(hwnd);
        }
        let gap = now.saturating_duration_since(self.last);
        // The ticker paces on vblank: use DWM's own clock so dt is a whole number of refresh
        // periods instead of scheduler-jittered wall time.
        // The pace that timed this frame's gap (it may change below, for the next one).
        let paced = self.shared.stride.load(Ordering::Relaxed);
        let vb = VBLANK.load(Ordering::Relaxed);
        let dt = vblank_dt(self.prev_vblank, vb)
            .map_or(gap.as_secs_f32(), |d| d as f32)
            .min(0.05);
        self.prev_vblank = vb;
        self.last = now;
        self.place_watch();
        self.layout();
        let speed = match self.cfg.general.animation.as_str() {
            "calm" => 0.7,
            "snappy" => 1.4,
            _ => 1.0,
        } / slowmo();
        let dt_anim = (dt * speed) as f64;
        let mut moving = self.anim.step(dt_anim);
        // The idle pill fades towards `idle_opacity` and back when it is pointed at.
        let idle = self.anim.scene == Scene::Idle && self.kb.is_none() && !self.inside;
        let dim_to = self.cfg.general.body_opacity(idle);
        self.dim.set_target(dim_to as f64);
        if self.anim.reduce {
            self.dim.snap();
        }
        moving |= self.dim.advance(dt_anim);
        self.model.body_alpha = self.dim.pos.clamp(0.2, 1.0) as f32;

        // Visibility: fade out then hide; show before fading in.
        let want_hidden = self.hidden();
        if !want_hidden && !self.shown {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            self.shown = true;
        }
        let faded_out = want_hidden && self.anim.vis.pos < 0.01;
        if faded_out && self.shown {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            self.shown = false;
        }
        if self.shown {
            let crop = self.crop();
            let origin = self.origin_for(crop);
            self.origin = origin;
            self.crop_w = crop.w_log;
            // Files dragged to a moved pill arm the drop zone around where it is.
            self.set_zone(origin.0 + crop.w_px / 2);
            let fr = Frame {
                model: &self.model,
                anim: &self.anim,
                now,
                dt: dt_anim as f32,
                mouse: self.mouse_logical(),
                pressed: shows_pressed(self.pressed, self.press_at, now),
                light: self.light,
                accent: accent_for(self.accent, self.light),
                focus: self.kb.and(self.kb_focus),
                armed: self.armed,
                ringing: self.ringing,
                caret_on: self.caret_on,
            };
            let heading = self
                .rend
                .plan(
                    self.anim.rect.w.target as f32,
                    self.anim.rect.h.target as f32,
                    self.armed,
                    self.anim.bubble_room(),
                    self.glowing(),
                )
                .clip;
            let focused_inbox_action = (self.anim.scene == Scene::ExpInbox)
                .then(|| {
                    self.kb_focus
                        .and_then(|i| self.hits.get(i))
                        .map(|hit| hit.action.clone())
                })
                .flatten();
            self.rend.draw(&fr, crop, &mut self.hits);
            if let Some(action) = focused_inbox_action {
                let index = self.hits.iter().position(|hit| hit.action == action);
                if self.kb_focus != index {
                    self.kb_focus = index;
                    moving = true;
                }
            }
            if self.model.drop_over {
                let mut targets = [None; 2];
                let mut index = 0;
                for hit in &self.hits {
                    if let Action::DropTarget(op) = hit.action {
                        let (l, t, r, b) = hit.rect;
                        if self.anim.rect.h.pos < b as f64 || self.anim.content() < 0.75 {
                            continue;
                        }
                        targets[index] = Some(dnd::DropHit {
                            rect: (
                                origin.0 as f32 + l * self.scale,
                                origin.1 as f32 + t * self.scale,
                                origin.0 as f32 + r * self.scale,
                                origin.1 as f32 + b * self.scale,
                            ),
                            op,
                        });
                        index += 1;
                        if index == targets.len() {
                            break;
                        }
                    }
                }
                *self.shared.drop_targets.lock().unwrap() = targets;
            }
            let drawn = now.elapsed().as_micros() as u32;
            // A value the scene eases (hover, press, a bar) keeps the clock at the refresh rate.
            moving |= self.rend.tweening();
            let a = (self.anim.vis.pos.clamp(0.0, 1.0) * 255.0).round() as u8;
            self.rend
                .present(hwnd, crop, origin.0, origin.1, a, heading);
            if let Some((start, received, trigger, playing)) = self.media_timing.take() {
                crate::logging::line(&format!(
                    "media: playing={playing} via={trigger} check_to_ui={}ms check_to_frame={}ms scene={:?}",
                    received.duration_since(start).as_millis(), start.elapsed().as_millis(),
                    self.anim.scene
                ));
            }
            if self.rend.lost() && self.gpu_retry == 0 {
                // Driver reset or adapter removed: rebuild the GPU pipeline and redraw.
                crate::logging::line("gpu renderer: device lost, rebuilding");
                self.rebuild_gpu(hwnd);
            }
            // Skip the first frame after idle: its gap is the idle time, not a frame.
            if gap.as_millis() < 100 {
                self.perf.record(
                    paced,
                    refresh_hz(),
                    gap.as_micros() as u32,
                    drawn,
                    now.elapsed().as_micros() as u32,
                );
            } else {
                self.perf.skip();
            }
        }
        // A hovered label scrolling (`Renderer::label`) runs only while it is hovered.
        let ambient = !self.anim.reduce
            && self.shown
            && (self.model.ambient(self.anim.scene, now) || self.rend.wants_frames());
        let sh = &self.shared;
        // A spring gets every vblank. Ambient motion gets fewer: more of them while the pill
        // is open or pointed at (someone is looking), fewer on a collapsed one.
        let open = self.inside
            || !matches!(
                self.anim.scene,
                Scene::Idle | Scene::CompactTask | Scene::CompactMedia | Scene::Sentinel
            );
        let every = if moving {
            1
        } else if open {
            stride(refresh_hz(), AMBIENT_OPEN_HZ)
        } else if self.anim.scene == Scene::CompactTask
            && !legacy_pacing_benchmark()
            && self
                .model
                .primary()
                .is_some_and(|task| task.running() && !task.needs_input())
        {
            stride(refresh_hz(), AMBIENT_BACKGROUND_TASK_HZ)
        } else {
            stride(refresh_hz(), AMBIENT_COLLAPSED_HZ)
        };
        sh.stride.store(every, Ordering::Relaxed);
        sh.animating.store(moving || ambient, Ordering::SeqCst);
        if !(moving || ambient) {
            // Settled: give the pages back once it has stayed that way.
            unsafe {
                SetTimer(Some(hwnd), T_TRIM, TRIM_MS, None);
            }
        }
    }

    /// Rebuild a lost GPU pipeline. On failure (driver mid-update, adapter gone) retry on
    /// `T_GPU` with backoff instead of hammering the driver every frame.
    pub(super) fn rebuild_gpu(&mut self, hwnd: HWND) {
        match self.rend.rebuild_gpu(hwnd) {
            Ok(()) => {
                self.gpu_retry = 0;
                self.thumb_req.clear();
                self.kick();
            }
            Err(e) => {
                self.gpu_retry = (self.gpu_retry * 2).clamp(1_000, 30_000);
                crate::logging::line(&format!(
                    "gpu renderer: rebuild failed: {e}; retry in {} ms",
                    self.gpu_retry
                ));
                unsafe {
                    SetTimer(Some(hwnd), T_GPU, self.gpu_retry, None);
                }
            }
        }
    }

    pub(super) fn hit_at(&self) -> Option<&Hit> {
        let (mx, my) = self.mouse_logical()?;
        self.hits
            .iter()
            .rev()
            .find(|h| mx >= h.rect.0 && mx <= h.rect.2 && my >= h.rect.1 && my <= h.rect.3)
    }
}

/// `HYTTE_SLOWMO=<n>`: every animation runs `n` times slower, for looking at motion closely.
fn slowmo() -> f32 {
    static S: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *S.get_or_init(|| {
        std::env::var("HYTTE_SLOWMO")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|n| *n >= 1.0)
            .unwrap_or(1.0)
    })
}
