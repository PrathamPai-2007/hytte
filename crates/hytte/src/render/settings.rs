//! The rows of the settings window.

use super::*;

pub(super) struct PackRow {
    text: String,
    action: Option<Action>,
    trailing: Option<(&'static str, Action)>,
    pub height: f32,
}

impl Renderer {
    pub(super) fn pack_rows(&self, packs: &PackBrowser, query: &str, width: f32) -> Vec<PackRow> {
        let button = |text: String, action| PackRow {
            text,
            action: Some(action),
            trailing: None,
            height: 34.0,
        };
        let paragraph = |text: &str| PackRow {
            text: text.into(),
            action: None,
            trailing: None,
            height: self.wrapped_h(text, width - 44.0) + 12.0,
        };
        let mut rows = Vec::new();
        if let Some(status) = &packs.status {
            rows.push(paragraph(status));
        }
        let filter = !PackBrowser::TERMS.contains(query);
        for (name, version) in packs
            .installed
            .iter()
            .filter(|(name, _)| !filter || name.to_lowercase().contains(query))
        {
            let local = version.is_empty();
            let title = if local {
                format!("{name} · Local pane")
            } else {
                format!("{name} {version} · Installed")
            };
            let in_store = packs
                .index
                .as_ref()
                .is_some_and(|index| index.iter().any(|e| e.name == *name));
            let confirming = packs.confirm_remove.as_ref() == Some(name);
            rows.push(PackRow {
                text: title,
                action: (in_store && !packs.busy).then(|| Action::PackInfo(name.clone())),
                trailing: (!packs.busy && !confirming)
                    .then(|| ("Uninstall…", Action::ConfirmUninstallPack(name.clone()))),
                height: 38.0,
            });
            if packs.selected.as_ref() == Some(name) {
                if let Some(detail) = &packs.detail {
                    rows.push(paragraph(detail));
                }
            }
            if packs.busy {
                continue;
            }
            if confirming {
                rows.push(paragraph(if local {
                    "Remove this pane and move its folder to the pane archive?"
                } else {
                    "Remove the installed pack files and keep your own files?"
                }));
                rows.push(button(
                    format!("Uninstall {name}"),
                    Action::UninstallPack(name.clone()),
                ));
                rows.push(button("Cancel".into(), Action::CancelUninstallPack));
            }
        }
        if matches!(query, "installed" | "uninstall" | "remove" | "archive") {
            if rows.is_empty() {
                rows.push(paragraph("No installed panes match."));
            }
            return rows;
        }
        let Some(index) = &packs.index else {
            if !packs.busy {
                rows.push(button("Browse pane packs".into(), Action::BrowsePacks));
            }
            return rows;
        };
        for entry in index
            .iter()
            .filter(|e| {
                !packs
                    .installed
                    .keys()
                    .any(|name| name.eq_ignore_ascii_case(&e.name))
            })
            .filter(|e| !filter || PackBrowser::matches(e, query))
        {
            let name = format!("{} {}", entry.name, entry.version);
            let selected = packs.selected.as_deref() == Some(&entry.name);
            rows.push(PackRow {
                text: name,
                action: (!packs.busy).then(|| Action::PackInfo(entry.name.clone())),
                trailing: (!packs.busy)
                    .then(|| ("Install", Action::InstallPack(entry.name.clone()))),
                height: 38.0,
            });
            if selected {
                if let Some(detail) = &packs.detail {
                    rows.push(paragraph(detail));
                }
            }
        }
        if rows.is_empty() {
            rows.push(paragraph("No pane packs match."));
        }
        rows
    }

