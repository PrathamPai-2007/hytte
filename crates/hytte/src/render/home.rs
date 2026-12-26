//! The Quick controls (Home) and Power panes.

use super::*;

pub(super) fn visible_tiles(slots: &[String; 3]) -> Vec<&str> {
    let mut tiles = Vec::with_capacity(3);
    for (slot, fallback) in slots.iter().zip(["mic", "awake", "search"]) {
        let name = match slot.as_str() {
            "hide" => continue,
            value @ ("mic" | "awake" | "search" | "timer") => value,
            _ => fallback,
        };
        if !tiles.contains(&name) {
            tiles.push(name);
        }
    }
    tiles
}

impl Renderer {
    /// Quick controls, output volume and shortcuts to the workflow panes.
    pub(super) fn exp_home(&self, fr: &Frame, w: f32, _h: f32) {
        use crate::ui_state::Awake;
        let m = fr.model;
        let (gap, y, height) = (9.0, 44.0, 76.0);
        let (mic_icon, mic_sub, mic_on) = if m.mic_muted {
            ('\u{F781}', "Muted", Some(RED))
        } else if m.mic {
            ('\u{E720}', "In use", Some(CAM))
        } else {
            ('\u{E720}', "On", None)
        };
        let awake_sub = match m.awake {
            Awake::Off => "Off".to_string(),
            Awake::On => "On".to_string(),
            Awake::Until(t) => {
                let mins = t.saturating_duration_since(fr.now).as_secs().div_ceil(60);
                format!("{mins} min")
            }
        };
        let tiles = visible_tiles(&m.home_tiles);
        let width = (w - 32.0 + gap) / tiles.len().max(1) as f32 - gap;
        self.group(1);
        for (i, name) in tiles.into_iter().enumerate() {
            let (icon, label, sub, on, action) = match name {
                "mic" => (mic_icon, "Mic", mic_sub, mic_on, Action::ToggleMic),
                "awake" => (
                    '\u{E890}',
                    "Awake",
                    awake_sub.as_str(),
                    m.awake.active(fr.now).then_some(ORANGE),
                    Action::CycleAwake,
                ),
                "timer" => ('\u{E916}', "Timer", "", None, Action::OpenTimer),
                _ => ('\u{E721}', "Search", "", None, Action::OpenSearch),
            };
            let x = 16.0 + i as f32 * (width + gap);
            if self.pressed.get() && self.over(x, y, width, height) {
                self.stroke_rr(
                    x - 1.0,
                    y - 1.0,
                    width + 2.0,
                    height + 2.0,
                    R_CARD + 1.0,
                    self.cc(self.accent.get(), 0.75),
                    1.5,
                    false,
                );
            }
            self.tile(x, y, width, height, icon, label, sub, on, action);
        }
        let controls = y + m.home_tiles_height();
        self.group(3);
        self.fill_rr(
            16.0,
            controls,
            w - 32.0,
            72.0,
            R_CARD,
            self.cc(self.fg(), 0.055),
        );
        self.line(
            (55.0, controls + 36.0),
            (w - 32.0, controls + 36.0),
            self.cc(self.fg(), 0.075),
            1.0,
        );
        self.home_audio(m, w, controls + 4.0);

        self.home_brightness(m, w, controls + 40.0);
        if m.apps_open {
            self.app_rows(m, controls + 74.0, w);
        }
        self.group(0);
        self.home_shortcuts(m, w, 8.0);
    }

    const CONTROL_X: f32 = 119.0;
    const CONTROL_RIGHT: f32 = 89.0;
    const ICON_X: f32 = 33.0;
    // Compensate for the Segoe glyph bearings so the visible icons share a center.
    const SPEAKER_X: f32 = Self::ICON_X + 0.75;
    const MUTED_X: f32 = Self::ICON_X - 0.25;

