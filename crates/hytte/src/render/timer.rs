//! The Timer pane and the timer-done card.

use super::*;

pub(super) fn status_color(timer: &crate::timer::Timer, wall: u64) -> [f32; 3] {
    if timer.paused_ms.is_some() {
        AMBER
    } else if timer.remaining_ms(wall) < 60_000 {
        RED
    } else if timer.frac(wall) <= 0.2 {
        AMBER
    } else {
        BLUE
    }
}

impl Renderer {
    /// Hairline fuse along the bottom edge: burns down right to left, ember at the head.
    pub(super) fn timer_filament(
        &self,
        t: &crate::timer::Timer,
        w: f32,
        h: f32,
        centre: bool,
        lock: f32,
    ) {
        let wall = crate::timer::now_ms();
        let frac = t.frac(wall);
        let col = status_color(t, wall);
        // Collapsed and empty: the fuse replaces the idle grey dash, in the middle of the pill.
        let (x0, y, side) = if centre {
            (20.0, h / 2.0, 20.0 + lock)
        } else {
            (14.0, h - 2.0, 14.0)
        };
        let len = (w - x0 - side).max(1.0);
        let head = x0 + len * frac;
        unsafe { self.rt.SetTransform(&mat(self.scale, self.ox.get(), 0.0)) };
        self.line((x0, y), (x0 + len, y), color(self.fg(), 0.10), 1.5);
        if frac > 0.0 {
            self.line((x0, y), (head, y), color(col, 0.85), 1.5);
            self.circle(head, y, 1.8, color(col, 0.95));
        }
    }

    pub(super) fn exp_timer(&self, fr: &Frame, w: f32, _h: f32) {
        use crate::timer::TimerKind;
        use crate::ui_state::TimerView;
        let m = fr.model;
        if m.preset_edit.is_none() {
            self.timer_tabs(m, w);
        }
        if m.timer_view == TimerView::Stopwatch {
            self.exp_stopwatch(fr, w);
            return;
        }
        if m.timer_view == TimerView::Countdowns {
            self.exp_countdowns(fr, w);
            return;
        }
        let wall = crate::timer::now_ms();
        if let Some(t) = &m.timer {
            let left = t.remaining_ms(wall);
            let paused = t.paused_ms.is_some();
            let frac = t.frac(wall);
            let col = status_color(t, wall);
            let (cx, cy, r) = (43.0, 82.0, 23.0);
            self.circle(cx, cy, r - 4.0, self.cc(col, 0.08));
            self.ring(cx, cy, r, self.cc(self.fg(), 0.09), 5.0);
            self.arc(cx, cy, r, frac, self.cc(col, 0.95), 5.0);
            let ic = self.cc(self.fg(), 0.85);
            if paused {
                self.play_icon(cx, cy, 15.0, ic);
            } else {
                self.pause_icon(cx, cy, 14.0, ic);
            }
            self.digits(
                &crate::timer::fmt(left),
                &self.f.hero,
                79.0,
                52.0,
                150.0,
                34.0,
                self.cc(self.fg(), 0.97),
                Some(tween::key("timer-clock", 0)),
            );
            let sub = if paused {
                format!("{} · paused", t.kind.name())
            } else {
                format!(
                    "{} · ends {}",
                    t.kind.name(),
                    crate::timer::clock(t.ends_ms)
                )
            };
            let sc = if paused { AMBER } else { GRAY };
            self.text(
                &sub,
                &self.f.small,
                80.0,
                85.0,
                170.0,
                16.0,
                self.cc(sc, 1.0),
            );
            // A focus cycle is a row of dots: filled for finished rounds, lit for the one running.
            if t.kind != TimerKind::Plain {
                let focus = t.kind == TimerKind::Focus;
                let (filled, total) = crate::timer::round_dots(m.focus_done, m.rounds, focus);
                for i in 0..total {
                    let on = i < filled;
                    let dx = 84.0 + i as f32 * 12.0;
                    let live = on && i + 1 == filled && focus;
                    if on {
                        self.circle(
                            dx,
                            108.0,
                            3.4,
                            self.cc(if live { BLUE } else { GREEN }, 1.0),
                        );
                    } else {
                        self.ring(dx, 108.0, 2.8, self.cc(GRAY, 0.6), 1.2);
                    }
                }
            }
            self.primary(
                if paused { "Resume" } else { "Pause" },
                w - 144.0,
                54.0,
                128.0,
                32.0,
                self.accent.get(),
                Action::TimerPause,
            );
            self.button(
                "+5 min",
                w - 148.0,
                96.0,
                70.0,
                27.0,
                self.fg(),
                Action::TimerAdd(5),
            );
            self.button("Stop", w - 72.0, 96.0, 56.0, 27.0, RED, Action::TimerStop);
            return;
        }
        if m.preset_edit.is_some() {
            self.text(
                &format!("Save {} min focus preset", m.timer_min),
                &self.f.title,
                16.0,
                12.0,
                w - 32.0,
                28.0,
                self.cc(self.fg(), 1.0),
            );
            self.text_field(
                fr,
                Field::Preset,
                (16.0, 48.0, w - 32.0, 34.0),
                "Preset name",
                0.0,
            );
            if let Some(problem) = m.preset_problem {
                self.text(
                    problem,
                    &self.f.small_l,
                    16.0,
                    89.0,
                    w - 32.0,
                    22.0,
                    self.cc(AMBER, 1.0),
                );
            }
            let label = if m.preset_replace.is_some() {
                "Replace preset"
            } else {
                "Save preset"
            };
            self.primary(label, 16.0, 119.0, 143.0, 30.0, GREEN, Action::SavePreset);
            self.button(
                "Cancel",
                168.0,
                119.0,
                76.0,
                30.0,
                self.fg(),
                Action::CancelPreset,
            );
            return;
        }

        self.timer_duration(m);
        self.timer_presets(m, w, [5, 10, 25, 45, 60]);
        self.primary(
            "Start focus",
            w - 144.0,
            54.0,
            128.0,
            32.0,
            self.accent.get(),
            Action::TimerStart(TimerKind::Focus),
        );
        self.button(
            "Save as preset",
            w - 144.0,
            139.0,
            128.0,
            28.0,
            self.fg(),
            Action::NamePreset,
        );
    }