    pub(super) fn draw_pack_rows(&self, rows: &[PackRow], mut y: f32, width: f32) {
        for row in rows {
            let label_w = width - if row.trailing.is_some() { 116.0 } else { 0.0 };
            let interactive = if let Some(action) = &row.action {
                let hovered = self.hit(0.0, y, label_w, row.height, action.clone());
                if hovered {
                    self.fill_rr(
                        6.0,
                        y + 2.0,
                        label_w - 12.0,
                        row.height - 4.0,
                        10.0,
                        self.cc(self.fg(), 0.06),
                    );
                }
                true
            } else {
                false
            };
            let (format, color, inset) = if interactive {
                (&self.f.body, self.accent.get(), 0.0)
            } else {
                (&self.f.wrap, self.fg(), 6.0)
            };
            self.text(
                &row.text,
                format,
                22.0,
                y + inset,
                label_w - 44.0,
                row.height - inset,
                self.cc(color, 0.95),
            );
            if let Some((label, action)) = &row.trailing {
                self.button(
                    label,
                    width - 116.0,
                    y + 6.0,
                    94.0,
                    26.0,
                    self.accent.get(),
                    action.clone(),
                );
            }
            y += row.height;
        }
    }
}

impl Renderer {
    /// `key`'s value eased towards `target`. The first sight of a key starts at the target, so
    /// nothing animates on open.
    pub(super) fn ease(&self, key: &str, target: f32) -> f32 {
        self.tw(tween::key("settings", key), target, motion::QUICK)
    }

    /// One settings row at `y`, `w` wide: a switch, a few choices or the opacity slider. A
    /// `gut` (the big window) keeps a column at the right for the reset, and turns on the
    /// hover note and the "Custom" step of numbers.
    pub(super) fn setting_row(&self, row: Row, reset: Option<Action>, y: f32, w: f32, gut: f32) {
        let (fg, acc) = (self.fg(), self.accent.get());
        let key = row.key();
        // How wide the control is, to know where the label's room ends.
        let wide = gut > 0.0;
        let ctrl = match &row {
            Row::Switch(..) => 34.0,
            Row::Opacity(_) | Row::Glow(..) | Row::Hue(..) | Row::Vivid(..) => 206.0,
            Row::Hotkey(..) => 206.0,
            Row::Pick(_, _, o, ..) if wide && is_numeric(o) => 246.0,
            Row::Pick(..) => 206.0,
            Row::PickCustom(..) => 246.0,
        };
        let label_w = w - gut - 22.0 - ctrl - 30.0;
        if wide && !help(key).is_empty() && self.over(0.0, y, label_w.max(60.0), 30.0) {
            self.tip_now.set(Some((key, y)));
        }
        self.setting_row_body(row, y, w, gut);
        if let Some(a) = reset {
            // Always the same spot: the right edge of the row.
            let rx = w - 22.0 - 24.0;
            // A true circle, centred on the row, with a font icon centred in it.
            let hov = self.hit(rx, y + 3.0, 24.0, 24.0, a);
            let h = self.ease(&format!("r:{key}"), hov as u8 as f32);
            self.fill_rr(rx, y + 3.0, 24.0, 24.0, 12.0, self.cc(fg, 0.1 * h));
            self.glyph_s('\u{E7A7}', rx + 12.0, y + 15.0, self.cc(acc, 0.6 + 0.4 * h));
            if hov {
                self.tip_now.set(Some(("reset", y)));
            }
        }
    }