    fn home_audio(&self, m: &Model, w: f32, y: f32) {
        let cy = y + 15.0;
        let (track_x, track_w) = (Self::CONTROL_X, w - Self::CONTROL_X - Self::CONTROL_RIGHT);
        if let Some((volume, muted)) = m.speaker {
            let icon = if muted {
                '\u{E74F}'
            } else {
                volume_glyph(volume)
            };
            // Keep the same quiet icon treatment as Brightness while retaining a generous hit
            // target. The amber mute glyph and dimmed track make the muted state explicit.
            let (_, hover, _, saved) = self.press(16.0, y, 34.0, 30.0, Action::ToggleSpeaker);
            self.glyph(
                icon,
                if muted {
                    Self::MUTED_X
                } else {
                    Self::SPEAKER_X
                },
                cy,
                17.0,
                if muted {
                    self.cc(AMBER, 1.0)
                } else {
                    self.cc(self.fg(), 0.8 + 0.2 * hover)
                },
            );
            self.unpress(saved);
            self.text(
                "Volume",
                &self.f.small_l,
                55.0,
                y,
                58.0,
                30.0,
                self.cc(self.fg(), 0.9),
            );
            let hover = self.hit(track_x, y, track_w, 30.0, Action::Volume);
            let fraction = self.tw_drag(
                tween::key("volume", 0),
                volume.clamp(0.0, 1.0),
                hover && self.pressed.get(),
            );
            let accent = if muted { GRAY } else { self.accent.get() };
            self.track(
                track_x,
                cy,
                track_w,
                fraction,
                accent,
                f32::from(hover),
                1.0,
            );
            let percent = format!("{}%", (volume * 100.0).round());
            self.text(
                &percent,
                &self.f.small_r,
                w - 86.0,
                y,
                38.0,
                30.0,
                self.cc(self.fg(), 0.78),
            );
        } else {
            self.glyph(
                '\u{E74F}',
                Self::MUTED_X,
                cy,
                17.0,
                self.cc(self.fg(), 0.45),
            );
            self.text(
                "Volume",
                &self.f.small_l,
                55.0,
                y,
                58.0,
                30.0,
                self.cc(self.fg(), 0.65),
            );
            self.text(
                "No audio output",
                &self.f.small_l,
                track_x,
                y,
                track_w,
                30.0,
                self.cc(self.fg(), 0.65),
            );
        }

        let chevron = if m.apps_open { '\u{E70E}' } else { '\u{E70D}' };
        self.round_btn(
            w - 32.0,
            cy,
            11.0,
            if m.apps_open { BLUE } else { self.fg() },
            Action::ToggleApps,
            |x, y, c| self.glyph(chevron, x, y, 10.0, c),
        );
    }

    fn home_brightness(&self, m: &Model, w: f32, y: f32) {
        let (cy, x) = (y + 12.0, Self::CONTROL_X);
        let width = w - x - Self::CONTROL_RIGHT;
        self.glyph(
            '\u{E706}',
            Self::ICON_X - 2.75,
            cy,
            13.5,
            self.cc(self.fg(), 0.8),
        );
        self.text(
            "Brightness",
            &self.f.small_l,
            55.0,
            y,
            66.0,
            24.0,
            self.cc(self.fg(), 0.9),
        );
        if let Some(level) = m.brightness {
            let hover = self.hit(x, y, width, 24.0, Action::Brightness);
            self.track(
                x,
                cy,
                width,
                f32::from(level) / 100.0,
                self.accent.get(),
                f32::from(hover),
                1.0,
            );
            self.text(
                &format!("{level}%"),
                &self.f.small_r,
                w - 86.0,
                y,
                38.0,
                24.0,
                self.cc(self.fg(), 0.78),
            );
        } else {
            let text = if m.brightness_loading {
                "Checking display…"
            } else {
                "Unavailable on this display"
            };
            self.text(
                text,
                &self.f.small_l,
                x + 4.0,
                y,
                w - x - 20.0,
                24.0,
                self.cc(self.fg(), 0.63),
            );
        }
    }

