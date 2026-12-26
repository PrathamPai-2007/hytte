//! The pill itself: its shape, glow and background, the bubble, and scene switching.

use super::*;

/// Room around the pill in the cached background, for the glow (as in `Renderer::plan`).
const BG_MARGIN: f32 = 28.0;

/// What the background is painted from, besides the theme and skin.
struct BgPaint<'a> {
    g: &'a ID2D1PathGeometry,
    h: f32,
    /// Glow strength (the spring times the setting), before any breathing.
    gl: f32,
    rgb: [f32; 3],
    body_alpha: f32,
    hover: f32,
    /// How much shadow the pill casts (0 while it is a bar or compact).
    shadow: f32,
}

/// The background of a steady pill, kept as pictures (see `Renderer::background`).
#[derive(Default)]
pub(super) struct BgCache {
    /// What the last frame's background depended on.
    last: Option<[u32; 14]>,
    layers: Option<BgLayers>,
}

struct BgLayers {
    glow: Option<ID2D1Bitmap>,
    body: Option<ID2D1Bitmap>,
    /// Size in device pixels.
    w: f32,
    h: f32,
}

impl Renderer {
    // ------------------------------------------------------------------ shape

    pub(super) fn pill_geometry(
        &self,
        w: f32,
        h: f32,
        rb: f32,
        e: f32,
    ) -> Option<ID2D1PathGeometry> {
        let key = [w.to_bits(), h.to_bits()];
        if let Some((k, g)) = self.geom.borrow().as_ref() {
            if *k == key {
                return Some(g.clone());
            }
        }
        let g = self.build_pill_geometry(w, h, rb, e)?;
        *self.geom.borrow_mut() = Some((key, g.clone()));
        Some(g)
    }

    pub(super) fn build_pill_geometry(
        &self,
        w: f32,
        h: f32,
        rb: f32,
        e: f32,
    ) -> Option<ID2D1PathGeometry> {
        unsafe {
            let g = self.factory.CreatePathGeometry().ok()?;
            let s = g.Open().ok()?;
            let arc = |x: f32, y: f32, r: f32, cw: bool| D2D1_ARC_SEGMENT {
                point: v(x, y),
                size: D2D_SIZE_F {
                    width: r,
                    height: r,
                },
                rotationAngle: 0.0,
                sweepDirection: if cw {
                    D2D1_SWEEP_DIRECTION_CLOCKWISE
                } else {
                    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                },
                arcSize: D2D1_ARC_SIZE_SMALL,
            };
            s.BeginFigure(v(-e, 0.0), D2D1_FIGURE_BEGIN_FILLED);
            s.AddLine(v(w + e, 0.0));
            if e > 0.5 {
                s.AddArc(&arc(w, e, e, false));
            }
            // The bottom corners ease out of the sides (continuous curvature), in whatever
            // room the ears and the width leave.
            let room = (h - e).min(w / 2.0).max(0.0);
            smooth_corner(&s, w, h, 1, rb, room);
            smooth_corner(&s, 0.0, h, 2, rb, room);
            s.AddLine(v(0.0, e));
            if e > 0.5 {
                s.AddArc(&arc(-e, 0.0, e, false));
            }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close().ok()?;
            Some(g)
        }
    }

