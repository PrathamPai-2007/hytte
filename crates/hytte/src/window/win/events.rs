//! Draining `UiEvent`s into the model, and applying a changed config.

use super::forecast::WIDE_OFFER_MS;
use super::*;
use crate::ui_state::Tone;

impl Ui {
    pub(super) fn handle_events(&mut self, hwnd: HWND) {
        let now = Instant::now();
        if self.model.holding() {
            self.model.inbox.focus_start.get_or_insert(now);
        }
        let events: Vec<UiEvent> = std::mem::take(&mut *self.shared.pending.lock().unwrap());
        for event in events {
            let e = match event {
                UiEvent::DownloadEvent(generation, event) => {
                    if !crate::downloads::is_current(generation) {
                        continue;
                    }
                    *event
                }
                event => event,
            };
            match e {
                UiEvent::CurrencyResult(generation, result) => {
                    self.model.currency_lookup.finish(generation, result);
                }
                UiEvent::BackupChooser(mode) => self.backup_dialog(hwnd, mode),
                UiEvent::BackupResult(result, success) => {
                    let mut chip = Chip::new(
                        if success {
                            "Backup operation complete"
                        } else {
                            "Backup operation failed"
                        },
                        now,
                    );
                    chip.note = result
                        .lines()
                        .next()
                        .map(|line| line.chars().take(80).collect());
                    chip.copy = Some(result);
                    chip.hold = Duration::from_secs(45);
                    chip.tone = if success { Tone::Done } else { Tone::Warn };
                    self.model.interrupt(chip, now);
                }
                UiEvent::DownloadEvent(..) => {}
                UiEvent::DownloadProblem(error) => {
                    crate::logging::line(&format!("Downloads: {error}"));
                    let mut chip = Chip::new("Downloads folder unavailable · retrying", now);
                    chip.tone = crate::ui_state::Tone::Warn;
                    self.model.push_chip(chip, now);
                }
                UiEvent::ReplayWelcome => {
                    self.welcome = Some((crate::welcome::Tour::Intro, 0));
                    self.model.peek(Panel::Home, now + Duration::from_secs(10));
                    self.hover = true;
                    let already_showing = self.model.chip.as_ref().is_some_and(|chip| {
                        chip.extra.iter().any(|(_, action)| {
                            matches!(action, ChipAction::Welcome(_) | ChipAction::WelcomeSkip)
                        })
                    });
                    if already_showing {
                        self.model.dismiss_chip();
                    }
                }
                UiEvent::Brightness(seq, reading) => self.receive_brightness(seq, reading),
                UiEvent::Task(mut u) => {
                    // The pane a row lives in is known only once it is in the model.
                    let mut peek_for_input = None;
                    let agent_row =
                        matches!(&u, crate::tasks::TaskUpdate::Upsert(s) if s.source == "agent");
                    if let crate::tasks::TaskUpdate::Upsert(s) = &mut u {
                        // Downloads switched off in settings: its watcher may still run.
                        if s.source == "download" && !self.cfg.downloads.enabled {
                            continue;
                        }
                        if s.source == "shell"
                            && s.delay_ms == 0
                            && s.event == hytte_proto::TaskEvent::Start
                        {
                            s.delay_ms = self.cfg.shell.threshold_ms;
                        }
                        if s.event == hytte_proto::TaskEvent::NeedsInput {
                            let until = now + Duration::from_secs(self.cfg.agent.peek_secs);
                            peek_for_input = Some(until);
                            // An agent waiting on you shows even over a maximised terminal.
                            self.model.force_until = Some(until);
                            self.agent_notification_sound();
                        }
                    }
                    // First sight of a task with an owner: remember which terminal tab it ran in.
                    if let crate::tasks::TaskUpdate::Upsert(s) = &u {
                        if let (Some(pid), false) =
                            (s.pid, self.model.tasks.iter().any(|t| t.id == s.task_id))
                        {
                            let _ = self
                                .tabs
                                .send(crate::tabs::Cmd::Snap(s.task_id.clone(), pid));
                        }
                    }
                    let finished = match &u {
                        crate::tasks::TaskUpdate::Upsert(s)
                            // DownloadDone records the file and counts it in the focus recap.
                            if s.source != "download" && matches!(
                                s.event,
                                hytte_proto::TaskEvent::Done | hytte_proto::TaskEvent::Failed
                            ) && !self
                                .model
                                .tasks
                                .iter()
                                .any(|t| t.id == s.task_id && t.event == s.event) =>
                        {
                            Some((s.task_id.clone(), s.event == hytte_proto::TaskEvent::Failed))
                        }
                        _ => None,
                    };
                    self.model.apply_task(u, now);
                    if peek_for_input.is_some()
                        && agent_row
                        && (self.model.panes.tasks || self.model.panes.agents)
                    {
                        self.model.inbox.unread = true;
                    }
                    let pane = if agent_row {
                        self.model.agent_panel()
                    } else {
                        Panel::Tasks
                    };
                    if let Some(until) = peek_for_input.filter(|_| !self.model.browsing) {
                        self.model.peek(pane, until);
                    }
                    // Open the pill on the result, unless the task was hidden (a short
                    // shell command, or Ctrl-C) and so never made it into the list.
                    let secs = self.cfg.general.finish_peek_secs;
                    let shown = finished
                        .as_ref()
                        .is_some_and(|(id, _)| self.model.inbox_task(id).is_some());
                    if let (true, Some((id, failed))) = (shown, &finished) {
                        use crate::config::Delivery;
                        let rule = if *failed {
                            self.cfg.notifications.failed
                        } else {
                            self.cfg.notifications.completed
                        };
                        let route = self.cfg.notifications.route(rule, self.model.holding());
                        if route == Delivery::Mute {
                            continue;
                        }
                        self.model.task_outcome(id, now);
                        if route == Delivery::Interrupt
                            && !agent_row
                            && !self.quiet()
                            && !self.gaming
                        {
                            crate::timer::play_wav(&self.cfg.notifications.task_sound_file, false);
                        }
                        if self.model.holding() {
                            // A Focus session: counted, told when it ends.
                            if *failed {
                                self.model.held.failed += 1;
                            } else {
                                self.model.held.done += 1;
                            }
                        } else if route == Delivery::Interrupt && secs > 0 && !self.model.browsing {
                            self.model.peek(pane, now + Duration::from_secs(secs));
                        }
                    }
                }
                UiEvent::Ports(p, parents) => self.model.set_ports(p, parents),
                UiEvent::TaskGone(id) => self.model.remove_task(&id),
                UiEvent::Calendar(ev) => self.model.set_calendar(
                    ev,
                    crate::timer::now_ms() as i64,
                    self.cfg.calendar.lead_min as i64 * 60_000,
                    now,
                ),
                UiEvent::DownloadDone { name, path } => {
                    use crate::config::Delivery;
                    let route = self
                        .cfg
                        .notifications
                        .route(self.cfg.notifications.downloads, self.model.holding());
                    if self.cfg.downloads.enabled && route != Delivery::Mute {
                        self.model.download_outcome(&name, &path, now);
                        if self.model.holding() {
                            self.model.held.downloads += 1;
                        }
                        if route == Delivery::Interrupt {
                            let mut c = Chip::new(format!("{name} finished downloading"), now);
                            c.prio = crate::ui_state::Prio::Alert;
                            c.key = Some(format!("download:{}", path.display()));
                            c.open = Some(path.clone());
                            c.extra = vec![("Shelve".into(), ChipAction::Shelve(path))];
                            self.model.push_chip(c, now);
                        }
                    }
                }
                UiEvent::Hog(alert) => {
                    use crate::config::Delivery;
                    let exe = alert.exe.to_ascii_lowercase();
                    let route = self
                        .cfg
                        .notifications
                        .route(self.cfg.notifications.resources, self.model.holding());
                    if route == Delivery::Mute || self.model.hog_ignore.contains(&exe) {
                        continue;
                    }
                    let text = alert.summary();
                    self.model.inbox.record(crate::ui_state::Outcome::new(
                        crate::ui_state::OutcomeKey::ResourceWarning(exe.clone()),
                        text.clone(),
                        "Resource warning",
                        Tone::Warn,
                        now,
                    ));
                    if self.model.holding() {
                        self.model.held.warnings += 1;
                    }
                    if route == Delivery::Interrupt {
                        let mut chip = Chip::new(text, now);
                        chip.prio = crate::ui_state::Prio::Alert;
                        chip.key = Some(format!("hog:{exe}"));
                        chip.tone = Tone::Warn;
                        chip.hold = Duration::from_secs(20);
                        chip.extra = vec![
                            (
                                "Kill".into(),
                                ChipAction::KillPid(alert.pid, alert.exe.clone()),
                            ),
                            ("Ignore".into(), ChipAction::IgnoreExe(alert.exe)),
                        ];
                        self.model.push_chip(chip, now);
                    }
                }
                UiEvent::ShelfWrite(job, reply) => self.stage_shelf(job, Some(reply)),
                UiEvent::ShelfWriteStaged(staged, reply) => {
                    if self.shelf_load_failed && self.cfg.shelf.persist {
                        self.save_shelf();
                    }
                    let before = self.model.shelf.len();
                    let message = if self.paused || self.gaming {
                        crate::shelf::discard_staged(&staged);
                        "The pill is paused or in game mode"
                    } else if self.shelf_load_failed && self.cfg.shelf.persist {
                        crate::shelf::discard_staged(&staged);
                        "Could not open the Shelf. Check shelf.json"
                    } else if self.add_staged(staged, now) == 0 {
                        "Nothing added. The Shelf is full, the item is already there, or the source could not be read or copied"
                    } else if self.shelf_save_failed {
                        let rejected = self.model.shelf.split_off(before);
                        crate::shelf::discard_staged(&rejected);
                        "Could not save the Shelf"
                    } else {
                        "ok"
                    };
                    let _ = reply.send(message.into());
                }
                UiEvent::ShelfAdd(job) => self.stage_shelf(job, None),
                UiEvent::ShelfStaged(staged) => {
                    if crate::shelf::take_too_big() {
                        let mb = crate::shelf::COPY_LIMIT / (1024 * 1024);
                        let mut c =
                            Chip::new(format!("Too big to copy to the shelf (limit {mb} MB)"), now);
                        c.tone = crate::ui_state::Tone::Warn;
                        self.model.interrupt(c, now);
                    }
                    self.add_staged(staged, now);
                }
                UiEvent::Screenshot(it) => {
                    let path = it.path.clone();
                    if self.add_staged(vec![it], now) > 0 {
                        self.track_shot(hwnd, path, now);
                    }
                }
                UiEvent::Thumb(id, bmp) => {
                    if let Some(b) = bmp {
                        self.rend.set_thumb(id, &b);
                    }
                }
                UiEvent::ShelfPreviewReady(request, image) => {
                    if let Some(preview) = self
                        .model
                        .shelf_preview
                        .as_mut()
                        .filter(|preview| preview.request == request)
                    {
                        if let Err(err) = &image {
                            crate::logging::line(&format!("Shelf preview: {err}"));
                        }
                        preview.image = Some(image);
                    }
                }
                UiEvent::ShelfCropSaved(request, result) => {
                    if let Some(preview) = self
                        .model
                        .shelf_preview
                        .as_mut()
                        .filter(|p| p.request == request)
                    {
                        preview.exporting = false;
                        if result.is_ok() {
                            preview.crop = None;
                            if self.anim.scene == Scene::ExpShelf {
                                self.kb_focus = None;
                            }
                        }
                    }
                    let chip = match result {
                        Ok(path) => {
                            let mut chip = Chip::new("Image copy saved", now);
                            chip.open = Some(path);
                            chip
                        }
                        Err(message) => {
                            let mut chip = Chip::new(message, now);
                            chip.tone = crate::ui_state::Tone::Warn;
                            chip
                        }
                    };
                    self.model.interrupt(chip, now);
                }
                UiEvent::ShelfCropCopied(request, result) => {
                    let Some(preview) = self
                        .model
                        .shelf_preview
                        .as_mut()
                        .filter(|preview| preview.request == request)
                    else {
                        continue;
                    };
                    preview.exporting = false;
                    let chip = match result.and_then(|bitmap| set_clipboard_bitmap(hwnd, &bitmap)) {
                        Ok(()) => Chip::new("Image copied to clipboard", now),
                        Err(message) => {
                            let mut chip = Chip::new(message, now);
                            chip.tone = crate::ui_state::Tone::Warn;
                            chip
                        }
                    };
                    self.model.interrupt(chip, now);
                }
                // Mid-seek, a late position update would yank the knob back.
                UiEvent::Media(mut m, started, trigger) => {
                    let playing = m.as_ref().is_some_and(|track| track.playing);
                    if playing != self.model.media.as_ref().is_some_and(|track| track.playing) {
                        self.media_timing = Some((started, Instant::now(), trigger, playing));
                    }
                    if self.scrubbing(&Action::Seek) {
                        if let (Some(old), Some(new)) = (&self.model.media, &mut m) {
                            if old.same_track(new) {
                                new.pos_ms = old.pos_ms;
                            }
                        }
                    }
                    self.model.apply_media(m, now)
                }
                UiEvent::MediaArt(track, art) => self.model.apply_cover(&track, art),
                UiEvent::MicMute(m) => self.model.mic_muted = m,
                // Mid-drag, a late notification for an earlier level would pull the bar back.
                UiEvent::Speaker(s) if !self.scrubbing(&Action::Volume) => self.model.speaker = s,
                UiEvent::Speaker(_) => {}
                UiEvent::Power(p) => self.model.set_power(p, now),
                UiEvent::Privacy(c, m, app) => {
                    // A brief card when something starts (not when it stops), unless a Focus
                    // session or quiet hours want silence.
                    let text = crate::ui_state::privacy_start(
                        (self.model.cam, self.model.mic),
                        (c, m),
                        app.as_deref(),
                    );
                    self.model.cam = c;
                    self.model.mic = m;
                    self.model.privacy_app = app;
                    if let Some(text) = text.filter(|_| {
                        self.cfg.moments.privacy && !self.model.holding() && !self.quiet()
                    }) {
                        let mut chip = Chip::new(text, now);
                        chip.tone = crate::ui_state::Tone::Info;
                        chip.hold = Duration::from_secs(3);
                        chip.prio = crate::ui_state::Prio::Alert;
                        chip.key = Some("privacy".into());
                        self.model.push_chip(chip, now);
                    }
                }
                UiEvent::ShelfCopied(paths) => {
                    // By reference whatever `[shelf] mode` says: a copy of everything you
                    // press Ctrl+C on would fill the disk.
                    let mut cfg = self.cfg.shelf.clone();
                    cfg.mode = "reference".into();
                    let existing = crate::shelf::paths(&self.model.shelf);
                    let room = crate::shelf::room(&cfg, &self.model.shelf);
                    let sh = self.shared.clone();
                    std::thread::spawn(move || {
                        let staged = crate::shelf::stage(&cfg, &paths, None, &existing, room);
                        if !staged.is_empty() {
                            push_event(&sh, UiEvent::ShelfStaged(staged));
                        }
                    });
                }
                UiEvent::Bluetooth { name, battery } => {
                    if !self.model.holding() && !self.quiet() {
                        let (text, note) = crate::bluetooth::card_text(&name, battery);
                        let mut chip = Chip::new(text, now);
                        chip.note = note;
                        chip.tone = crate::ui_state::Tone::Info;
                        chip.hold = Duration::from_secs(5);
                        chip.prio = crate::ui_state::Prio::Alert;
                        chip.key = Some(format!("bluetooth:{name}"));
                        self.model.push_chip(chip, now);
                    }
                }
                UiEvent::DropNote(text) => {
                    let saved = self
                        .model
                        .jot
                        .add(crate::jot::Kind::Note, &text, true, crate::timer::now_ms())
                        .is_some();
                    self.model.jot_dirty |= saved;
                    let mut chip = Chip::new(
                        if saved {
                            "Note saved"
                        } else {
                            "Could not save note"
                        },
                        now,
                    );
                    chip.prio = crate::ui_state::Prio::Card;
                    chip.tone = if saved { Tone::Info } else { Tone::Warn };
                    self.model.interrupt(chip, now);
                }
                UiEvent::DropQr(item) => {
                    if self.add_staged(vec![item], now) == 0 {
                        let mut chip = Chip::new("The Shelf is full", now);
                        chip.prio = crate::ui_state::Prio::Card;
                        chip.tone = crate::ui_state::Tone::Warn;
                        self.model.interrupt(chip, now);
                    }
                }
                UiEvent::BrowserImage(result) => {
                    let problem = match result {
                        Ok(item) => (self.add_staged(vec![item], now) == 0)
                            .then(|| "The Shelf is full".into()),
                        Err(problem) => Some(problem),
                    };
                    if let Some(problem) = problem {
                        let mut chip = Chip::new(problem, now);
                        chip.tone = Tone::Warn;
                        self.model.interrupt(chip, now);
                    }
                }
                UiEvent::BatchDone(r, dir) => {
                    self.model.shelf_batch_running = false;
                    let mut chip = Chip::new(r.summary, now);
                    chip.note = Some(dir.display().to_string());
                    if r.open.is_some() {
                        chip.extra
                            .push(("Open folder".into(), ChipAction::BatchFolder(dir)));
                    }
                    chip.extra
                        .push(("Details".into(), ChipAction::BatchDetails));
                    chip.copy = r.copy;
                    chip.prio = crate::ui_state::Prio::Card;
                    chip.hold = Duration::from_secs(45);
                    self.model.interrupt(chip, now);
                }
                UiEvent::DropDone(r) => {
                    self.anim.squash();
                    self.model.interrupt(
                        Chip {
                            open: r.open,
                            copy: r.copy,
                            prio: crate::ui_state::Prio::Card,
                            ..Chip::new(r.summary, now)
                        },
                        now,
                    );
                }
                UiEvent::SetClipboard(s) => set_clipboard(hwnd, &s),
                UiEvent::DragEnter(kind) => {
                    self.model.drop_over = true;
                    self.model.drop_kind = kind;
                    self.model.drop_hover = None;
                }
                UiEvent::DragHover(op) => self.model.drop_hover = op,
                UiEvent::DragLeave => {
                    self.model.drop_over = false;
                    self.model.drop_kind = crate::drop::DropKind::Keep;
                    self.model.drop_hover = None;
                }
                UiEvent::Config(cfg) => self.apply_config(*cfg),
                UiEvent::ConfigProblem(msg) => {
                    let mut c = Chip::new(msg, now);
                    c.tone = crate::ui_state::Tone::Warn;
                    c.hold = Duration::from_secs(12);
                    c.open = Some(crate::config::config_path());
                    self.model.interrupt(c, now);
                }
                UiEvent::Cmd(c, reply) => self.run_cmd(c, reply, now),
                UiEvent::Query(c, reply) => {
                    let _ = reply.send(self.model.answer_query(&c));
                }
                // The human already said yes, so an action with `confirm` doesn't ask again.
                UiEvent::ActionApproved(name, arg, reply) => {
                    let started = !self.paused
                        && !self.gaming
                        && self.run_named_with(&name, arg.as_deref(), true);
                    let _ = reply.send(started);
                }
                UiEvent::UpdateOffer { tag, note } => {
                    self.update_offer = Some((tag, note));
                    self.show_update(now);
                }
                UiEvent::CanAutoUpdate(reply) => {
                    let ready = self.cfg.general.check_updates
                        && self.cfg.general.auto_install_updates
                        && !self.gaming
                        && !self.paused
                        && self.model.timer.is_none()
                        && self.model.countdowns.is_empty()
                        && !self.model.stopwatch.running()
                        && self.model.stopwatch.elapsed(now).is_zero()
                        && self.model.pending_alarms.is_empty()
                        && !self.model.tasks.iter().any(|task| task.running());
                    let _ = reply.send(ready);
                }
                UiEvent::Forecast(r) => self.model.forecast_result(r, now),
                UiEvent::AiText(seq, card, t) => self.model.ai_text(seq, card, &t),
                UiEvent::AiDone(seq, card, r) => self.model.ai_done(seq, card, r, now),
                UiEvent::Ollama(s) => self.model.ollama_status(s),
                UiEvent::OllamaInstalled(b) => self.model.ask.installed = b,
                UiEvent::ModelSize(z) => self.model.ask.size = z,
                UiEvent::Pull(p) => self.model.pull_progress(&p),
                UiEvent::PullDone(r) => self.model.pull_done(r),
                UiEvent::Warm(r) => self.model.warm_done(r),
                UiEvent::Unload(r) => self.model.unload_done(r),
                UiEvent::Script(name, run) => self.model.script_done(&name, run, now),
                UiEvent::Packs(packs) => {
                    self.packs = packs;
                    self.packs_seen = true;
                    self.refresh_panes();
                    self.ask_packs(now);
                }
                UiEvent::ActionDone(key, run) => {
                    self.model.action_finished(&key);
                    let name = crate::ui_state::split_action_key(&key).0;
                    let timeout = self
                        .named_action(name)
                        .map_or(crate::config::ACTION_TIMEOUT, |a| a.timeout);
                    let how = match run.code {
                        Some(0) => "finished".to_string(),
                        Some(n) => format!("failed (exit {n})"),
                        None => "stopped or timed out".to_string(),
                    };
                    self.model.log_event(
                        "action_done",
                        name,
                        &format!("{how}: {}", run.text.lines().next().unwrap_or("")),
                    );
                    let c = crate::ui_state::action_card(name, &run, timeout, now);
                    self.model.interrupt(c, now);
                }
                UiEvent::Lyrics(key, r) => self.model.lyrics_result(key, r),
                UiEvent::Places(seq, q, r) if seq == self.place_seq => {
                    self.model.places_result(q, r);
                    // Nothing found: after two quiet seconds, offer the wider search.
                    if self.model.places.is_empty() && !self.model.places_err {
                        unsafe {
                            SetTimer(Some(hwnd), T_WIDE, WIDE_OFFER_MS, None);
                        }
                    }
                }
                UiEvent::Places(..) => {}
                UiEvent::WidePlaces(seq, q, r) if seq == self.place_seq => {
                    self.model.wide_result(q, r)
                }
                UiEvent::WidePlaces(..) => {}
                UiEvent::Notice(text, tone) => {
                    let mut c = Chip::new(text, now);
                    c.tone = tone;
                    self.model.interrupt(c, now);
                }
                // Nowhere to show it: dropping `reply` sends the agent to its terminal prompt now.
                UiEvent::Ask { .. } if self.paused || self.gaming => {}
                UiEvent::Ask {
                    id,
                    summary,
                    pid,
                    reply,
                } => {
                    // Urgent: it takes the chip over; a second agent's ask queues behind.
                    self.model.log_event("agent_ask", "", &summary);
                    let terminal = pid.and_then(|pid| {
                        let mut matches = self
                            .model
                            .tasks
                            .iter()
                            .filter(|t| t.is_agent() && t.pid == Some(pid));
                        let task = matches.next()?;
                        matches
                            .next()
                            .is_none()
                            .then(|| (task.id.clone(), task.started))
                    });
                    self.asks.push_back(super::actions::PendingAsk {
                        id,
                        summary,
                        arrival: now,
                        terminal,
                        reply,
                    });
                    self.show_ask(now);
                    self.agent_notification_sound();
                }
            }
        }
        self.after_model_change(hwnd);
    }

