//! Brushes, shapes, text, buttons and icons: the drawing primitives the scenes are made of.

use super::*;

impl Renderer {
    /// Raised pane surface. The tint keeps the same contrast hierarchy in both themes.
    pub(super) fn surface(&self, x: f32, y: f32, w: f32, h: f32, tint: [f32; 3], emphasis: f32) {
        if w < 2.0 || h < 2.0 {
            return;
        }
        let r = (h * 0.32).min(R_CARD);
        let e = emphasis.clamp(0.0, 1.0);
        let tone = mix3(self.fg(), tint, 0.27 + 0.54 * e);
        self.fill_rr(x, y, w, h, r, self.cc(tone, 0.075 + 0.10 * e));
        self.stroke_rr(
            x + 0.5,
            y + 0.5,
            w - 1.0,
            h - 1.0,
            r - 0.5,
            self.cc(tone, 0.055 + 0.22 * e),
            1.0,
            false,
        );
    }

    // ---------------------------------------------------------------- helpers

    /// A vertical gradient brush from cache `slot`, rebuilt only when `key` changes. Its end
    /// points and opacity are the caller's to set per frame.
    pub(super) fn grad(
        &self,
        slot: Grad,
        key: [f32; 4],
        stops: &[(f32, [f32; 3], f32)],
    ) -> Option<ID2D1LinearGradientBrush> {
        let mut g = self.grads.borrow_mut();
        let cell = &mut g[slot as usize];
        if let Some((k, b)) = cell.as_ref() {
            if *k == key {
                return Some(b.clone());
            }
        }
        let stops: Vec<_> = stops
            .iter()
            .map(|&(position, c, a)| D2D1_GRADIENT_STOP {
                position,
                color: color(c, a),
            })
            .collect();
        let b = self.linear_brush(&stops)?;
        *cell = Some((key, b.clone()));
        Some(b)
    }

    /// Pill body gradient.
    pub(super) fn body_brush(&self) -> Option<ID2D1LinearGradientBrush> {
        let (top, bottom) = self.body_colors();
        let key = [
            self.light.get() as u8 as f32,
            self.skin.get() as u8 as f32,
            self.skin.get().cache_key(),
            0.0,
        ];
        self.grad(Grad::Body, key, &[(0.0, top, 1.0), (1.0, bottom, 1.0)])
    }

    /// Text and line colour: white on the dark pill, near-black on the light one.
    pub(super) fn fg(&self) -> [f32; 3] {
        if self.light.get() {
            [0.07, 0.07, 0.09]
        } else {
            WHITE
        }
    }

    /// The opposite of `fg`: ink for things drawn on top of an `fg`-coloured shape.
    pub(super) fn ink(&self) -> [f32; 3] {
        if self.light.get() {
            [0.97, 0.97, 0.98]
        } else {
            [0.04, 0.04, 0.05]
        }
    }

    /// Pill body gradient (top, bottom).
    pub(super) fn body_colors(&self) -> ([f32; 3], [f32; 3]) {
        self.skin.get().body(self.light.get())
    }

    /// Shimmer for indeterminate progress; the content fade is applied through the brush
    /// opacity and the position through its end points.
    pub(super) fn shimmer_brush(&self, col: [f32; 3]) -> Option<ID2D1LinearGradientBrush> {
        let key = [col[0], col[1], col[2], 0.0];
        self.grad(
            Grad::Shimmer,
            key,
            &[(0.0, col, 0.0), (0.5, col, 1.0), (1.0, col, 0.0)],
        )
    }