    fn home_shortcuts(&self, m: &Model, w: f32, y: f32) {
        let profile = match m.profile.as_str() {
            "work" => "Work",
            "gaming" => "Gaming",
            _ => "Personal",
        };
        let links = [
            (
                "Inbox",
                '\u{E715}',
                Action::OpenInbox(false),
                m.panes.inbox,
                m.has_inbox_items(),
            ),
            (profile, '\u{E77B}', Action::OpenProfiles, true, true),
            ("Settings", '\u{E713}', Action::OpenConfig, true, true),
        ];
        let count = links.iter().filter(|link| link.3).count() as f32;
        let width = 86.0;
        let start = w - 12.0 - width * count;
        self.text(
            "Home",
            &self.f.big,
            18.0,
            y,
            start - 20.0,
            28.0,
            self.cc(self.fg(), 1.0),
        );
        for (i, (label, glyph, action, _, enabled)) in
            links.into_iter().filter(|link| link.3).enumerate()
        {
            let x = start + i as f32 * width;
            let (hover, pressed, saved) = if enabled {
                let (_, hover, pressed, saved) =
                    self.press(x + 2.0, y + 2.0, width - 4.0, 24.0, action);
                (hover, pressed, Some(saved))
            } else {
                (0.0, 0.0, None)
            };
            if hover + pressed > 0.0 {
                self.fill_rr(
                    x + 2.0,
                    y + 2.0,
                    width - 4.0,
                    24.0,
                    7.0,
                    self.cc(self.fg(), 0.08 * hover + 0.08 * pressed),
                );
            }
            let text_width = text_w(label);
            let content_x = x + (width - text_width - 20.0) / 2.0;
            let icon_alpha = if enabled { 0.78 } else { 0.35 };
            let text_alpha = if enabled { 0.88 + 0.12 * hover } else { 0.38 };
            self.glyph_s(
                glyph,
                content_x + 7.0,
                y + 14.0,
                self.cc(self.fg(), icon_alpha),
            );
            self.text(
                label,
                &self.f.small_l,
                content_x + 20.0,
                y + 2.0,
                text_width + 5.0,
                24.0,
                self.cc(self.fg(), text_alpha),
            );
            if label == "Inbox" && m.inbox.unread {
                self.circle(
                    content_x + 13.0,
                    y + 8.0,
                    2.8,
                    self.cc(self.accent.get(), 1.0),
                );
            }
            if let Some(saved) = saved {
                self.unpress(saved);
            }
        }
    }

    /// The per-app volume list: a name and a thin bar per app, or a note when none plays.
    pub(super) fn app_rows(&self, m: &crate::ui_state::Model, y: f32, w: f32) {
        use crate::ui_state::APP_ROW_H;
        let fg = self.fg();
        if m.apps.is_empty() {
            let note = "No apps are using the speaker";
            self.text(
                note,
                &self.f.small_c,
                16.0,
                y,
                w - 32.0,
                APP_ROW_H,
                self.cc(GRAY, 0.9),
            );
            return;
        }
        let (bx, bw) = (120.0, w - 192.0);
        for (i, a) in m.apps.iter().enumerate() {
            let ry = y + i as f32 * APP_ROW_H;
            let alpha = if a.active { 0.9 } else { 0.6 };
            self.text(
                &a.name,
                &self.f.small_l,
                20.0,
                ry,
                bx - 28.0,
                APP_ROW_H,
                self.cc(fg, alpha),
            );
            // The hit box is the full row height, so a thin bar is still easy to grab.
            let hov = self.hit(bx, ry, bw, APP_ROW_H, Action::AppVolume(a.exe.clone()));
            let fill = if a.muted || !a.active {
                GRAY
            } else {
                self.accent.get()
            };
            self.track(
                bx,
                ry + APP_ROW_H / 2.0,
                bw,
                a.vol,
                fill,
                f32::from(hov),
                f32::from(hov),
            );
            let level = if a.muted {
                "Muted".to_owned()
            } else {
                format!("{}%", (a.vol * 100.0).round())
            };
            self.text(
                &level,
                &self.f.small_r,
                w - 63.0,
                ry,
                47.0,
                APP_ROW_H,
                self.cc(fg, alpha),
            );
        }
    }

