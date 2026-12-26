//! The compact (closed) pill: idle, status icons, a running task, music.

use super::*;

impl Renderer {
    pub(crate) fn measured_size(&self, m: &Model, scene: Scene) -> (f64, f64) {
        let size = m.size(scene);
        if scene != Scene::CompactMedia {
            return size;
        }
        let Some(md) = &m.media else { return size };
        let artist = md.artist.trim();
        let title = md.title.trim();
        let title = if title.is_empty() { artist } else { title };
        let mut width = self.text_width(title).ceil();
        if !artist.is_empty() && artist != title {
            let full = width + 5.0 + self.text_width(&format!("· {artist}")).ceil();
            if full <= size.0 as f32 - 75.0 {
                width = full;
            }
        }
        // 42 for art and spacing, 33 for the equalizer and trailing inset.
        let w = (width + 75.0).clamp(144.0, size.0 as f32);
        (f64::from(w + m.compact_padding()), size.1)
    }

    pub(super) fn idle(&self, fr: &Frame, w: f32, h: f32) {
        let m = fr.model;
        let chips = m.idle_badges();
        let lock = if m.mic_muted { LOCK_W } else { 0.0 };
        if chips == 0 {
            if m.timer.is_some() || !m.countdowns.is_empty() {
                return;
            }
            let hover = (fr.anim.hover.pos as f32).clamp(0.0, 1.0);
            let width = 23.0 + 7.0 * hover;
            // Fade near the top edge before the expanding panel reaches its full height.
            let fade = ((h - 24.0) / 18.0).clamp(0.0, 1.0);
            let ink = if self.light.get() {
                self.fg()
            } else {
                [1.0; 3]
            };
            self.fill_rr(
                (w - lock - width) * 0.5,
                h.min(28.0) * 0.5 - 1.0,
                width,
                2.0,
                1.0,
                self.cc(ink, (0.40 + 0.30 * hover) * (1.0 - fade)),
            );
            return;
        }
        let right_pad = lock + if m.privacy_active() { 34.0 } else { 0.0 };
        let mut x = (w - right_pad - 58.0 * chips as f32) / 2.0 + 4.0;
        let cy = h / 2.0;
        if let Some(p) = m.ports.first() {
            self.circle(x + 3.0, cy, 2.6, self.cc(GREEN, 1.0));
            let t = if m.ports.len() > 1 {
                format!(":{} +{}", p.port, m.ports.len() - 1)
            } else {
                format!(":{}", p.port)
            };
            self.text(
                &t,
                &self.f.small_l,
                x + 10.0,
                cy - 8.0,
                52.0,
                16.0,
                self.cc(self.fg(), 0.82),
            );
            x += 58.0;
        }
        if !m.shelf.is_empty() {
            self.fill_rr(x, cy - 3.5, 9.0, 8.0, 2.0, self.cc(PURPLE, 0.45));
            self.fill_rr(x + 2.0, cy - 5.5, 9.0, 8.0, 2.0, self.cc(PURPLE, 1.0));
            self.text(
                &m.shelf.len().to_string(),
                &self.f.small_l,
                x + 15.0,
                cy - 8.0,
                28.0,
                16.0,
                self.cc(self.fg(), 0.82),
            );
        }
    }

    /// Padlock: filled body plus a stroked shackle.
    pub(super) fn lock_icon(&self, cx: f32, cy: f32, col: [f32; 3], a: f32) {
        self.stroke_rr(
            cx - 3.2,
            cy - 6.2,
            6.4,
            9.0,
            3.2,
            self.cc(col, a),
            1.7,
            false,
        );
        self.fill_rr(cx - 5.5, cy - 1.5, 11.0, 8.5, 2.2, self.cc(col, a));
        self.circle(cx, cy + 2.2, 1.3, self.cc([0.05; 3], a));
    }

    /// Bold red lock shown on every scene while the microphone is muted; click unmutes.
    pub(super) fn mute_badge(&self, cx: f32, cy: f32) {
        let hov = self.hit(cx - 11.0, cy - 11.0, 22.0, 22.0, Action::ToggleMic);
        let p = (self.t.get() * 2.5).sin() * 0.5 + 0.5;
        self.circle(
            cx,
            cy,
            10.0,
            self.cc(RED, if hov { 0.34 } else { 0.20 + 0.04 * p }),
        );
        self.lock_icon(cx, cy, RED, 1.0);
    }

    pub(super) fn privacy_dots(&self, m: &Model, right: f32, cy: f32, pulse: bool) {
        let t = self.t.get();
        let mut x = right - 3.5;
        for (on, col) in [(m.cam, CAM), (m.mic, ORANGE)] {
            if !on {
                continue;
            }
            let p = if pulse {
                (t * 2.2).sin() * 0.5 + 0.5
            } else {
                0.0
            };
            self.circle(x, cy, 3.5 + 3.0 * p, self.cc(col, 0.22 * (1.0 - p)));
            self.circle(x, cy, 3.5, self.cc(col, 1.0));
            x -= 14.0;
        }
    }