    fn timer_duration(&self, model: &Model) {
        let fg = self.fg();
        for (x, label, delta) in [(16.0, "\u{2212}", -1), (153.0, "+", 1)] {
            self.button(label, x, 54.0, 32.0, 32.0, fg, Action::TimerNudge(delta));
        }
        self.digits(
            &format!("{} min", model.timer_min),
            &self.f.center,
            50.0,
            54.0,
            101.0,
            32.0,
            self.cc(fg, 1.0),
            Some(tween::key("timer-duration", 0)),
        );
    }

    fn timer_presets(&self, model: &Model, w: f32, presets: [u32; 5]) {
        let width = (w - 56.0) / 5.0;
        for (i, minutes) in presets.into_iter().enumerate() {
            let x = 16.0 + i as f32 * (width + 6.0);
            let selected = self.tw(
                tween::key("timer-preset-selected", minutes),
                (model.timer_min == minutes) as u8 as f32,
                motion::QUICK,
            );
            self.fill_rr(
                x,
                100.0,
                width,
                28.0,
                8.0,
                self.cc(self.accent.get(), 0.24 * selected),
            );
            self.button(
                &format!("{minutes} min"),
                x,
                100.0,
                width,
                28.0,
                self.fg(),
                Action::TimerMinutes(minutes),
            );
        }
    }

    fn timer_tabs(&self, model: &Model, w: f32) {
        use crate::ui_state::TimerView::*;
        let width = w - if model.timer_panel { 64.0 } else { 32.0 };
        let tab = width / 3.0;
        let fg = self.fg();
        self.surface(16.0, 11.0, width, 30.0, self.accent.get(), 0.0);
        let active_index = match model.timer_view {
            Countdowns => 0.0,
            Focus => 1.0,
            Stopwatch => 2.0,
        };
        let indicator = self
            .tw(tween::key("timer-tab", 0), active_index, motion::QUICK)
            .clamp(0.0, 2.0);
        self.fill_rr(
            19.0 + indicator * tab,
            14.0,
            tab - 6.0,
            24.0,
            7.0,
            self.cc(self.accent.get(), 0.30),
        );
        for (i, (label, view)) in [
            ("Countdown", Countdowns),
            ("Focus", Focus),
            ("Stopwatch", Stopwatch),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 19.0 + i as f32 * tab;
            let active = model.timer_view == view;
            let hover = self.hit(x, 14.0, tab - 6.0, 24.0, Action::TimerView(view));
            let hover_alpha = self.tw(
                tween::key("timer-tab-hover", i as u32),
                (hover && !active) as u8 as f32,
                motion::QUICK,
            );
            self.fill_rr(
                x,
                14.0,
                tab - 6.0,
                24.0,
                7.0,
                self.cc(fg, 0.11 * hover_alpha),
            );
            self.text(
                label,
                &self.f.btn,
                x,
                14.0,
                tab - 6.0,
                24.0,
                self.cc(fg, if active || hover { 1.0 } else { 0.78 }),
            );
        }
        if model.timer_panel {
            self.round_btn(
                w - 26.0,
                26.0,
                10.0,
                fg,
                Action::TimerClose,
                |x, y, color| {
                    self.cross(x, y, 3.5, color, 1.5);
                },
            );
        }
    }