    /// Battery and power mode.
    pub(super) fn exp_power(&self, fr: &Frame, w: f32, _h: f32) {
        let Some(b) = fr.model.power else { return };
        let low = b.pct <= 20 && !b.plugged;
        let col = if low {
            RED
        } else if b.plugged {
            GREEN
        } else {
            self.fg()
        };
        self.surface(12.0, 8.0, w - 24.0, 54.0, col, 0.1);
        // A big battery: outline, nub, charge, and a bolt while plugged in.
        let (ix, iy, iw, ih) = (22.0, 22.0, 40.0, 21.0);
        self.stroke_rr(ix, iy, iw, ih, 6.0, self.cc(self.fg(), 0.55), 1.6, false);
        self.fill_rr(
            ix + iw + 2.0,
            iy + 6.5,
            3.0,
            ih - 13.0,
            1.4,
            self.cc(self.fg(), 0.55),
        );
        let fw = ((iw - 6.0) * b.pct as f32 / 100.0).max(3.0);
        self.fill_rr(ix + 3.0, iy + 3.0, fw, ih - 6.0, 3.5, self.cc(col, 0.95));
        if b.plugged {
            let (cx, cy) = (ix + iw / 2.0, iy + ih / 2.0);
            self.bolt(cx, cy, 1.0, self.cc(self.ink(), 0.9));
        }
        let pct = format!("{}%", b.pct);
        self.digits(
            &pct,
            &self.f.hero,
            80.0,
            10.0,
            120.0,
            34.0,
            self.cc(self.fg(), 0.97),
            Some(tween::key("battery", 0)),
        );
        let sub = match b.left().or_else(|| b.charge_time()) {
            Some(l) => format!("{}  ·  {l}", capitalise(&b.flow())),
            None => capitalise(&b.flow()),
        };
        let sc = if low { RED } else { GRAY };
        self.text(
            &sub,
            &self.f.small,
            81.0,
            41.0,
            w - 97.0,
            16.0,
            self.cc(sc, 1.0),
        );

        // Power mode: one segmented control.
        let (sx, sy, sw, sh) = (16.0, 68.0, w - 32.0, 32.0);
        self.fill_rr(sx, sy, sw, sh, sh / 2.0, self.cc(self.fg(), 0.06));
        let seg = sw / 3.0;
        let modes = [
            (Mode::Saver, "Saver", GREEN),
            (Mode::Balanced, "Balanced", BLUE),
            (Mode::Performance, "Performance", ORANGE),
        ];
        for (i, (mode, label, accent)) in modes.into_iter().enumerate() {
            self.group(1 + i as u8);
            let x = sx + i as f32 * seg;
            let on = b.mode == mode;
            let hov = self.hit(x, sy, seg, sh, Action::SetPowerMode(mode));
            let (ix, iy, iw, ih) = (x + 3.0, sy + 3.0, seg - 6.0, sh - 6.0);
            if on {
                self.fill_rr(ix, iy, iw, ih, ih / 2.0, self.cc(accent, 0.26));
                self.stroke_rr(
                    ix + 0.5,
                    iy + 0.5,
                    iw - 1.0,
                    ih - 1.0,
                    ih / 2.0,
                    self.cc(accent, 0.6),
                    1.0,
                    false,
                );
            } else if hov {
                self.fill_rr(ix, iy, iw, ih, ih / 2.0, self.cc(self.fg(), 0.07));
            }
            let dot_x = x + seg / 2.0 - text_w(label) / 2.0 - 5.0;
            self.circle(
                dot_x,
                sy + sh / 2.0,
                3.0,
                self.cc(accent, if on { 1.0 } else { 0.55 }),
            );
            self.text(
                label,
                &self.f.btn,
                x + 6.0,
                sy,
                seg,
                sh,
                self.cc(self.fg(), if on { 1.0 } else { 0.7 }),
            );
        }
    }
}

#[test]
fn home_slots_preserve_order_and_allow_hiding_all() {
    assert_eq!(
        visible_tiles(&["timer", "hide", "mic"].map(String::from)),
        ["timer", "mic"]
    );
    assert_eq!(
        visible_tiles(&["awake", "awake", "bad"].map(String::from)),
        ["awake", "search"]
    );
    let mut model = Model::default();
    assert_eq!(model.home_tiles_height(), 86.0);
    model.home_tiles = ["hide"; 3].map(String::from);
    assert!(visible_tiles(&model.home_tiles).is_empty());
    assert_eq!(model.home_tiles_height(), 0.0);
}

impl Action {
    pub(crate) fn home_tile(&self) -> Option<&'static str> {
        match self {
            Self::ToggleMic => Some("mic"),
            Self::CycleAwake => Some("awake"),
            Self::OpenSearch => Some("search"),
            Self::OpenTimer => Some("timer"),
            _ => None,
        }
    }
}