    /// Compare both opacity settings against the same backdrop.
    pub(super) fn settings_preview(&self, cfg: &Config, y: f32, w: f32) {
        let g = &cfg.general;
        let skin = crate::skin::Skin::from_name(&g.skin);
        let (a, b) = skin.body(self.light.get());
        let body = mix3(a, b, 0.55);
        let fg = self.fg();
        let acc = self.accent.get();
        self.fill_rr(0.0, y, w, 82.0, 14.0, self.cc(acc, 0.16));
        for (idle, x) in [(false, w * 0.25), (true, w * 0.75)] {
            let alpha = self.ease(
                if idle { "preview-idle" } else { "preview-open" },
                g.body_opacity(idle),
            );
            let pw = (w * 0.5 - 26.0).min(if idle { 96.0 } else { 180.0 });
            let ph = if idle { 14.0 } else { 34.0 };
            let cy = y + 30.0;
            self.fill_rr(
                x - pw / 2.0,
                cy - ph / 2.0,
                pw,
                ph,
                ph / 2.0,
                self.cc(body, alpha),
            );
            if !idle {
                let slots = g.layout().map(|(_, slot)| slot.to_owned());
                let tiles = super::home::visible_tiles(&slots);
                let center = (tiles.len() as f32 - 1.0) / 2.0;
                for (i, tile) in tiles.iter().enumerate() {
                    let icon = match *tile {
                        "mic" => '\u{E720}',
                        "awake" => '\u{E890}',
                        "timer" => '\u{E916}',
                        _ => '\u{E721}',
                    };
                    self.glyph_s(
                        icon,
                        x + (i as f32 - center) * pw * 0.28,
                        cy,
                        self.cc(fg, 0.93),
                    );
                }
                if tiles.is_empty() {
                    self.glyph_s('\u{E767}', x, cy, self.cc(fg, 0.93));
                }
            }
            let label = if idle { "Idle" } else { "Open" };
            self.text(
                &format!("{label}  {:.0}%", g.body_opacity(idle) * 100.0),
                &self.f.small_c,
                x - w / 4.0,
                y + 51.0,
                w / 2.0,
                20.0,
                self.cc(fg, 0.82),
            );
        }
    }

    /// The search field at the top of the settings window.
    pub(super) fn search_field(&self, query: &str, x: f32, y: f32, w: f32) {
        let (fg, acc) = (self.fg(), self.accent.get());
        let active = self.ease("settings-query", !query.is_empty() as u8 as f32);
        self.fill_rr(x, y, w, 34.0, 10.0, self.cc(fg, 0.055));
        self.stroke_rr(
            x + 0.5,
            y + 0.5,
            w - 1.0,
            33.0,
            10.0,
            self.cc(mix3(fg, acc, active), 0.1 + 0.55 * active),
            1.0,
            false,
        );
        // A still bar, not a blinking one: no idle frames.
        let cx = (x + 42.0 + self.caret_x(query, query.len())).min(x + w - 48.0);
        self.fill_rr(cx, y + 8.0, 1.5, 18.0, 0.75, self.cc(acc, 0.95 * active));
        // A magnifier.
        self.ring(x + 24.0, y + 16.0, 5.0, self.cc(fg, 0.55), 1.6);
        self.line(
            (x + 28.0, y + 20.0),
            (x + 32.0, y + 24.0),
            self.cc(fg, 0.55),
            1.6,
        );
        if query.is_empty() {
            self.text(
                "Search settings",
                &self.f.body,
                x + 46.0,
                y,
                w - 90.0,
                34.0,
                self.cc(GRAY, 0.9),
            );
        } else {
            self.text(
                query,
                &self.f.body,
                x + 42.0,
                y,
                w - 90.0,
                34.0,
                self.cc(fg, 0.95),
            );
            let hov = self.hit(x + w - 34.0, y + 5.0, 24.0, 24.0, Action::ClearSearch);
            let h = self.ease("h:clear", hov as u8 as f32);
            self.fill_rr(
                x + w - 34.0,
                y + 5.0,
                24.0,
                24.0,
                12.0,
                self.cc(fg, 0.1 * h),
            );
            let (cx, cy, r) = (x + w - 22.0, y + 17.0, 4.0);
            let c = self.cc(fg, 0.6 + 0.3 * h);
            self.line((cx - r, cy - r), (cx + r, cy + r), c, 1.5);
            self.line((cx - r, cy + r), (cx + r, cy - r), c, 1.5);
        }
    }