    fn exp_countdowns(&self, fr: &Frame, w: f32) {
        let m = fr.model;
        let wall = crate::timer::now_ms();
        let fg = self.fg();
        let can_start = m.countdowns.len() < 6;
        self.timer_duration(m);
        if can_start {
            self.primary(
                "Start timer",
                w - 144.0,
                54.0,
                128.0,
                32.0,
                self.accent.get(),
                Action::CountdownStart(None),
            );
        } else {
            self.text(
                "6 timer limit",
                &self.f.btn,
                w - 144.0,
                54.0,
                128.0,
                32.0,
                self.cc(fg, 0.67),
            );
        }
        if m.countdowns.is_empty() {
            self.timer_presets(m, w, [1, 5, 10, 15, 30]);
            return;
        }
        for (index, entry) in m.countdowns.iter().enumerate() {
            let y = 93.0 + index as f32 * 27.0;
            self.surface(10.0, y - 1.0, w - 20.0, 25.0, self.accent.get(), 0.0);
            let paused = entry.timer.paused_ms.is_some();
            let status = status_color(&entry.timer, wall);
            let label = entry
                .timer
                .label
                .clone()
                .unwrap_or_else(|| format!("Timer {}", entry.id));
            self.label(
                &label,
                &self.f.small_l,
                16.0,
                y,
                w - 262.0,
                24.0,
                self.cc(fg, 1.0),
                false,
            );
            self.digits(
                &crate::timer::fmt(entry.timer.remaining_ms(wall)),
                &self.f.small_r,
                w - 241.0,
                y,
                55.0,
                24.0,
                self.cc(if status == BLUE { fg } else { status }, 1.0),
                Some(tween::key("countdown-clock", entry.id)),
            );
            self.button(
                if paused { "Resume" } else { "Pause" },
                w - 177.0,
                y,
                63.0,
                23.0,
                fg,
                Action::CountdownPause(entry.id),
            );
            self.button(
                "+5 min",
                w - 108.0,
                y,
                45.0,
                23.0,
                fg,
                Action::CountdownExtend(entry.id),
            );
            self.button(
                "Stop",
                w - 57.0,
                y,
                41.0,
                23.0,
                RED,
                Action::CountdownStop(entry.id),
            );
            self.line(
                (16.0, y + 25.0),
                (w - 16.0, y + 25.0),
                self.cc(fg, 0.08),
                1.0,
            );
        }
    }

    fn exp_stopwatch(&self, fr: &Frame, w: f32) {
        let stopwatch = &fr.model.stopwatch;
        let elapsed = stopwatch.elapsed(fr.now).as_millis() as u64;
        self.digits(
            &crate::timer::fmt(elapsed / 1000 * 1000),
            &self.f.hero,
            20.0,
            50.0,
            200.0,
            36.0,
            self.cc(self.fg(), 1.0),
            Some(tween::key("stopwatch-clock", 0)),
        );
        for (index, (label, action)) in [
            (
                if stopwatch.running() {
                    "Pause"
                } else if elapsed > 0 {
                    "Resume"
                } else {
                    "Start"
                },
                Action::StopwatchToggle,
            ),
            ("Lap", Action::StopwatchLap),
            ("Reset", Action::StopwatchReset),
            ("Copy", Action::StopwatchCopy),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 16.0 + index.saturating_sub(1) as f32 * 89.0;
            let enabled = match action {
                Action::StopwatchLap => stopwatch.running() && stopwatch.laps.len() < 100,
                Action::StopwatchReset | Action::StopwatchCopy => elapsed > 0,
                _ => true,
            };
            if index == 0 {
                self.primary(
                    label,
                    w - 144.0,
                    54.0,
                    128.0,
                    32.0,
                    self.accent.get(),
                    action,
                );
            } else if enabled {
                self.button(label, x, 94.0, 81.0, 28.0, self.fg(), action);
            } else {
                self.text(
                    label,
                    &self.f.btn,
                    x,
                    94.0,
                    81.0,
                    28.0,
                    self.cc(self.fg(), 0.45),
                );
            }
        }
        for (row, (index, lap)) in stopwatch.laps.iter().enumerate().rev().take(4).enumerate() {
            let label = format!("Lap {}", index + 1);
            let y = 132.0 + row as f32 * 22.0;
            self.text(
                &label,
                &self.f.small_l,
                20.0,
                y,
                120.0,
                20.0,
                self.cc(self.fg(), 0.84),
            );
            self.text(
                &crate::timer::stopwatch_time(*lap),
                &self.f.small_r,
                w - 160.0,
                y,
                140.0,
                20.0,
                self.cc(self.fg(), 0.9),
            );
        }
    }