    /// The pill's background: glow, body, tint, rim and hover sheen.
    ///
    /// It is most of what a frame costs (stroking and filling the silhouette on the CPU
    /// renderer), and in a steady pill it is the same picture every frame while a spinner or
    /// the equaliser moves in front of it. So once it has been the same for two frames it is
    /// painted into two bitmaps (the glow, and everything else) and copied from them until
    /// something it depends on changes. While the pill resizes or the glow fades it is painted
    /// directly, as before.
    pub(super) fn background(&self, fr: &Frame, w: f32, h: f32) {
        let an = fr.anim;
        if an.scene == Scene::Sentinel {
            self.fill_rr(0.0, 0.0, w, h, h / 2.0, color(self.fg(), 0.30));
            return;
        }
        let rb = (h * 0.5).min(24.0);
        let e = if h > 18.0 { (h * 0.3).min(8.0) } else { 0.0 };
        let Some(g) = self.pill_geometry(w, h, rb, e) else {
            return;
        };
        // The glow's strength, and the breathing of a waiting agent's. The breath only moves
        // the glow outside the pill: the tint inside holds, so the cached body stays valid
        // through the commonest long wait.
        let gl = an.glow.pos as f32 * fr.model.glow_gain;
        let breath = if matches!(an.scene, Scene::CompactTask | Scene::ExpTasks)
            && fr.model.primary().is_some_and(|t| t.needs_input())
        {
            0.72 + 0.28 * (self.t.get() * 4.0).sin()
        } else {
            1.0
        };
        // Soften wallpaper contrast behind the single line of track information.
        let media = if an.scene == Scene::CompactMedia {
            an.content()
        } else if an.prev == Scene::CompactMedia {
            an.out()
        } else {
            0.0
        };
        let opacity = fr.model.body_alpha;
        let p = BgPaint {
            g: &g,
            h,
            gl,
            rgb: an.glow_rgb,
            body_alpha: opacity + (1.0 - opacity) * opacity * media,
            hover: an.hover.pos as f32,
            // Open panes cast a soft shadow, growing in as the pill opens. Not through a body
            // you can see through: it would darken the inside.
            shadow: ((h - 48.0) / 40.0).clamp(0.0, 1.0)
                * ((fr.model.body_alpha - 0.6) / 0.35).clamp(0.0, 1.0),
        };
        // Where the bitmaps sit: whole device pixels, with the pill's sub-pixel phase kept
        // inside them, so a copy lands exactly where the direct painting would.
        let dev_x = (self.ox.get() - BG_MARGIN) * self.scale;
        let (ix, frac) = (dev_x.floor(), dev_x - dev_x.floor());
        let key = [
            w.to_bits(),
            h.to_bits(),
            self.scale.to_bits(),
            frac.to_bits(),
            gl.to_bits(),
            p.rgb[0].to_bits(),
            p.rgb[1].to_bits(),
            p.rgb[2].to_bits(),
            p.body_alpha.to_bits(),
            self.light.get() as u32,
            self.skin.get() as u32,
            self.skin.get().cache_key().to_bits(),
            p.hover.to_bits(),
            p.shadow.to_bits(),
        ];
        let mut c = self.bg.borrow_mut();
        let steady = c.last == Some(key);
        c.last = Some(key);
        if !steady {
            c.layers = None;
        } else if c.layers.is_none() {
            c.layers = self.bg_layers(&p, w, frac);
        }
        match &c.layers {
            Some(l) => unsafe {
                let mut old = Matrix3x2::default();
                self.rt.GetTransform(&mut old);
                self.rt.SetTransform(&mat(1.0, 0.0, 0.0));
                let dest = rect(ix, 0.0, l.w, l.h);
                for (bmp, opacity) in [(&l.glow, breath), (&l.body, 1.0)] {
                    if let Some(b) = bmp {
                        self.rt.DrawBitmap(
                            b,
                            Some(&dest),
                            opacity,
                            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                            None,
                        );
                    }
                }
                self.rt.SetTransform(&old);
            },
            None => {
                drop(c);
                self.paint_glow(&self.rt, &p, breath);
                self.paint_body(&self.rt, &p, w);
            }
        }
    }

    /// The two bitmaps of a steady background, or None if they can't be made (it is then
    /// painted directly).
    fn bg_layers(&self, p: &BgPaint, w: f32, frac: f32) -> Option<BgLayers> {
        let s = self.scale;
        let (pw, ph) = (
            ((w + 2.0 * BG_MARGIN) * s).ceil() + 1.0,
            ((p.h + BG_MARGIN) * s).ceil(),
        );
        let layer = |paint: &dyn Fn(&ID2D1RenderTarget)| -> Option<ID2D1Bitmap> {
            // SAFETY: plain Direct2D calls on a target made here; the size is a valid struct.
            unsafe {
                let size = D2D_SIZE_U {
                    width: pw as u32,
                    height: ph as u32,
                };
                let t = self
                    .rt
                    .CreateCompatibleRenderTarget(
                        None,
                        Some(&size),
                        None,
                        D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
                    )
                    .ok()?;
                let rt: ID2D1RenderTarget = t.cast().ok()?;
                rt.BeginDraw();
                rt.Clear(Some(&color(WHITE, 0.0)));
                rt.SetTransform(&Matrix3x2 {
                    M11: s,
                    M12: 0.0,
                    M21: 0.0,
                    M22: s,
                    M31: BG_MARGIN * s + frac,
                    M32: 0.0,
                });
                paint(&rt);
                rt.EndDraw(None, None).ok()?;
                t.GetBitmap().ok()
            }
        };
        let glow = if p.gl > 0.01 {
            Some(layer(&|rt| self.paint_glow(rt, p, 1.0))?)
        } else {
            None
        };
        let body = Some(layer(&|rt| self.paint_body(rt, p, w))?);
        Some(BgLayers {
            glow,
            body,
            w: pw,
            h: ph,
        })
    }