    pub(super) fn status_icon(&self, t: &TaskView, cx: f32, cy: f32, now: Instant) {
        let col = task_color(t);
        let since = now.saturating_duration_since(t.changed).as_secs_f32();
        let draw_p = (since / 0.28).clamp(0.0, 1.0);
        let tm = self.t.get();
        match t.event {
            TaskEvent::Start | TaskEvent::Progress | TaskEvent::Resumed => {
                self.ring(cx, cy, 6.5, self.cc(col, 0.18), 1.8);
                let a0 = tm * 5.5;
                let n = 14;
                let mut prev = (cx + 6.5 * a0.cos(), cy + 6.5 * a0.sin());
                for i in 1..=n {
                    let a = a0 + (i as f32 / n as f32) * 1.9;
                    let p = (cx + 6.5 * a.cos(), cy + 6.5 * a.sin());
                    self.line(
                        prev,
                        p,
                        self.cc(col, 0.35 + 0.65 * i as f32 / n as f32),
                        1.8,
                    );
                    prev = p;
                }
            }
            TaskEvent::Done => {
                self.circle(cx, cy, 8.0, self.cc(col, 0.16));
                let pts = [
                    (cx - 3.6, cy + 0.2),
                    (cx - 1.0, cy + 3.0),
                    (cx + 3.8, cy - 2.8),
                ];
                let seg = |a: (f32, f32), b: (f32, f32), k: f32| {
                    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
                };
                let p1 = (draw_p * 2.0).min(1.0);
                self.line(pts[0], seg(pts[0], pts[1], p1), self.cc(col, 1.0), 2.0);
                if draw_p > 0.5 {
                    self.line(
                        pts[1],
                        seg(pts[1], pts[2], (draw_p - 0.5) * 2.0),
                        self.cc(col, 1.0),
                        2.0,
                    );
                }
            }
            TaskEvent::Failed => {
                let pulse = 0.5 + (tm * 3.2).sin() * 0.5 * t.fail_pulse(now);
                self.circle(cx, cy, 8.0 + pulse, self.cc(col, 0.12 + 0.12 * pulse));
                self.cross(cx, cy, 3.1, self.cc(col, 1.0), 2.0);
            }
            TaskEvent::NeedsInput => {
                // Pulsing halo + bell that rings in short bursts.
                let pulse = (tm * 4.0).sin() * 0.5 + 0.5;
                self.circle(cx, cy, 8.0 + 2.0 * pulse, self.cc(col, 0.14 + 0.16 * pulse));
                let burst = ((tm * 0.9) % 1.0 < 0.3) as u8 as f32;
                let sw = (tm * 22.0).sin() * 0.28 * burst;
                let (s, c) = (sw.sin(), sw.cos());
                let p = |x: f32, y: f32| (cx + x * c - y * s, cy - 1.5 + x * s + y * c);
                self.poly(
                    &[
                        p(-4.2, 3.0),
                        p(-2.6, -2.6),
                        p(0.0, -4.6),
                        p(2.6, -2.6),
                        p(4.2, 3.0),
                    ],
                    self.cc(col, 1.0),
                );
                self.line(p(-5.2, 3.2), p(5.2, 3.2), self.cc(col, 1.0), 1.8);
                self.circle(cx + 0.0, cy + 5.2, 1.5, self.cc(col, 1.0));
            }
            TaskEvent::Lost => {
                self.circle(cx, cy, 8.0, self.cc(col, 0.16));
                self.text(
                    "?",
                    &self.f.center,
                    cx - 8.0,
                    cy - 8.0,
                    16.0,
                    16.0,
                    self.cc(col, 1.0),
                );
            }
        }
    }

    pub(super) fn task_right_text(&self, t: &TaskView, now: Instant) -> String {
        match t.event {
            // After a minute, how long it has waited: the oldest wait is the one to answer.
            TaskEvent::NeedsInput => {
                match now.saturating_duration_since(t.changed).as_secs() / 60 {
                    0 => "waiting".into(),
                    m => format!("waiting · {m}m"),
                }
            }
            TaskEvent::Start | TaskEvent::Progress | TaskEvent::Resumed => match t.progress {
                Some(p) => format!("{p}%"),
                None => fmt_dur(now.saturating_duration_since(t.started).as_millis() as u64),
            },
            TaskEvent::Done => fmt_dur(t.duration_ms.unwrap_or(0)),
            TaskEvent::Failed => match (t.stderr.is_empty(), t.exit_code) {
                (true, Some(c)) => format!("exit {c} · {}", fmt_dur(t.duration_ms.unwrap_or(0))),
                _ => format!("failed · {}", fmt_dur(t.duration_ms.unwrap_or(0))),
            },
            TaskEvent::Lost => "lost".into(),
        }
    }