    pub(super) fn setting_row_body(&self, row: Row, y: f32, w: f32, gut: f32) {
        let (fg, acc) = (self.fg(), self.accent.get());
        let rw = w - gut;
        match row {
            Row::Switch(label, key, on) => {
                // The quick controls always show: that row only moves.
                let pinned = key == "panes.home";
                let hov =
                    !pinned && self.hit(10.0, y, w - 20.0, 30.0, Action::Set(key, Val::B(!on)));
                let h = self.ease(&format!("h:{key}"), hov as u8 as f32);
                if h > 0.01 {
                    self.fill_rr(10.0, y, w - 20.0, 30.0, 12.0, self.cc(fg, 0.06 * h));
                }
                self.text(
                    label,
                    &self.f.body,
                    22.0,
                    y,
                    rw - 90.0,
                    30.0,
                    self.cc(fg, 0.9),
                );
                let t = self.ease(&format!("s:{key}"), on as u8 as f32);
                let (kx, ky) = (rw - 22.0 - 34.0, y + 6.0);
                if pinned {
                    self.text(
                        "Always on",
                        &self.f.small_r,
                        kx - 20.0,
                        y,
                        54.0,
                        30.0,
                        self.cc(GRAY, 0.8),
                    );
                }
                // A pane's row also moves it along the tab strip.
                if let Some(pk) = key.strip_prefix("panes.") {
                    for (i, (glyph, dir)) in [('\u{E70E}', -1i8), ('\u{E70D}', 1)]
                        .into_iter()
                        .enumerate()
                    {
                        let cx = kx - 70.0 + i as f32 * 28.0;
                        self.round_btn(
                            cx,
                            y + 15.0,
                            11.0,
                            fg,
                            Action::PaneMove(pk_static(pk), dir),
                            |cx, cy, c| self.glyph(glyph, cx, cy, 11.0, c),
                        );
                    }
                }
                if !pinned && t < 0.99 {
                    self.stroke_rr(
                        kx,
                        ky,
                        34.0,
                        18.0,
                        9.0,
                        self.cc(fg, 0.4 * (1.0 - t)),
                        1.2,
                        false,
                    );
                }
                if !pinned && t > 0.01 {
                    self.fill_rr(kx, ky, 34.0, 18.0, 9.0, self.cc(acc, 0.95 * t));
                }
                let knob = mix3(fg, self.ink(), t);
                if !pinned {
                    self.circle(
                        kx + 9.0 + 16.0 * t,
                        ky + 9.0,
                        5.0 + t,
                        self.cc(knob, 0.7 + 0.25 * t),
                    );
                }
            }
            Row::Opacity(v) => {
                let name = if gut > 0.0 {
                    row_label_opacity()
                } else {
                    "Opacity"
                };
                let f = ((v - 0.4) / 0.6).clamp(0.0, 1.0);
                self.slider(
                    name,
                    "opacity",
                    f,
                    (v * 100.0).round(),
                    Action::Opacity,
                    y,
                    rw,
                );
            }
            Row::Glow(v, on) => {
                let f = (v / GLOW_MAX).clamp(0.0, 1.0);
                // Dimmed while the glow is off; dragging it turns the glow on.
                let ca = self.ca.get();
                let dim = self.ease("glow-on", on as u8 as f32);
                self.ca.set(ca * (0.4 + 0.6 * dim));
                self.slider(
                    "Glow strength",
                    "glow",
                    f,
                    (f * 100.0).round(),
                    Action::Glow,
                    y,
                    rw,
                );
                self.ca.set(ca);
            }
            Row::Hotkey(label, key, spec, taken, waiting) => {
                self.hotkey_row(label, key, &spec, taken, waiting, y, rw)
            }
            Row::Hue(h, s) => self.colour_slider(true, h, s, y, rw),
            Row::Vivid(s, h) => self.colour_slider(false, h, s, y, rw),
            // Numbers also get "Custom": lit, with the file's value beside it, when the value
            // is none of the steps.
            Row::Pick(label, key, opts, cur, off) if gut > 0.0 && is_numeric(&opts) => {
                let (cur, shown) = match off {
                    None => (cur, String::new()),
                    Some((_, Val::F(v))) if key == "general.idle_opacity" => {
                        (opts.len(), format!("{:.0}%", v * 100.0))
                    }
                    Some((text, _)) => (opts.len(), text),
                };
                self.pick_row(label, key, opts, cur, Some((key, shown)), y, w, gut)
            }
            Row::Pick(label, key, opts, cur, _) => {
                self.pick_row(label, key, opts, cur, None, y, w, gut)
            }
            Row::PickCustom(label, key, opts, cur, hint, shown) => {
                self.pick_row(label, key, opts, cur, Some((hint, shown)), y, w, gut)
            }
        }
    }