    pub(super) fn exp_timer_done(&self, fr: &Frame, w: f32, _h: f32) {
        use crate::timer::TimerKind::*;
        let m = fr.model;
        let Some((kind, _)) = m.timer_done else {
            return;
        };
        // A bell in a halo; while the alarm rings it swings and sends out ripples.
        let (cx, cy) = (40.0, 38.0);
        let ringing = fr.ringing;
        let animate = ringing && !fr.anim.reduce;
        let t = self.t.get();
        if animate {
            for k in 0..2 {
                let ph = (t * 0.8 + k as f32 * 0.5).fract();
                self.ring(
                    cx,
                    cy,
                    21.0 + ph * 12.0,
                    self.cc(GREEN, (1.0 - ph) * 0.35),
                    1.5,
                );
            }
        }
        self.circle(cx, cy, 21.0, self.cc(GREEN, 0.18));
        // The alarm phrase is ~2.6 s: swing during the notes, rest in the pause.
        let phrase = (t % 2.64) / 1.5;
        let swing = if animate && phrase < 1.0 {
            (t * 22.0).sin() * 14.0 * (1.0 - phrase)
        } else {
            0.0
        };
        let saved = self.rotate(swing, cx, cy - 9.0);
        self.glyph_l('\u{EA8F}', cx, cy, self.cc(GREEN, 1.0));
        unsafe { self.rt.SetTransform(&saved) };
        let title = match (kind, m.countdown_alarm) {
            (Plain, Some(id)) => m
                .timer_last
                .as_ref()
                .and_then(|timer| timer.label.as_deref())
                .map_or_else(
                    || format!("Timer {id} finished"),
                    |label| format!("{label} finished"),
                ),
            (Plain, None) => "Time's up".into(),
            (Focus, _) => "Focus session done".into(),
            (Break, _) => "Break is over".into(),
        };
        self.text(
            &title,
            &self.f.big,
            74.0,
            16.0,
            w - 90.0,
            22.0,
            self.cc(self.fg(), 0.97),
        );
        if let Some(last) = &m.timer_last {
            let mins = last.total_ms / 60_000;
            let what = kind.name().to_lowercase();
            let ended = crate::timer::clock(last.ends_ms);
            let sub = format!("{mins} min {what}  ·  ended {ended}");
            self.text(
                &sub,
                &self.f.small,
                75.0,
                39.0,
                w - 90.0,
                16.0,
                self.cc(GRAY, 1.0),
            );
        }
        // What was held back during a focus session, said once.
        let note_y = if let Some(s) = m.focus_summary.as_ref().filter(|_| kind == Focus) {
            if m.panes.inbox && m.has_inbox_items() {
                self.button(
                    s,
                    75.0,
                    54.0,
                    w - 90.0,
                    24.0,
                    AMBER,
                    Action::OpenInbox(true),
                );
            } else {
                self.text(
                    s,
                    &self.f.small,
                    75.0,
                    56.0,
                    w - 90.0,
                    16.0,
                    self.cc(AMBER, 0.95),
                );
            }
            86.0
        } else {
            70.0
        };
        let (y, h) = (note_y, 30.0);
        let mut x = 16.0;
        match kind {
            Focus => {
                let label = format!("Start {} min break", m.timer_break);
                let bw = 30.0 + 6.2 * label.len() as f32;
                self.primary(
                    &label,
                    x,
                    y,
                    bw,
                    h,
                    GREEN,
                    Action::TimerBreak(m.timer_break),
                );
                x += bw + 8.0;
            }
            Break => {
                self.primary(
                    "Start focus",
                    x,
                    y,
                    104.0,
                    h,
                    GREEN,
                    Action::TimerStart(Focus),
                );
                x += 112.0;
            }
            Plain => {}
        }
        self.button("+5 min", x, y, 70.0, h, BLUE, Action::TimerAdd(5));
        let dismiss = if ringing { "Stop alarm" } else { "Dismiss" };
        self.button(
            dismiss,
            w - 16.0 - 88.0,
            y,
            88.0,
            h,
            self.fg(),
            Action::TimerDismiss,
        );
    }
}