    /// Soft glow: stacked widening strokes under the body, at `breath` of their strength.
    fn paint_glow(&self, rt: &ID2D1RenderTarget, p: &BgPaint, breath: f32) {
        let gl = p.gl * breath;
        if gl <= 0.01 {
            return;
        }
        // Five strokes, each standing in for a pair of the nine it replaced: stroking
        // the silhouette is the costliest thing a frame does.
        for j in 1..=5 {
            let k = |i: i32| (1.0 - i as f32 / 10.0).powi(2);
            let a = gl * 0.075 * (k(2 * j - 1) + k(2 * j));
            // SAFETY: a valid geometry, brush and stroke style.
            unsafe {
                rt.DrawGeometry(
                    p.g,
                    self.solid(color(p.rgb, a)),
                    j as f32 * 4.4,
                    &self.round,
                );
            }
        }
    }

    /// A soft shadow under the lower half of an open pill: dark strokes of the silhouette,
    /// widening and fading, moved down a little. The top half is left out (it would smudge the
    /// ears at the screen edge); the inner half of each stroke is under the body.
    fn paint_shadow(&self, rt: &ID2D1RenderTarget, p: &BgPaint, w: f32) {
        if p.shadow <= 0.01 {
            return;
        }
        let k = if self.light.get() { 0.55 } else { 1.0 };
        // SAFETY: valid geometry, brush and stroke style; the transform is restored.
        unsafe {
            let mut old = Matrix3x2::default();
            rt.GetTransform(&mut old);
            rt.PushAxisAlignedClip(
                &rect(
                    -BG_MARGIN,
                    p.h * 0.45,
                    w + 2.0 * BG_MARGIN,
                    p.h * 0.55 + BG_MARGIN,
                ),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
            rt.SetTransform(&Matrix3x2 {
                M32: old.M32 + 5.0 * old.M22,
                ..old
            });
            for j in 1..=4 {
                let a = p.shadow * k * 0.055 * (1.0 - j as f32 / 5.0);
                rt.DrawGeometry(
                    p.g,
                    self.solid(color([0.0; 3], a)),
                    j as f32 * 6.0,
                    &self.round,
                );
            }
            rt.SetTransform(&old);
            rt.PopAxisAlignedClip();
        }
    }

    /// Shadow, body, tint, rim and hover sheen.
    fn paint_body(&self, rt: &ID2D1RenderTarget, p: &BgPaint, w: f32) {
        let (g, h) = (p.g, p.h);
        self.paint_shadow(rt, p, w);
        // SAFETY: valid geometry and brushes throughout.
        unsafe {
            // Body: near-black with a faint vertical gradient.
            match self.body_brush() {
                Some(b) => {
                    b.SetEndPoint(v(0.0, h.max(1.0)));
                    b.SetOpacity(p.body_alpha);
                    rt.FillGeometry(g, &b, None::<&ID2D1Brush>)
                }
                None => rt.FillGeometry(
                    g,
                    self.solid(color(self.body_colors().0, p.body_alpha)),
                    None::<&ID2D1Brush>,
                ),
            }
            // Keep the rim visible against both light and dark desktop backgrounds.
            let fg = self.skin.get().rim(self.fg(), self.light.get());
            let rim = self.grad(
                Grad::Rim,
                [fg[0], fg[1], fg[2], self.light.get() as u8 as f32],
                &[(0.0, fg, 0.05), (0.72, fg, 0.11), (1.0, fg, 0.24)],
            );
            match rim {
                Some(b) => {
                    b.SetEndPoint(v(0.0, h.max(1.0)));
                    rt.DrawGeometry(g, &b, 1.0, &self.round);
                }
                None => rt.DrawGeometry(g, self.solid(color(fg, 0.07)), 1.0, &self.round),
            }
            if p.hover > 0.01 {
                rt.FillGeometry(
                    g,
                    self.solid(color(self.fg(), 0.025 * p.hover)),
                    None::<&ID2D1Brush>,
                );
            }
        }
    }

    /// Give the background bitmaps back (the pill has been still for a while, or the device
    /// that made them is gone).
    pub fn drop_background(&self) {
        *self.bg.borrow_mut() = BgCache::default();
    }

    /// Whether the last frame took its background from the bitmaps.
    #[cfg(test)]
    pub(super) fn background_cached(&self) -> bool {
        self.bg.borrow().layers.is_some()
    }

    // ----------------------------------------------------------------- scenes

    /// The small pill split off to the right of a compact one: it slides out from behind the
    /// main pill as the spring runs, and slides back in when the second activity ends.
    pub(super) fn bubble(&self, fr: &Frame, pw: f32, ph: f32) {
        let an = fr.anim;
        let s = an.bubble.pos as f32;
        let Some(kind) = an.bubble_kind.filter(|_| s > 0.01) else {
            return;
        };
        let bw = kind.width();
        let bh = ph.min(32.0);
        let x = kind.x(pw, s);
        let a = s.clamp(0.0, 1.0);
        let (_, bottom) = self.body_colors();
        // Hangs from the top edge like the pill: its top corners are above the screen.
        self.fill_rr(x, -bh / 2.0, bw, bh * 1.5, bh / 2.0, color(bottom, a));
        self.stroke_rr(
            x,
            -bh / 2.0,
            bw,
            bh * 1.5,
            bh / 2.0,
            color(self.fg(), 0.07 * a),
            1.0,
            false,
        );
        let cy = bh / 2.0;
        match kind {
            Bubble::Timer => {
                let wall = crate::timer::now_ms();
                let Some(t) = fr.model.glance_timer(wall) else {
                    return;
                };
                let left = t.remaining_ms(wall);
                let col = super::timer::status_color(t, wall);
                self.ca.set(a);
                let clock = if left >= 3_600_000 {
                    format!("{}:{:02}h", left / 3_600_000, (left / 60_000) % 60)
                } else {
                    fmt_clock(left)
                };
                self.digits(
                    &clock,
                    &self.f.btn,
                    x,
                    cy - 8.0,
                    bw,
                    16.0,
                    self.cc(col, 1.0),
                    None,
                );
            }
            Bubble::Media => {
                self.ca.set(a);
                self.art_tile(x + (bw - 20.0) / 2.0, cy - 10.0, 20.0, 10.0);
            }
        }
        self.ca.set(1.0);
    }

    pub(super) fn scene(&self, fr: &Frame, w: f32, h: f32) {
        self.bubble(fr, w, h);
        self.background(fr, w, h);
        let an = fr.anim;
        if an.scene == Scene::Sentinel {
            return;
        }
        if let Some(t) = fr
            .model
            .glance_timer(crate::timer::now_ms())
            // The expanded Timer pane shows the individual countdowns.
            .filter(|_| {
                matches!(
                    an.scene,
                    Scene::Idle | Scene::CompactTask | Scene::CompactMedia
                )
            })
        {
            let m = fr.model;
            let centre = an.scene == Scene::Idle && m.idle_badges() == 0;
            self.timer_filament(t, w, h, centre, if m.mic_muted { LOCK_W } else { 0.0 });
        }
        let m = fr.model;
        let lock = if m.mic_muted { LOCK_W } else { 0.0 };
        let pad_r = m.compact_padding();
        let fit = ((h - 14.0) / 10.0).clamp(0.0, 1.0);
        // Keyboard mode: the scene and its tabs sit above a line of key hints.
        let hint = if m.keyboard && crate::ui_state::hinted(an.scene) {
            crate::ui_state::KB_HINT_H
        } else {
            0.0
        };
        let full_h = h;
        let h = h - hint;
        self.morph.set(self.morph_for(fr));
        self.pad_r.set(pad_r);
        self.hero_right
            .set(w - 14.0 - pad_r - if m.visible_count() > 1 { 28.0 } else { 0.0 });
        // Every scene still visible, back to front (`Anim::shown`). The ones being left are
        // clipped to the pill as it changes size and are not interactive: no hover, and their
        // hit areas are dropped.
        let mut c = 1.0;
        for s in an.shown().iter() {
            if s.live {
                c = s.alpha;
                self.ca.set(s.alpha * fit);
                unsafe {
                    self.rt
                        .SetTransform(&mat(self.scale, self.ox.get() + s.dx, s.dy))
                };
                if s.alpha < 1.0 {
                    self.stagger.set(Some((s.alpha, fit, s.dx, s.dy)));
                }
                // Fully shown, and shown the frame before too: something appearing now is new.
                self.steady
                    .set(s.alpha >= 1.0 && self.prev_live.get() == Some(s.scene));
                self.prev_live.set(Some(s.scene));
                self.focus_live.set(true);
                self.content(fr, s.scene, w, h, pad_r);
                self.focus_live.set(false);
                self.stagger.set(None);
                self.steady.set(false);
                continue;
            }
            self.ca.set(s.alpha * fit);
            let mouse = self.mouse.take();
            let n = self.hits.borrow().len();
            unsafe {
                self.rt
                    .SetTransform(&mat(self.scale, self.ox.get() + s.dx, s.dy));
                self.rt
                    .PushAxisAlignedClip(&rect(0.0, 0.0, w, h), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            // dt = 0: progress smoothing already advances once this frame, in the live scene.
            let old = Frame { dt: 0.0, ..*fr };
            // Keep the same group offsets when an arriving pane becomes outgoing.
            self.stagger.set(Some((s.alpha, fit, s.dx, s.dy)));
            self.content(&old, s.scene, w, h, pad_r);
            self.stagger.set(None);
            unsafe { self.rt.PopAxisAlignedClip() };
            self.hits.borrow_mut().truncate(n);
            self.mouse.set(mouse);
        }
        self.tab_strip(fr, w, h, fit);
        if m.panes.inbox
            && m.inbox.unread
            && m.has_inbox_items()
            && Panel::of(an.scene)
                .is_some_and(|p| !matches!(p, Panel::Home | Panel::Inbox | Panel::Search))
            && w > 340.0
            && h > 60.0
        {
            self.ca.set(fit * c);
            self.round_btn(
                20.0,
                h - 14.0,
                10.0,
                BLUE,
                Action::OpenInbox(false),
                |x, y, col| {
                    self.glyph('\u{E715}', x, y, 12.0, col);
                },
            );
            self.ca.set(fit);
        }
        if hint > 0.0 {
            self.text(
                m.kb_hint(),
                &self.f.small_c,
                0.0,
                full_h - hint - 2.0,
                w,
                hint,
                self.cc(GRAY, 0.85 * c),
            );
        }
        self.morph.set(None);
        // The quick controls spell out the mic state (its tile), not the camera's: keep the dots.
        let home = an.scene == Scene::ExpHome;
        if m.privacy_active() {
            let cy = if h < 40.0 { h / 2.0 } else { 16.0 };
            self.privacy_dots(
                m,
                w - 14.0 - lock,
                cy,
                !matches!(
                    an.scene,
                    Scene::Idle | Scene::CompactTask | Scene::CompactMedia
                ),
            );
        }
        if m.mic_muted
            && !home
            && !matches!(
                an.scene,
                Scene::ExpDrop
                    | Scene::Place
                    | Scene::ExpChip
                    | Scene::ExpTimer
                    | Scene::ExpTimerDone
            )
        {
            let cy = if h < 40.0 { h / 2.0 } else { 16.0 };
            self.mute_badge(w - 14.0 - 6.0, cy);
        }
    }

    /// Body of one scene (and its tab strip), in pill-local coordinates.
    pub(super) fn content(&self, fr: &Frame, scene: Scene, w: f32, h: f32, pad_r: f32) {
        let inset = scene.header_height();
        if inset == 0.0 {
            return self.pane_body(fr, scene, w, h, pad_r);
        }
        let Some(panel) = Panel::of(scene) else {
            return;
        };
        let mut saved = Matrix3x2::default();
        unsafe { self.rt.GetTransform(&mut saved) };
        let mut translated = saved;
        translated.M32 += inset * self.scale;
        let origin = self.oy.replace(inset);
        unsafe { self.rt.SetTransform(&translated) };
        self.pane_body(fr, scene, w, (h - inset).max(0.0), pad_r);
        self.oy.set(origin);
        unsafe { self.rt.SetTransform(&saved) };
        self.group(0);
        let accent = self.accent.get();
        self.circle(29.0, 22.0, 13.0, self.cc(accent, 0.18));
        self.glyph(panel_glyph(panel), 29.0, 22.0, 14.0, self.cc(accent, 1.0));
        self.text(
            fr.model.panel_label(panel),
            &self.f.big,
            51.0,
            9.0,
            w - 150.0,
            26.0,
            self.cc(self.fg(), 1.0),
        );
        if !fr.model.timer_panel {
            self.round_btn(
                w - 30.0 - pad_r,
                22.0,
                13.0,
                accent,
                Action::OpenSearch,
                |x, y, c| self.glyph('\u{E721}', x, y, 13.0, c),
            );
        }
    }

    fn pane_body(&self, fr: &Frame, scene: Scene, w: f32, h: f32, pad_r: f32) {
        let empty = match scene {
            Scene::ExpMedia if fr.model.media.is_none() => Some("Nothing is playing"),
            Scene::ExpShelf if fr.model.shelf.is_empty() && !fr.model.clips_shown() => {
                Some("Drop a file or text here")
            }
            Scene::ExpAgents if fr.model.agent_count() == 0 => Some("No coding agents are active"),
            Scene::ExpTasks if fr.model.shell_count() == 0 && fr.model.ports.is_empty() => {
                Some("No active commands or dev servers")
            }
            Scene::ExpPower if fr.model.power.is_none() => {
                Some("Battery information is unavailable")
            }
            _ => None,
        };
        if let Some(text) = empty {
            self.text(
                text,
                &self.f.small_l,
                20.0,
                10.0,
                w - 40.0,
                24.0,
                self.cc(self.fg(), 0.7),
            );
            return;
        }
        match scene {
            Scene::Sentinel => {}
            Scene::Idle => self.idle(fr, w, h),
            Scene::CompactTask => self.compact_task(fr, w, h, pad_r),
            Scene::CompactMedia => self.compact_media(fr, w, h, pad_r),
            Scene::ExpTasks => self.exp_tasks(fr, w, h),
            Scene::ExpMedia => self.exp_media(fr, w, h),
            Scene::ExpShelf => self.exp_shelf(fr, w, h),
            Scene::ExpHome => self.exp_home(fr, w, h),
            Scene::ExpPower => self.exp_power(fr, w, h),
            Scene::ExpAgents => self.exp_agents(fr, w, h),
            Scene::ExpNudge => self.exp_nudge(fr, w, h),
            Scene::ExpNotes => self.exp_notes(fr, w, h),
            Scene::ExpTodo => self.exp_todo(fr, w, h),
            Scene::ExpWeather => self.exp_weather(fr, w, h),
            Scene::ExpAsk => self.exp_ask(fr, w, h),
            Scene::ExpInbox => self.exp_inbox(fr, w),
            Scene::ExpSearch => self.exp_search(fr, w),
            Scene::ExpProjects => self.exp_projects(fr, w),
            Scene::ExpAi => self.exp_ai(fr, w, h),
            Scene::ExpScript(i) => self.exp_script(fr, i, w, h),
            Scene::ExpDrop => self.exp_drop(fr.model, w, h),
            Scene::Place => self.exp_place(w, h),
            Scene::ExpChip => self.exp_chip(fr, w, h),
            Scene::ExpTimer => self.exp_timer(fr, w, h),
            Scene::ExpTimerDone => self.exp_timer_done(fr, w, h),
            Scene::ExpCharge => self.exp_charge(fr, w, h),
        }
        if matches!(scene, Scene::ExpTasks | Scene::ExpAgents) {
            if let Some(task) = fr.model.primary() {
                self.fill_rr(18.0, 2.0, 28.0, 2.0, 1.0, self.cc(task_color(task), 0.85));
            }
        }
    }

    /// Progress of a compact <-> expanded transition of the same subject (media with media,
    /// the task list with the compact task), taken from the pill's own height spring so the
    /// shared elements move exactly as fast as the pill grows. None for any other change.
    pub(super) fn morph_for(&self, fr: &Frame) -> Option<f32> {
        let an = fr.anim;
        let exp = match (an.prev, an.scene) {
            (Scene::CompactMedia, Scene::ExpMedia) | (Scene::ExpMedia, Scene::CompactMedia) => {
                Scene::ExpMedia
            }
            (Scene::CompactTask, Scene::ExpTasks) | (Scene::ExpTasks, Scene::CompactTask) => {
                Scene::ExpTasks
            }
            _ => return None,
        };
        let he = fr.model.size(exp).1 as f32;
        Some(((an.rect.h.pos as f32 - 32.0) / (he - 32.0)).clamp(0.0, 1.0))
    }

    /// Where an element shared by a compact scene and its expanded twin goes. While the pill
    /// morphs it slides between `compact` and `exp` and is drawn fully opaque (so the
    /// cross-fading old and new scenes don't dim it); otherwise it is at `natural`. Returns
    /// the rect and what to restore with `hero_end`. The scenes' own slide-and-drift offsets
    /// are dropped too, or the outgoing and incoming copies would sit a few pixels apart.
    pub(super) fn hero(
        &self,
        compact: [f32; 4],
        exp: [f32; 4],
        natural: [f32; 4],
    ) -> ([f32; 4], Option<(f32, Matrix3x2)>) {
        match self.morph.get() {
            Some(p) => {
                let mut r = [0.0; 4];
                for i in 0..4 {
                    r[i] = compact[i] + (exp[i] - compact[i]) * p;
                }
                let mut m = Matrix3x2::default();
                // SAFETY: `m` is a valid out-struct for the call.
                unsafe {
                    self.rt.GetTransform(&mut m);
                    self.rt.SetTransform(&mat(self.scale, self.ox.get(), 0.0));
                }
                (r, Some((self.ca.replace(1.0), m)))
            }
            None => (natural, None),
        }
    }

    /// Width of a task row's label in the expanded list.
    pub(super) fn exp_label_w(w: f32, t: &TaskView) -> f32 {
        w - 42.0 - 74.0 - if t.running() { 0.0 } else { 24.0 } - 22.0
    }

    /// The compact task label's rect and the same label's rect in the first expanded row.
    pub(super) fn label_ends(&self, w: f32, t: &TaskView) -> ([f32; 4], [f32; 4]) {
        (
            [38.0, 6.0, self.hero_right.get() - 62.0 - 46.0, 17.0],
            [42.0, 17.0, Self::exp_label_w(w, t), 20.0],
        )
    }

    /// The equaliser's spot in compact media (pill height 32) and in the media pane.
    pub(super) fn eq_ends(&self, w: f32) -> ([f32; 4], [f32; 4]) {
        let right_c = w - 10.0 - self.pad_r.get();
        (
            [right_c - 16.0, 16.0 - 7.0, 14.0, 0.0],
            [w - 16.0 - 18.0, 18.0, 14.0, 0.0],
        )
    }

    /// The task's right-hand value (percent, time) in the compact pill and in the first row of
    /// the list: right-aligned, so what matters is where each box ends.
    pub(super) fn value_ends(&self, w: f32, t: &TaskView) -> ([f32; 4], [f32; 4]) {
        let close_w = if t.running() { 0.0 } else { 24.0 };
        let right_c = self.hero_right.get();
        (
            [right_c - 62.0, 16.0 - 10.0, 62.0, 17.0],
            [w - 16.0 - close_w - 74.0, 10.0 + 8.0, 74.0, 18.0],
        )
    }

    pub(super) fn hero_end(&self, saved: Option<(f32, Matrix3x2)>) {
        if let Some((a, m)) = saved {
            self.ca.set(a);
            unsafe { self.rt.SetTransform(&m) };
        }
    }
}