    /// Thin bar under a running task: determinate (eased) or shimmer.
    pub(super) fn filament(&self, t: &TaskView, x: f32, y: f32, w: f32, now: Instant) {
        let col = task_color(t);
        self.fill_rr(x, y, w, 2.0, 1.0, self.cc(self.fg(), 0.08));
        if !t.running() {
            if t.event == TaskEvent::Failed {
                self.fill_rr(
                    x,
                    y,
                    w,
                    2.0,
                    1.0,
                    self.cc(
                        RED,
                        0.55 + 0.25 * (self.t.get() * 3.2).sin() * t.fail_pulse(now),
                    ),
                );
            }
            return;
        }
        match t.progress {
            Some(p) => {
                let e = self.tw(
                    tween::key("progress", &t.id),
                    p as f32 / 100.0,
                    motion::GLIDE,
                );
                self.fill_rr(x, y, (w * e).max(2.0), 2.0, 1.0, self.cc(col, 1.0));
            }
            None => unsafe {
                let ph = (self.t.get() * 0.85) % 1.0;
                let seg = w * 0.35;
                let sx = x - seg + (w + seg) * ph;
                if let Some(gb) = self.shimmer_brush(col) {
                    gb.SetStartPoint(v(sx, 0.0));
                    gb.SetEndPoint(v(sx + seg, 0.0));
                    gb.SetOpacity(self.ca.get().clamp(0.0, 1.0));
                    self.rt.PushAxisAlignedClip(
                        &rect(x, y, w, 2.0),
                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                    self.rt.FillRectangle(&rect(sx, y, seg, 2.0), &gb);
                    self.rt.PopAxisAlignedClip();
                }
            },
        }
    }

    pub(super) fn compact_task(&self, fr: &Frame, w: f32, h: f32, pad_r: f32) {
        let m = fr.model;
        let Some(t) = m.primary() else { return };
        let now = fr.now;
        // Shake once when a task has just failed.
        let since = now.saturating_duration_since(t.changed).as_secs_f32();
        if t.failed() && since < 0.5 {
            let dx = (since * 55.0).sin() * 3.5 * (1.0 - since / 0.5);
            unsafe {
                self.rt
                    .SetTransform(&mat(self.scale, self.ox.get() + dx, 0.0))
            };
        }
        // The icon and label are shared with the first row of the expanded list.
        let (ic, saved) = self.hero(
            [20.0, 14.5, 0.0, 0.0],
            [24.0, 27.0, 0.0, 0.0],
            [20.0, h / 2.0 - 1.5, 0.0, 0.0],
        );
        self.status_icon(t, ic[0], ic[1], now);
        self.hero_end(saved);
        let mut right = w - 14.0 - pad_r;
        if m.compact_music_indicator
            && (m.timer.is_some() || !m.countdowns.is_empty())
            && m.media.as_ref().is_some_and(|media| media.playing)
        {
            self.glyph_s('\u{E8D6}', right - 9.0, h / 2.0 - 1.5, self.cc(BLUE, 0.86));
            right -= 24.0;
        }
        let n = m.visible_count();
        if n > 1 {
            // The count turns amber while any of them waits for you.
            let waiting_any = m.waiting_count() > 0;
            self.fill_rr(
                right - 20.0,
                h / 2.0 - 9.0,
                20.0,
                16.0,
                8.0,
                if waiting_any {
                    self.cc(AMBER, 0.30)
                } else {
                    self.cc(self.fg(), 0.14)
                },
            );
            self.text(
                &n.to_string(),
                &self.f.btn,
                right - 20.0,
                h / 2.0 - 9.0,
                20.0,
                16.0,
                self.cc(self.fg(), 0.9),
            );
            right -= 28.0;
        }
        // Several agents waiting on you: the pill says how many, not just the first one.
        let waiting = m.waiting_count();
        let (rt, own) = match (t.needs_input(), crate::ui_state::waiting_text(waiting)) {
            (true, Some(w)) => (w, false),
            _ => (self.task_right_text(t, now), true),
        };
        let rw = 62.0;
        // The value travels to the first row of the list, unless the pill says something of its
        // own there ("2 waiting").
        let natural = [right - rw, h / 2.0 - 10.0, rw, 17.0];
        let (vc, ve) = self.value_ends(w, t);
        let (r, saved) = if own {
            self.hero(vc, ve, natural)
        } else {
            (natural, None)
        };
        self.digits(
            &rt,
            &self.f.small_r,
            r[0],
            r[1],
            r[2],
            r[3],
            self.cc(task_color(t), 0.95),
            None,
        );
        self.hero_end(saved);
        let (lc, le) = self.label_ends(w, t);
        let (lb, saved) = self.hero(lc, le, [38.0, h / 2.0 - 10.0, right - rw - 46.0, 17.0]);
        self.text(
            &crate::secrets::mask(&t.label),
            &self.f.title,
            lb[0],
            lb[1],
            lb[2],
            lb[3],
            self.cc(self.fg(), 0.94),
        );
        self.hero_end(saved);
        self.filament(t, 14.0, h - 5.0, w - 28.0, now);
    }

    pub(super) fn eq_bars(&self, x: f32, y: f32, h: f32, playing: bool, col: [f32; 3]) {
        let t = self.t.get();
        for i in 0..4 {
            let k = if playing {
                0.28 + 0.72 * ((t * (3.1 + i as f32 * 1.3) + i as f32 * 1.7).sin().abs())
            } else {
                0.25
            };
            let bh = (h * k).max(2.0);
            self.fill_rr(
                x + i as f32 * 4.5,
                y + h - bh,
                2.6,
                bh,
                1.3,
                self.cc(col, 0.95),
            );
        }
    }

    /// A 64 x 64 bitmap scaled into a rounded square of side `s`; false if it can't be drawn.
    pub(super) fn paint_bitmap(&self, bmp: &ID2D1Bitmap, x: f32, y: f32, s: f32, r: f32) -> bool {
        let props = D2D1_BRUSH_PROPERTIES {
            opacity: self.ca.get(),
            transform: Matrix3x2 {
                M11: s / 64.0,
                M12: 0.0,
                M21: 0.0,
                M22: s / 64.0,
                M31: x,
                M32: y,
            },
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: rect(x, y, s, s),
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            let Ok(b) = self.rt.CreateBitmapBrush(bmp, None, Some(&props)) else {
                return false;
            };
            self.rt.FillRoundedRectangle(&rr, &b);
        }
        true
    }

    pub(super) fn art_tile(&self, x: f32, y: f32, s: f32, r: f32) {
        if let Some(bmp) = self.art.borrow().as_ref() {
            let key = tween::key("media-cover", self.art_gen.get());
            let alpha = self.tw(key, 1.0, motion::ENTER);
            let saved = self.ca.replace(self.ca.get() * alpha);
            let painted = self.paint_bitmap(bmp, x, y, s, r);
            self.ca.set(saved);
            if painted {
                return;
            }
        }
        self.fill_rr(x, y, s, s, r, self.cc(PURPLE, 0.20));
        self.stroke_rr(
            x + 0.5,
            y + 0.5,
            s - 1.0,
            s - 1.0,
            r,
            self.cc(PURPLE, 0.30),
            1.0,
            false,
        );
        if s >= 40.0 {
            self.glyph_l('\u{EC4F}', x + s / 2.0, y + s / 2.0, self.cc(PURPLE, 0.95));
        } else {
            self.glyph(
                '\u{EC4F}',
                x + s / 2.0,
                y + s / 2.0,
                s,
                self.cc(PURPLE, 0.95),
            );
        }
    }

    pub(super) fn compact_media(&self, fr: &Frame, w: f32, h: f32, pad_r: f32) {
        let Some(md) = fr.model.media.as_ref() else {
            return;
        };
        let (a, saved) = self.hero(
            [10.0, 4.0, 24.0, 6.0],
            [16.0, 16.0, 72.0, 12.0],
            [10.0, h / 2.0 - 12.0, 24.0, 6.0],
        );
        self.art_tile(a[0], a[1], a[2], a[3]);
        self.hero_end(saved);
        let right = w - 10.0 - pad_r;
        let (ec, ee) = self.eq_ends(w);
        let (e, saved) = self.hero(ec, ee, [right - 16.0, h / 2.0 - 7.0, 14.0, 0.0]);
        self.eq_bars(e[0], e[1], e[2], md.playing, GREEN);
        self.hero_end(saved);
        let x = 42.0;
        let y = h / 2.0 - 9.0;
        let width = right - 23.0 - x;
        if width <= 1.0 {
            return;
        }
        let title = if md.title.trim().is_empty() && md.artist.trim().is_empty() {
            "Playing…"
        } else if md.title.trim().is_empty() {
            md.artist.trim()
        } else {
            md.title.trim()
        };
        let artist = md.artist.trim();
        if !artist.is_empty() && artist != title {
            let offset = self.text_width(title).ceil() + 5.0;
            let credit = format!("· {artist}");
            if offset + self.text_width(&credit).ceil() <= width {
                self.text(
                    &credit,
                    &self.f.body,
                    x + offset,
                    y,
                    width - offset,
                    18.0,
                    self.cc(self.fg(), 0.68),
                );
            }
        }
        self.label(
            title,
            &self.f.body,
            x,
            y,
            width,
            18.0,
            self.cc(self.fg(), 0.97),
            self.over(x, y, width, 18.0),
        );
    }
}