    /// A labelled slider, `f` (0..1) of the way along, with `pct` written beside it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn slider(
        &self,
        name: &str,
        id: &str,
        f: f32,
        pct: f32,
        action: Action,
        y: f32,
        rw: f32,
    ) {
        let (fg, acc) = (self.fg(), self.accent.get());
        let (bx, bw, bh) = (rw - 22.0 - 206.0 + 6.0, 194.0, 6.0);
        self.text(
            name,
            &self.f.body,
            22.0,
            y,
            (bx - 100.0).max(60.0),
            30.0,
            self.cc(fg, 0.9),
        );
        let pct = format!("{pct}%");
        self.text(
            &pct,
            &self.f.small,
            bx - 46.0,
            y,
            40.0,
            30.0,
            self.cc(GRAY, 0.9),
        );
        let hov = self.hit(bx - 6.0, y, bw + 12.0, 30.0, action);
        let h = self.ease(&format!("h:{id}"), hov as u8 as f32);
        let _ = (fg, bh);
        self.track(bx, y + 15.0, bw, f, acc, h, 1.0);
    }

    /// A hotkey: the chord in a field ("Off" when there is none). Clicking it waits for a new
    /// chord; another app owning the chord shows in amber beside it.
    #[allow(clippy::too_many_arguments)]
    fn hotkey_row(
        &self,
        label: &str,
        key: &'static str,
        spec: &str,
        taken: bool,
        waiting: bool,
        y: f32,
        rw: f32,
    ) {
        let (fg, acc) = (self.fg(), self.accent.get());
        let (fx, fw) = (rw - 22.0 - 206.0, 206.0);
        let amber = [0.96, 0.66, 0.2];
        let note = if waiting {
            "Backspace: off"
        } else if taken {
            "Taken by another app"
        } else {
            ""
        };
        let note_w = if note.is_empty() {
            0.0
        } else {
            text_w(note) + 14.0
        };
        self.text(
            label,
            &self.f.body,
            22.0,
            y,
            (fx - 30.0 - note_w).max(60.0),
            30.0,
            self.cc(fg, 0.9),
        );
        if !note.is_empty() {
            let c = if waiting {
                self.cc(GRAY, 0.95)
            } else {
                self.cc(amber, 1.0)
            };
            self.text(note, &self.f.small, fx - note_w, y, note_w, 30.0, c);
        }
        let hov = self.hit(fx, y + 3.0, fw, 24.0, Action::Hotkey(key));
        let h = self.ease(&format!("hk:{key}"), (hov || waiting) as u8 as f32);
        self.fill_rr(fx, y + 3.0, fw, 24.0, 12.0, self.cc(fg, 0.06 + 0.04 * h));
        if waiting {
            self.stroke_rr(
                fx + 0.5,
                y + 3.5,
                fw - 1.0,
                23.0,
                11.5,
                self.cc(acc, 0.9),
                1.3,
                false,
            );
        }
        let (text, c) = if waiting {
            ("Press keys · Esc cancels".to_string(), self.cc(acc, 1.0))
        } else if spec.is_empty() {
            ("Off".to_string(), self.cc(GRAY, 0.9))
        } else {
            (
                spec.split('+')
                    .map(str::trim)
                    .collect::<Vec<_>>()
                    .join(" + "),
                if taken {
                    self.cc(amber, 1.0)
                } else {
                    self.cc(fg, 0.95)
                },
            )
        };
        self.text(&text, &self.f.btn, fx, y + 3.0, fw, 24.0, c);
    }