    pub(super) fn linear_brush(
        &self,
        stops: &[D2D1_GRADIENT_STOP],
    ) -> Option<ID2D1LinearGradientBrush> {
        unsafe {
            let c = self
                .rt
                .CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .ok()?;
            self.rt
                .CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: v(0.0, 0.0),
                        endPoint: v(0.0, 1.0),
                    },
                    None,
                    &c,
                )
                .ok()
        }
    }

    pub(super) fn solid(&self, c: D2D1_COLOR_F) -> &ID2D1SolidColorBrush {
        unsafe { self.br.SetColor(&c) };
        &self.br
    }

    /// Colour with the content fade applied.
    /// On the light pill, saturated accents are drawn darker so their text stays readable;
    /// greys and the fg / ink colours are left alone.
    pub(super) fn cc(&self, c: [f32; 3], a: f32) -> D2D1_COLOR_F {
        let hi = c.iter().fold(0.0f32, |m, &x| m.max(x));
        let lo = c.iter().fold(1.0f32, |m, &x| m.min(x));
        let c = if self.light.get() && hi - lo > 0.25 {
            c.map(|x| x * 0.78)
        } else {
            c
        };
        color(c, a * self.ca.get())
    }

    pub(super) fn fill_rr(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: D2D1_COLOR_F) {
        if let Some(g) = self.smooth_rr(x, y, w, h, r) {
            unsafe { self.rt.FillGeometry(&g, self.solid(c), None::<&ID2D1Brush>) };
            return;
        }
        let rr = D2D1_ROUNDED_RECT {
            rect: rect(x, y, w, h),
            radiusX: r,
            radiusY: r,
        };
        unsafe { self.rt.FillRoundedRectangle(&rr, self.solid(c)) };
    }

    pub(super) fn stroke_rr(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        c: D2D1_COLOR_F,
        width: f32,
        dashed: bool,
    ) {
        if !dashed {
            if let Some(g) = self.smooth_rr(x, y, w, h, r) {
                unsafe { self.rt.DrawGeometry(&g, self.solid(c), width, &self.round) };
                return;
            }
        }
        let rr = D2D1_ROUNDED_RECT {
            rect: rect(x, y, w, h),
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.rt.DrawRoundedRectangle(
                &rr,
                self.solid(c),
                width,
                if dashed { &self.dashed } else { &self.round },
            )
        };
    }

    /// A large rounded rectangle with continuous-curvature corners, from a small cache (it is
    /// rebuilt when its box changes). None for small radii and for full pills and circles, which
    /// stay native rounded rectangles: at those sizes the difference can't be seen.
    pub(super) fn smooth_rr(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
    ) -> Option<ID2D1PathGeometry> {
        if r < 12.0 || r >= w.min(h) / 2.0 - 0.5 {
            return None;
        }
        let key = [x, y, w, h, r].map(f32::to_bits);
        let mut cache = self.smooth.borrow_mut();
        if let Some(g) = cache.get(&key) {
            return Some(g.clone());
        }
        let g = unsafe {
            let g = self.factory.CreatePathGeometry().ok()?;
            let s = g.Open().ok()?;
            let lim = w.min(h) / 2.0;
            s.BeginFigure(v(x + w / 2.0, y), D2D1_FIGURE_BEGIN_FILLED);
            smooth_corner(&s, x + w, y, 0, r, lim);
            smooth_corner(&s, x + w, y + h, 1, r, lim);
            smooth_corner(&s, x, y + h, 2, r, lim);
            smooth_corner(&s, x, y, 3, r, lim);
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close().ok()?;
            g
        };
        // ponytail: whole-cache reset when full; boxes in a steady pane repeat, so it refills
        // with what is on screen.
        if cache.len() >= 96 {
            cache.clear();
        }
        cache.insert(key, g.clone());
        Some(g)
    }

    /// The one thin slider: a track centred on `cy`, filled to `frac` in `fill`, with a thumb at
    /// the fill's end. Under the pointer (`hv` 0..1) the track thickens and the thumb grows;
    /// `knob` (0..1) shows the thumb.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn track(
        &self,
        x: f32,
        cy: f32,
        w: f32,
        frac: f32,
        fill: [f32; 3],
        hv: f32,
        knob: f32,
    ) {
        let bh = 5.0 + 2.0 * hv;
        let by = cy - bh / 2.0;
        self.fill_rr(x, by, w, bh, bh / 2.0, self.cc(self.fg(), 0.10 + 0.04 * hv));
        let fw = (w * frac.clamp(0.0, 1.0)).max(bh);
        self.fill_rr(x, by, fw, bh, bh / 2.0, self.cc(fill, 0.92));
        if knob > 0.01 {
            self.circle(
                x + fw - bh / 2.0,
                cy,
                (5.5 + 1.5 * hv) * knob,
                self.cc(self.fg(), 1.0),
            );
        }
    }

    pub(super) fn circle(&self, cx: f32, cy: f32, r: f32, c: D2D1_COLOR_F) {
        let e = D2D1_ELLIPSE {
            point: v(cx, cy),
            radiusX: r,
            radiusY: r,
        };
        unsafe { self.rt.FillEllipse(&e, self.solid(c)) };
    }

    /// Keep the 16 DIP icon and its antialiased edges inside the text clip,
    /// even when the caller supplies a smaller nominal box.
    pub(super) fn glyph(&self, cp: char, cx: f32, cy: f32, s: f32, c: D2D1_COLOR_F) {
        let s = s.max(20.0);
        let mut b = [0u8; 4];
        self.text(
            cp.encode_utf8(&mut b),
            &self.f.icon,
            cx - s / 2.0,
            cy - s / 2.0,
            s,
            s,
            c,
        );
    }

    pub(super) fn ring(&self, cx: f32, cy: f32, r: f32, c: D2D1_COLOR_F, width: f32) {
        let e = D2D1_ELLIPSE {
            point: v(cx, cy),
            radiusX: r,
            radiusY: r,
        };
        unsafe { self.rt.DrawEllipse(&e, self.solid(c), width, &self.round) };
    }

    pub(super) fn line(&self, a: (f32, f32), b: (f32, f32), c: D2D1_COLOR_F, width: f32) {
        unsafe {
            self.rt
                .DrawLine(v(a.0, a.1), v(b.0, b.1), self.solid(c), width, &self.round)
        };
    }

    pub(super) fn poly(&self, pts: &[(f32, f32)], c: D2D1_COLOR_F) {
        unsafe {
            let Ok(g) = self.factory.CreatePathGeometry() else {
                return;
            };
            let Ok(s) = g.Open() else { return };
            s.BeginFigure(v(pts[0].0, pts[0].1), D2D1_FIGURE_BEGIN_FILLED);
            for p in &pts[1..] {
                s.AddLine(v(p.0, p.1));
            }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = s.Close();
            self.rt.FillGeometry(&g, self.solid(c), None::<&ID2D1Brush>);
        }
    }

    pub(super) fn text(
        &self,
        s: &str,
        f: &IDWriteTextFormat,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        c: D2D1_COLOR_F,
    ) {
        if w <= 1.0 {
            return;
        }
        let mut wide = self.wide.borrow_mut();
        wide.clear();
        wide.extend(s.encode_utf16());
        unsafe {
            self.rt.DrawText(
                &wide,
                f,
                &rect(x, y, w, h),
                self.solid(c),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        };
    }

    /// How wide `ch` is in format `f` (measured once per format).
    fn char_w(&self, f: &IDWriteTextFormat, ch: char) -> f32 {
        let k = (f.as_raw() as usize, ch);
        if let Some(w) = self.char_ws.borrow().get(&k) {
            return *w;
        }
        let mut b = [0u16; 2];
        let wide = ch.encode_utf16(&mut b);
        let w = unsafe {
            self.dw
                .CreateTextLayout(wide, f, 4096.0, 100.0)
                .ok()
                .and_then(|l| {
                    let mut m = DWRITE_TEXT_METRICS::default();
                    l.GetMetrics(&mut m)
                        .ok()
                        .map(|_| m.widthIncludingTrailingWhitespace)
                })
                .unwrap_or(0.0)
        };
        self.char_ws.borrow_mut().insert(k, w);
        w
    }

    /// A number (a clock, a percentage, a temperature) with every digit in a cell as wide as
    /// a "0", so it doesn't shift sideways as it counts. Laid out in the box as `f` aligns text.
    /// With `roll`, a digit that changes rolls: the old one slides out and the new one in (up
    /// when it grows, down when it shrinks). Only for open panes: a roll asks for frames at the
    /// refresh rate for its quarter second.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn digits(
        &self,
        s: &str,
        f: &IDWriteTextFormat,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        c: D2D1_COLOR_F,
        roll: Option<u64>,
    ) {
        let cell = self.char_w(f, '0');
        let width = |ch: char| {
            if ch.is_ascii_digit() {
                cell
            } else {
                self.char_w(f, ch)
            }
        };
        let total: f32 = s.chars().map(width).sum();
        if total > w + 0.5 {
            // Too long for its box: plain text, which trims with an ellipsis.
            return self.text(s, f, x, y, w, h, c);
        }
        let x0 = match unsafe { f.GetTextAlignment() } {
            DWRITE_TEXT_ALIGNMENT_TRAILING => x + w - total,
            DWRITE_TEXT_ALIGNMENT_CENTER => x + (w - total) / 2.0,
            _ => x,
        };
        // What it rolls from, and how far along.
        let (prev, p) = match roll {
            Some(key) => {
                let mut rolls = self.rolls.borrow_mut();
                let e = rolls
                    .entry(key)
                    .or_insert_with(|| (s.to_string(), s.to_string()));
                if e.0 != s {
                    e.1 = std::mem::replace(&mut e.0, s.to_string());
                    self.tweens.borrow_mut().set(key, 0.0, motion::QUICK, 0.002);
                }
                let prev = e.1.clone();
                drop(rolls);
                (prev, self.tw(key, 1.0, motion::QUICK))
            }
            None => (String::new(), 1.0),
        };
        let rolling = p < 0.999;
        let n = s.chars().count();
        let old: Vec<char> = prev.chars().collect();
        unsafe {
            self.rt.PushAxisAlignedClip(
                &rect(x0 - 2.0, y, total + 4.0, h),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            )
        };
        let mut cx = x0;
        for (i, ch) in s.chars().enumerate() {
            let cw = width(ch);
            // The character it replaces, counting from the right (numbers grow on the left).
            let from = (n - i <= old.len()).then(|| old[old.len() - (n - i)]);
            match from.filter(|o| rolling && *o != ch) {
                Some(o) => {
                    let dir = if ch < o { -1.0 } else { 1.0 };
                    let d = h * 0.55;
                    let mut oc = c;
                    oc.a *= 1.0 - p;
                    self.glyph_in(o, f, cx, y - dir * d * p, cw, h, oc);
                    let mut nc = c;
                    nc.a *= p;
                    self.glyph_in(ch, f, cx, y + dir * d * (1.0 - p), cw, h, nc);
                }
                None => self.glyph_in(ch, f, cx, y, cw, h, c),
            }
            cx += cw;
        }
        unsafe { self.rt.PopAxisAlignedClip() };
    }

    /// One character centred in a box, in format `f`.
    #[allow(clippy::too_many_arguments)]
    fn glyph_in(
        &self,
        ch: char,
        f: &IDWriteTextFormat,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        c: D2D1_COLOR_F,
    ) {
        let mut b = [0u16; 2];
        let wide = ch.encode_utf16(&mut b);
        unsafe {
            if let Ok(l) = self.dw.CreateTextLayout(wide, f, w + 8.0, h) {
                let _ = l.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                self.rt.DrawTextLayout(
                    v(x - 4.0, y),
                    &l,
                    self.solid(c),
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
        }
    }

    /// Text that doesn't fit fades out at the end; while `hov`, it instead scrolls to show
    /// the rest: a pause, a glide to the end, a pause, then back to the start.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn label(
        &self,
        s: &str,
        f: &IDWriteTextFormat,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        c: D2D1_COLOR_F,
        hov: bool,
    ) {
        let layout = (|| {
            let wide: Vec<u16> = s.encode_utf16().collect();
            let l = unsafe { self.dw.CreateTextLayout(&wide, f, 4096.0, h).ok()? };
            let mut m = DWRITE_TEXT_METRICS::default();
            unsafe { l.GetMetrics(&mut m).ok()? };
            (m.widthIncludingTrailingWhitespace > w)
                .then_some((l, m.widthIncludingTrailingWhitespace))
        })();
        let Some((l, tw)) = layout else {
            return self.text(s, f, x, y, w, h, c);
        };
        if !hov {
            // Too long and not hovered: it fades out at the end rather than being cut.
            const SLICES: usize = 14;
            let fw = (w * 0.4).min(26.0);
            let sw = fw / SLICES as f32;
            unsafe {
                let _ = l.SetMaxWidth(tw + 1.0);
                let _ = l.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                self.rt
                    .PushAxisAlignedClip(&rect(x, y, w - fw, h), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                self.rt
                    .DrawTextLayout(v(x, y), &l, self.solid(c), D2D1_DRAW_TEXT_OPTIONS_NONE);
                self.rt.PopAxisAlignedClip();
                for i in 0..SLICES {
                    let k = 1.0 - (i as f32 + 0.5) / SLICES as f32;
                    let sx = x + w - fw + i as f32 * sw;
                    self.rt.PushAxisAlignedClip(
                        &rect(sx, y, sw + 0.3, h),
                        D2D1_ANTIALIAS_MODE_ALIASED,
                    );
                    let mut cc = c;
                    cc.a *= k * k;
                    self.rt.DrawTextLayout(
                        v(x, y),
                        &l,
                        self.solid(cc),
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                    self.rt.PopAxisAlignedClip();
                }
            }
            return;
        }
        // Restart from the beginning whenever a different label is hovered.
        let key = {
            use std::hash::{Hash, Hasher};
            let mut hs = std::collections::hash_map::DefaultHasher::new();
            s.hash(&mut hs);
            hs.finish()
        };
        let t = self.t.get();
        let t0 = match self.marquee.get() {
            Some((k, t0)) if k == key => t0,
            _ => {
                self.marquee.set(Some((key, t)));
                t
            }
        };
        let travel = tw - w + 8.0;
        let glide = travel / 38.0;
        let (rest, cycle) = (1.1, 2.2 + glide);
        let ph = (t - t0) % (cycle + 0.9);
        let k = ((ph - rest) / glide).clamp(0.0, 1.0);
        let ease = k * k * (3.0 - 2.0 * k);
        self.scrolling.set(true);
        unsafe {
            let _ = l.SetMaxWidth(tw + 1.0);
            let _ = l.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            self.rt
                .PushAxisAlignedClip(&rect(x, y, w, h), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.rt.DrawTextLayout(
                v(x - travel * ease, y),
                &l,
                self.solid(c),
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            self.rt.PopAxisAlignedClip();
        }
    }

    /// Register a clickable region (pill-relative); true when hovered.
    pub(super) fn hit(&self, x: f32, y: f32, w: f32, h: f32, action: Action) -> bool {
        let (ox, oy) = (self.ox.get(), self.oy.get());
        let index = self.hits.borrow().len();
        self.hits.borrow_mut().push(Hit {
            rect: (x + ox, y + oy, x + ox + w, y + oy + h),
            action,
            crop_image: None,
        });
        if self.focus_live.get() && self.focus.get() == Some(index) {
            self.stroke_rr(
                x - 2.0,
                y - 2.0,
                w + 4.0,
                h + 4.0,
                (h / 2.0).min(10.0) + 2.0,
                color(self.accent.get(), 0.95),
                1.6,
                false,
            );
        }
        self.over(x, y, w, h)
    }

    /// The pointer is over this pill-relative box (nothing is registered).
    pub(super) fn over(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let (ox, oy) = (self.ox.get(), self.oy.get());
        self.mouse.get().is_some_and(|(mx, my)| {
            mx >= x + ox && mx <= x + ox + w && my >= y + oy && my <= y + oy + h
        })
    }

    /// Register a pressable region and ease its hover and press (0..1 each). What is drawn
    /// until `unpress` is scaled about the box's centre: in by 3.5 % while it is held, and back
    /// with a touch of spring when it is let go. Returns (hovered, hover, press, what `unpress`
    /// restores).
    pub(super) fn press(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        action: Action,
    ) -> (bool, f32, f32, Matrix3x2) {
        let hov = self.hit(x, y, w, h, action);
        let down = hov && self.pressed.get();
        let id = (x.to_bits(), y.to_bits(), w.to_bits());
        let hv = self.tw(tween::key("hover", id), hov as u8 as f32, motion::QUICK);
        let feel = if down { motion::QUICK } else { motion::POP };
        let p = self.tw(tween::key("press", id), down as u8 as f32, feel);
        let saved = self.scale_about(x + w / 2.0, y + h / 2.0, 1.0 - 0.035 * p);
        (hov, hv, p, saved)
    }

    /// End what `press` started.
    pub(super) fn unpress(&self, saved: Matrix3x2) {
        unsafe { self.rt.SetTransform(&saved) };
    }

    /// Move what is drawn next `dx` px sideways; returns the transform to restore.
    pub(super) fn shift_x(&self, dx: f32) -> Matrix3x2 {
        let mut cur = Matrix3x2::default();
        unsafe { self.rt.GetTransform(&mut cur) };
        let m = Matrix3x2 {
            M31: cur.M31 + dx * cur.M11,
            M32: cur.M32 + dx * cur.M12,
            ..cur
        };
        unsafe { self.rt.SetTransform(&m) };
        cur
    }

    /// Scale what is drawn next by `k` about (cx, cy); returns the transform to restore.
    pub(super) fn scale_about(&self, cx: f32, cy: f32, k: f32) -> Matrix3x2 {
        let mut cur = Matrix3x2::default();
        unsafe { self.rt.GetTransform(&mut cur) };
        if (k - 1.0).abs() > 0.0005 {
            let (tx, ty) = (cx - k * cx, cy - k * cy);
            let m = Matrix3x2 {
                M11: k * cur.M11,
                M12: k * cur.M12,
                M21: k * cur.M21,
                M22: k * cur.M22,
                M31: tx * cur.M11 + ty * cur.M21 + cur.M31,
                M32: tx * cur.M12 + ty * cur.M22 + cur.M32,
            };
            unsafe { self.rt.SetTransform(&m) };
        }
        cur
    }

    pub(super) fn button(
        &self,
        label: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        accent: [f32; 3],
        action: Action,
    ) {
        // Pressed in: a touch smaller and brighter while the button is held.
        let (_, hv, p, saved) = self.press(x, y, w, h, action);
        let a = 0.11 + 0.13 * hv + 0.08 * p;
        let radius = (h * 0.34).min(10.0);
        self.fill_rr(x, y, w, h, radius, self.cc(accent, a));
        self.stroke_rr(
            x + 0.5,
            y + 0.5,
            w - 1.0,
            h - 1.0,
            radius - 0.5,
            self.cc(accent, 0.10 + 0.16 * hv),
            1.0,
            false,
        );
        self.text(
            label,
            &self.f.btn,
            x,
            y,
            w,
            h,
            self.cc(self.fg(), 0.86 + 0.14 * hv),
        );
        self.unpress(saved);
    }

    /// A filled call-to-action: the accent itself with dark ink on it.
    pub(super) fn primary(
        &self,
        label: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        accent: [f32; 3],
        action: Action,
    ) {
        let (_, hv, _, saved) = self.press(x, y, w, h, action);
        self.fill_rr(
            x,
            y,
            w,
            h,
            (h * 0.34).min(10.0),
            self.cc(accent, 0.92 + 0.08 * hv),
        );
        self.text(
            label,
            &self.f.btn,
            x,
            y,
            w,
            h,
            self.cc([0.03, 0.03, 0.05], 0.92),
        );
        self.unpress(saved);
    }

    /// A round icon button; `draw` paints the icon centred on (cx, cy) in the given colour.
    pub(super) fn round_btn(
        &self,
        cx: f32,
        cy: f32,
        r: f32,
        accent: [f32; 3],
        action: Action,
        draw: impl Fn(f32, f32, D2D1_COLOR_F),
    ) {
        let (_, hv, p, saved) = self.press(cx - r, cy - r, r * 2.0, r * 2.0, action);
        self.circle(cx, cy, r, self.cc(accent, 0.12 + 0.12 * hv + 0.10 * p));
        draw(cx, cy, self.cc(self.fg(), 0.88 + 0.12 * hv));
        self.unpress(saved);
    }

    /// A small Segoe Fluent Icons glyph (tab strip) centred on (cx, cy).
    pub(super) fn glyph_s(&self, cp: char, cx: f32, cy: f32, c: D2D1_COLOR_F) {
        let mut b = [0u8; 4];
        let f = &self.f.icon_s;
        self.text(cp.encode_utf8(&mut b), f, cx - 9.0, cy - 9.0, 18.0, 18.0, c);
    }

    /// A larger Segoe Fluent Icons glyph centred on (cx, cy).
    pub(super) fn glyph_l(&self, cp: char, cx: f32, cy: f32, c: D2D1_COLOR_F) {
        let mut b = [0u8; 4];
        self.text(
            cp.encode_utf8(&mut b),
            &self.f.icon_l,
            cx - 16.0,
            cy - 16.0,
            32.0,
            32.0,
            c,
        );
    }

    /// Clockwise arc from 12 o'clock covering `frac` of the circle.
    pub(super) fn arc(&self, cx: f32, cy: f32, r: f32, frac: f32, c: D2D1_COLOR_F, width: f32) {
        if frac <= 0.002 {
            return;
        }
        if frac >= 0.998 {
            self.ring(cx, cy, r, c, width);
            return;
        }
        let a = frac * std::f32::consts::TAU;
        unsafe {
            let Ok(g) = self.factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sk) = g.Open() else { return };
            sk.BeginFigure(v(cx, cy - r), D2D1_FIGURE_BEGIN_HOLLOW);
            sk.AddArc(&D2D1_ARC_SEGMENT {
                point: v(cx + r * a.sin(), cy - r * a.cos()),
                size: D2D_SIZE_F {
                    width: r,
                    height: r,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if frac > 0.5 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sk.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sk.Close();
            self.rt.DrawGeometry(&g, self.solid(c), width, &self.round);
        }
    }

    /// Two rounded bars.
    pub(super) fn pause_icon(&self, cx: f32, cy: f32, s: f32, c: D2D1_COLOR_F) {
        let bw = s * 0.3;
        self.fill_rr(cx - s * 0.38, cy - s / 2.0, bw, s, bw / 2.5, c);
        self.fill_rr(cx + s * 0.08, cy - s / 2.0, bw, s, bw / 2.5, c);
    }

    /// A play triangle, nudged right so it looks centred.
    pub(super) fn play_icon(&self, cx: f32, cy: f32, s: f32, c: D2D1_COLOR_F) {
        let h = s / 2.0;
        self.poly(
            &[(cx - h * 0.7, cy - h), (cx - h * 0.7, cy + h), (cx + h, cy)],
            c,
        );
    }

    /// Play (`p` = 0) turning into pause (`p` = 1): each half of the triangle becomes a bar.
    /// `k` scales it, as for the transport row.
    pub(super) fn play_pause(&self, cx: f32, cy: f32, k: f32, p: f32, c: D2D1_COLOR_F) {
        if p <= 0.001 {
            return self.play_icon(cx + k, cy, 14.0 * k, c);
        }
        if p >= 0.999 {
            return self.pause_icon(cx, cy, 13.0 * k, c);
        }
        // The play triangle (as `play_icon` draws it) cut down the middle into two quads.
        let h = 14.0 * k / 2.0;
        let (ax, bx) = (cx + k - h * 0.7, cx + k + h);
        let mx = (ax + bx) / 2.0;
        let play = [
            [
                (ax, cy - h),
                (mx, cy - h / 2.0),
                (mx, cy + h / 2.0),
                (ax, cy + h),
            ],
            [(mx, cy - h / 2.0), (bx, cy), (bx, cy), (mx, cy + h / 2.0)],
        ];
        // The pause bars (as `pause_icon` draws them).
        let s = 13.0 * k;
        let bw = s * 0.3;
        let bar = |x0: f32| {
            [
                (x0, cy - s / 2.0),
                (x0 + bw, cy - s / 2.0),
                (x0 + bw, cy + s / 2.0),
                (x0, cy + s / 2.0),
            ]
        };
        let pause = [bar(cx - s * 0.38), bar(cx + s * 0.08)];
        for (a, b) in play.iter().zip(&pause) {
            let mut q = [(0.0, 0.0); 4];
            for i in 0..4 {
                q[i] = (
                    a[i].0 + (b[i].0 - a[i].0) * p,
                    a[i].1 + (b[i].1 - a[i].1) * p,
                );
            }
            self.poly(&q, c);
        }
    }

    /// Previous (dir -1) or next (dir +1) track: a triangle against a bar.
    pub(super) fn skip_icon(&self, cx: f32, cy: f32, dir: f32, c: D2D1_COLOR_F) {
        let h = 6.5;
        self.poly(
            &[
                (cx - 5.0 * dir, cy - h),
                (cx - 5.0 * dir, cy + h),
                (cx + 4.0 * dir, cy),
            ],
            c,
        );
        let bx = if dir > 0.0 { cx + 4.5 } else { cx - 7.0 };
        self.fill_rr(bx, cy - h, 2.5, h * 2.0, 1.2, c);
    }

    /// A lightning bolt, 16 px tall at `k` = 1.
    pub(super) fn bolt(&self, cx: f32, cy: f32, k: f32, c: D2D1_COLOR_F) {
        let pts = [
            (1.5, -8.0),
            (-4.5, 1.0),
            (-0.5, 1.0),
            (-1.5, 8.0),
            (4.5, -1.0),
            (0.5, -1.0),
        ]
        .map(|(x, y)| (cx + x * k, cy + y * k));
        self.poly(&pts, c);
    }

    /// An x of half-size `d` centred on (cx, cy).
    pub(super) fn cross(&self, cx: f32, cy: f32, d: f32, c: D2D1_COLOR_F, width: f32) {
        self.line((cx - d, cy - d), (cx + d, cy + d), c, width);
        self.line((cx - d, cy + d), (cx + d, cy - d), c, width);
    }

    /// Rotate what is drawn next by `deg` around (cx, cy); returns the transform to restore.
    pub(super) fn rotate(&self, deg: f32, cx: f32, cy: f32) -> Matrix3x2 {
        let mut cur = Matrix3x2::default();
        unsafe { self.rt.GetTransform(&mut cur) };
        let (s, c) = deg.to_radians().sin_cos();
        let r = Matrix3x2 {
            M11: c,
            M12: s,
            M21: -s,
            M22: c,
            M31: cx - c * cx + s * cy,
            M32: cy - s * cx - c * cy,
        };
        let m = Matrix3x2 {
            M11: r.M11 * cur.M11 + r.M12 * cur.M21,
            M12: r.M11 * cur.M12 + r.M12 * cur.M22,
            M21: r.M21 * cur.M11 + r.M22 * cur.M21,
            M22: r.M21 * cur.M12 + r.M22 * cur.M22,
            M31: r.M31 * cur.M11 + r.M32 * cur.M21 + cur.M31,
            M32: r.M31 * cur.M12 + r.M32 * cur.M22 + cur.M32,
        };
        unsafe { self.rt.SetTransform(&m) };
        cur
    }

    /// A quick-control tile: icon, name and state. `on` tints it with that accent.
    pub(super) fn tile(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        icon: char,
        label: &str,
        sub: &str,
        on: Option<[f32; 3]>,
        action: Action,
    ) {
        let id = tween::key("tile", (x.to_bits(), y.to_bits()));
        let (_, hv, _, saved) = self.press(x, y, w, h, action);
        // Switching on tints the tile in its colour; switching off fades the tint out.
        let k = self.tw(id, on.is_some() as u8 as f32, motion::QUICK);
        let c = self.tw_rgb("tile-rgb", id, on, self.fg());
        self.fill_rr(
            x,
            y,
            w,
            h,
            R_CARD,
            self.cc(mix3(self.fg(), BLUE, 0.28), (0.085 + 0.07 * hv) * (1.0 - k)),
        );
        if k > 0.004 {
            self.fill_rr(x, y, w, h, R_CARD, self.cc(c, (0.22 + 0.08 * hv) * k));
            self.stroke_rr(
                x + 0.5,
                y + 0.5,
                w - 1.0,
                h - 1.0,
                R_CARD - 0.5,
                self.cc(c, 0.35 * k),
                1.0,
                false,
            );
        }
        let tint = mix3(self.accent.get(), c, k);
        let cx = x + 26.0;
        let cy = y + 25.0;
        self.circle(cx, cy, 15.0 + hv, self.cc(tint, 0.18 + 0.09 * hv));
        self.glyph(icon, cx, cy, 16.0, self.cc(tint, 1.0));
        self.text(
            label,
            &self.f.title,
            x + 12.0,
            y + h - 29.0,
            w - 24.0,
            20.0,
            self.cc(self.fg(), 0.98),
        );
        if sub.is_empty() {
            self.glyph_s(
                '\u{E76C}',
                x + w - 18.0,
                cy,
                self.cc(self.fg(), 0.46 + hv * 0.4),
            );
        } else {
            self.text(
                sub,
                &self.f.small_r,
                x + 44.0,
                cy - 10.0,
                w - 55.0,
                20.0,
                self.cc(mix3(self.fg(), c, k), 0.72 + k * 0.28),
            );
        }
        self.unpress(saved);
    }
}