    fn agent_notification_sound(&self) {
        let sound = &self.cfg.agent.sound_file;
        if self.cfg.agent.sound
            && !self.quiet()
            && !self.ringing
            && !sound.eq_ignore_ascii_case("silent")
            && !crate::timer::play_wav(sound, false)
        {
            unsafe {
                let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
            }
        }
    }

    /// A live edit of `config.toml`. Most settings are read where they're used, so only
    /// state derived from the config needs refreshing. Lowering `[shelf] max_items` keeps
    /// the tiles already there and only limits new ones.
    pub(super) fn apply_config(&mut self, new: Config) {
        if new.panes.inbox_history != self.cfg.panes.inbox_history
            || new.panes.inbox_keep_errors != self.cfg.panes.inbox_keep_errors
        {
            self.model.inbox.dirty = true;
        }
        let hotkey_changed = new.general.hotkey != self.cfg.general.hotkey
            || new.general.monitor_hotkey != self.cfg.general.monitor_hotkey
            || new.general.note_hotkey != self.cfg.general.note_hotkey
            || new.general.search_hotkey != self.cfg.general.search_hotkey
            || new.general.capture_hotkey != self.cfg.general.capture_hotkey
            || new.ai.hotkey != self.cfg.ai.hotkey;
        if new.general.hide_from_capture != self.cfg.general.hide_from_capture {
            set_capture_hidden(
                HWND(HWND_ADDR.load(Ordering::Relaxed) as *mut _),
                new.general.hide_from_capture,
            );
            reference::capture_hidden(new.general.hide_from_capture);
        }
        if new.general.autostart != self.cfg.general.autostart {
            crate::config::ensure_autostart(new.general.autostart);
        }
        if new.ports != self.cfg.ports {
            crate::ports::reconfigure(new.ports.clone());
        }
        if new.hog != self.cfg.hog {
            crate::ports::reconfigure_hog(new.hog.clone());
        }
        if new.downloads != self.cfg.downloads {
            self.model.tasks.retain(|t| t.source != "download");
            crate::downloads::reconfigure(new.downloads.clone());
        }
        if new.calendar.enabled {
            crate::calendar::start();
        }
        crate::update::configure(&new.general);
        self.model.ignore = ignore_list(&new);
        self.light = theme_is_light(&new.general.theme);
        self.model.adaptive_glow = new.general.adaptive_glow;
        self.model.compact_music_indicator = new.general.compact_music_indicator;
        self.model.compact_minimal = new.general.compact_minimal;
        self.model.idle_width = new.general.idle_width;
        self.model.finish_peek = Duration::from_secs(new.general.finish_peek_secs);
        self.model.glow_gain = new.general.glow_gain();
        self.model.body_alpha = new.general.pill_opacity.clamp(0.4, 1.0);
        self.model.home_tiles = new.general.layout().map(|(_, v)| v.to_owned());
        self.model.profile = new.general.profile.clone();
        self.model.flows = crate::config::Flow::choices(&new);
        self.model.task_rows = new.general.task_rows;
        self.model.agent_quiet = Duration::from_secs(new.agent.quiet_after_secs);
        self.model.pin_button = new.general.pin_button;
        if !new.general.pin_button {
            self.model.pinned = false;
        }
        self.model.notifications = Some(new.notifications.clone());
        self.model.focus_presets.clone_from(&new.timer.presets);
        self.model.screenshot_lifetime = Duration::from_secs(new.shelf.screenshot_secs);
        self.model.rounds = new.timer.rounds;
        self.model.apply_ai(&new.ai);
        self.model.apply_panes(&new.panes);
        self.model.skin = crate::skin::Skin::from_name(&new.general.skin);
        self.model.lyrics_on = new.media.lyrics;
        self.model.lyrics_still = !new.media.lyrics_live;
        self.breaks.configure(break_minutes(&new), Instant::now());
        self.model.imperial = crate::weather::imperial(&new.weather.units);
        let monitor_changed = new.general.monitor != self.cfg.general.monitor
            || new.general.pill_scale != self.cfg.general.pill_scale;
        let general = new.general != self.cfg.general;
        let screenshot_timer_changed = new.shelf.screenshot_secs != self.cfg.shelf.screenshot_secs;
        crate::settings_win::refresh(&new);
        crate::bluetooth::configure(new.moments.bluetooth, None);
        self.model
            .apply_clipboard(new.clipboard.history, new.clipboard.expire_secs);
        if self.ringing && new.timer.sound_file != self.cfg.timer.sound_file {
            crate::timer::ring(false, "");
            self.ringing = false;
        }
        self.cfg = new;
        if screenshot_timer_changed {
            self.arm_shots(HWND(HWND_ADDR.load(Ordering::Relaxed) as *mut _));
        }
        self.refresh_panes();
        if hotkey_changed {
            self.register_hotkey(HWND(HWND_ADDR.load(Ordering::Relaxed) as *mut _));
        }
        if monitor_changed {
            self.refresh_monitor();
        }
        if general {
            self.evaluate_fullscreen(HWND(HWND_ADDR.load(Ordering::Relaxed) as *mut _));
        }
    }
}