    /// The custom skin's hue slider (a rainbow, its code beside it) or vividness slider (grey
    /// to the colour, its percent beside it). The thumb is the colour itself; the disc above
    /// shows the pill it makes.
    fn colour_slider(&self, hue: bool, h: f32, s: f32, y: f32, rw: f32) {
        let fg = self.fg();
        let (bx, bw) = (rw - 22.0 - 206.0 + 6.0, 194.0);
        let (name, id, f, action) = if hue {
            ("Skin colour", "hue", h, Action::Hue)
        } else {
            ("Vividness", "vivid", s, Action::Vivid)
        };
        self.text(
            name,
            &self.f.body,
            22.0,
            y,
            (bx - 100.0).max(60.0),
            30.0,
            self.cc(fg, 0.9),
        );
        let v = crate::skin::from_hue_vivid(h, s);
        let side = if hue {
            crate::skin::hex(v)
        } else {
            format!("{}%", (s * 100.0).round())
        };
        self.text(
            &side,
            &self.f.small,
            bx - 62.0,
            y,
            56.0,
            30.0,
            self.cc(GRAY, 0.9),
        );
        let hov = self.hit(bx - 6.0, y, bw + 12.0, 30.0, action);
        let hv = self.ease(&format!("h:{id}"), hov as u8 as f32);
        let rgb = |v: u32| [v >> 16, (v >> 8) & 0xFF, v & 0xFF].map(|c| c as f32 / 255.0);
        let (bh, cy) = (6.0 + 2.0 * hv, y + 15.0);
        // ponytail: the gradient is 48 flat steps, plenty at 194 px; a gradient brush if banding shows.
        let n = 48;
        let step = (bw - bh) / n as f32;
        self.circle(
            bx + bh / 2.0,
            cy,
            bh / 2.0,
            self.cc(
                rgb(if hue {
                    0xFF0000
                } else {
                    crate::skin::from_hue_vivid(h, 0.0)
                }),
                1.0,
            ),
        );
        self.circle(
            bx + bw - bh / 2.0,
            cy,
            bh / 2.0,
            self.cc(
                rgb(if hue {
                    0xFF0000
                } else {
                    crate::skin::from_hue_vivid(h, 1.0)
                }),
                1.0,
            ),
        );
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            let c = if hue {
                crate::skin::from_hue_vivid(t, 1.0)
            } else {
                crate::skin::from_hue_vivid(h, t)
            };
            self.fill_rr(
                bx + bh / 2.0 + i as f32 * step,
                cy - bh / 2.0,
                step + 0.6,
                bh,
                0.0,
                self.cc(rgb(c), 1.0),
            );
        }
        let kx = bx + bh / 2.0 + (bw - bh) * f.clamp(0.0, 1.0);
        let r = 7.0 + 1.5 * hv;
        self.circle(kx, cy, r, self.cc(rgb(v), 1.0));
        self.ring(kx, cy, r, self.cc(fg, 0.9), 2.0);
    }

    /// Steps in a pill, the lit one sliding to the chosen step. With `custom`, one more
    /// segment ("Custom") opens `config.toml` at the setting; it is lit, and the file's value
    /// shown beside the label, when the value is none of the steps.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pick_row(
        &self,
        label: &str,
        key: &'static str,
        opts: Vec<Choice>,
        cur: usize,
        custom: Option<(&'static str, String)>,
        y: f32,
        w: f32,
        gut: f32,
    ) {
        let (fg, acc) = (self.fg(), self.accent.get());
        let extra = custom.is_some() as usize;
        let pw = if key == "general.idle_opacity" && w >= 490.0 {
            304.0
        } else {
            206.0 + 40.0 * extra as f32
        };
        let px = w - gut - 22.0 - pw;
        // The value in the file, when it is none of the steps, sits just left of the control.
        let shown_w =
            custom.as_ref().map_or(
                0.0,
                |(_, s)| if s.is_empty() { 0.0 } else { text_w(s) + 14.0 },
            );
        self.text(
            label,
            &self.f.body,
            22.0,
            y,
            (px - 30.0 - shown_w).max(60.0),
            30.0,
            self.cc(fg, 0.9),
        );
        if let Some((_, shown)) = &custom {
            if shown_w > 0.0 {
                self.text(
                    shown,
                    &self.f.small,
                    px - shown_w,
                    y,
                    shown_w,
                    30.0,
                    self.cc(acc, 0.95),
                );
            }
        }
        self.fill_rr(px, y + 3.0, pw, 24.0, 8.0, self.cc(fg, 0.055));
        let idle = key == "general.idle_opacity";
        let bonus = if idle { 36.0 } else { 0.0 };
        let sw = (pw - bonus) / (opts.len() + extra) as f32;
        // The lit segment slides to the chosen one.
        let at = self.ease(&format!("p:{key}"), cur as f32);
        self.fill_rr(
            px + at * sw + bonus * at.min(1.0) + 2.0,
            y + 5.0,
            sw + bonus * (1.0 - at).max(0.0) - 4.0,
            20.0,
            6.0,
            self.cc(if key == "general.skin" { fg } else { acc }, 0.26),
        );
        let segments = opts
            .into_iter()
            .map(|(name, v)| match (key, v) {
                // The Custom disc writes a colour, not the word.
                ("general.skin", Val::S("custom")) => {
                    (name, Action::SkinColor(crate::skin::custom()))
                }
                _ => (name, Action::Set(key, v)),
            })
            .chain(custom.map(|(hint, _)| ("Custom", Action::EditConfig(hint))));
        for (j, (name, action)) in segments.enumerate() {
            let x = px + j as f32 * sw + if j > 0 { bonus } else { 0.0 };
            let sw = sw + if j == 0 { bonus } else { 0.0 };
            let hov = self.hit(x, y + 3.0, sw, 24.0, action);
            let on = j == cur;
            let h = self.ease(&format!("ph:{key}:{j}"), (hov && !on) as u8 as f32);
            if h > 0.01 {
                self.fill_rr(
                    x + 2.0,
                    y + 5.0,
                    sw - 4.0,
                    20.0,
                    10.0,
                    self.cc(fg, 0.07 * h),
                );
            }
            let a = if on { 1.0 } else { 0.62 + 0.38 * h };
            if key == "general.skin" {
                // A disc of the skin's body with a dot of its glow; the name sits left of the row.
                let skin = crate::skin::Skin::ALL[j.min(crate::skin::Skin::ALL.len() - 1)];
                let (cx, cy) = (x + sw / 2.0, y + 15.0);
                let (_, bottom) =
                    skin.body(self.light.get() && skin != crate::skin::Skin::Graphite);
                self.circle(cx, cy, 8.5, self.cc(bottom, 1.0));
                self.circle(
                    cx,
                    cy,
                    3.5,
                    self.cc(skin.glow(), if on { 1.0 } else { 0.8 }),
                );
                if skin == crate::skin::Skin::Custom {
                    // A rainbow rim, so the disc reads as "pick any colour", not one more skin.
                    let rgb =
                        |v: u32| [v >> 16, (v >> 8) & 0xFF, v & 0xFF].map(|c| c as f32 / 255.0);
                    for i in 0..40 {
                        let t = i as f32 / 40.0;
                        let (s, c) = (t * std::f32::consts::TAU).sin_cos();
                        self.circle(
                            cx + 9.0 * s,
                            cy - 9.0 * c,
                            1.6,
                            self.cc(rgb(crate::skin::from_hue_vivid(t, 0.85)), 0.75 + 0.25 * a),
                        );
                    }
                } else {
                    self.ring(cx, cy, 8.5, self.cc(fg, 0.25 + 0.25 * a), 1.0);
                }
                if on {
                    self.text(
                        name,
                        &self.f.small,
                        px - 62.0,
                        y,
                        56.0,
                        30.0,
                        self.cc(GRAY, 0.95),
                    );
                }
                continue;
            }
            self.text(name, &self.f.btn, x, y + 3.0, sw, 24.0, self.cc(fg, a));
        }
    }
}

/// The pane key as a `&'static str` (`Action` holds static names).
fn pk_static(k: &str) -> &'static str {
    crate::ui_state::Panel::from_key(k).map_or("", |p| p.key())
}
