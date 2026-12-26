//! The panel tab strip and the Shelf pane.

use super::*;

fn screenshot_expiry_text(deadline: Instant, now: Instant) -> String {
    let left = deadline.saturating_duration_since(now);
    let secs = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    match secs {
        0 => "Expiring now".into(),
        1..=59 => format!("Expires in {secs}s"),
        _ => format!("Expires in {}m {:02}s", secs / 60, secs % 60),
    }
}

impl Renderer {
    // ------------------------------------------------------- tabs / ports / shelf

    /// Show available panes, collapsing inactive labels when space is tight.
    pub(super) fn tab_strip(&self, fr: &Frame, w: f32, h: f32, fit: f32) {
        let (m, an) = (fr.model, fr.anim);
        let live = Panel::of(an.scene).is_some();
        let gone = an.prev != an.scene && Panel::of(an.prev).is_some();
        if !live && !gone {
            return;
        }
        let ps = m.panels();
        if ps.len() < 2 {
            return;
        }
        let (c, o) = (an.content(), an.out());
        let a = match (live, gone) {
            (true, true) => 1.0,
            (true, false) => c,
            (false, true) => o,
            (false, false) => return,
        };
        let (mouse, n) = (self.mouse.get(), self.hits.borrow().len());
        if !live {
            self.mouse.set(None);
        }
        unsafe { self.rt.SetTransform(&mat(self.scale, self.ox.get(), 0.0)) };
        self.ca.set(a * fit);
        // The 24 DIP strip leaves six DIPs of breathing room below it.
        let (cy, th) = (h - TAB_H + 12.0, 20.0);
        let fg = self.fg();
        // The scene on screen, not the selection: the timer setup card is no pane at all.
        let current = |scene: Scene| Panel::of(scene).filter(|p| ps.contains(p));
        let cur = current(an.scene);
        let weight = |p: Panel| {
            let i = ps.iter().position(|&q| q == p).unwrap_or(0);
            self.tw(
                tween::key("tab", i),
                (Some(p) == cur) as u8 as f32,
                motion::ENTER,
            )
        };
        let label = |p: Panel| text_w(m.panel_label(p)) + 10.0;
        // Keep tab targets stable when all available panes fit with labels.
        let room = w - if m.pin_button { 92.0 } else { 64.0 };
        let full: f32 = ps.iter().map(|&p| 26.0 + label(p)).sum();
        let show_all = full <= room;
        let reveal = |p| if show_all { 1.0 } else { weight(p) };
        let names: f32 = ps.iter().map(|&p| label(p) * reveal(p)).sum();
        let icon = ((room - names) / ps.len() as f32).clamp(15.0, 26.0);
        let pad = if show_all {
            ((room - full) / ps.len() as f32).min(24.0)
        } else {
            0.0
        };
        let total = names + (icon + pad) * ps.len() as f32;
        let mut x = (w - total) / 2.0;
        let mut tip = None;
        self.fill_rr(
            x - 3.0,
            cy - 12.0,
            total + 6.0,
            24.0,
            12.0,
            self.cc(fg, 0.055),
        );
        for &p in &ps {
            let k = weight(p);
            let visible = reveal(p);
            let tab_w = icon + pad + label(p) * visible;
            let hov = self.hit(x, cy - th / 2.0, tab_w, th, Action::SelectPanel(p));
            if k > 0.01 {
                self.fill_rr(
                    x,
                    cy - th / 2.0,
                    tab_w,
                    th,
                    th / 2.0,
                    self.cc(self.accent.get(), 0.24 * k),
                );
            } else if hov {
                self.fill_rr(x, cy - th / 2.0, tab_w, th, th / 2.0, self.cc(fg, 0.06));
                if !show_all {
                    tip = Some((p, x + tab_w / 2.0));
                }
            }
            let ia = 0.42 + 0.53 * k.max(hov as u8 as f32 * 0.6);
            self.glyph_s(
                panel_glyph(p),
                x + (icon + pad) / 2.0,
                cy,
                self.cc(mix3(fg, self.accent.get(), k), ia),
            );
            if visible > 0.01 {
                unsafe {
                    self.rt.PushAxisAlignedClip(
                        &rect(x, cy - th / 2.0, tab_w - 6.0, th),
                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                }
                self.text(
                    m.panel_label(p),
                    &self.f.small_l,
                    x + pad / 2.0 + icon - 3.0,
                    cy - 8.0,
                    label(p) + 4.0,
                    16.0,
                    self.cc(fg, visible * (0.65 + 0.3 * k)),
                );
                unsafe { self.rt.PopAxisAlignedClip() };
            }
            x += tab_w;
        }
        if m.pin_button {
            let (px, on) = (w - 26.0, m.pinned);
            let hov = self.hit(px - 12.0, cy - 12.0, 24.0, 24.0, Action::Pin);
            if on {
                self.fill_rr(
                    px - 11.0,
                    cy - 11.0,
                    22.0,
                    22.0,
                    11.0,
                    self.cc(self.accent.get(), 0.24),
                );
            } else if hov {
                self.fill_rr(px - 11.0, cy - 11.0, 22.0, 22.0, 11.0, self.cc(fg, 0.06));
            }
            let (glyph, a) = if on {
                ('\u{E840}', 0.95)
            } else {
                ('\u{E718}', if hov { 0.8 } else { 0.42 })
            };
            self.glyph_s(glyph, px, cy, self.cc(fg, a));
        }
        // Hovering an icon reveals its name just above the strip.
        if let Some((p, tx)) = tip {
            let lw = text_w(m.panel_label(p)) + 16.0;
            let (lx, ly) = (
                (tx - lw / 2.0).clamp(6.0, w - lw - 6.0),
                cy - th / 2.0 - 24.0,
            );
            let (_, bottom) = self.body_colors();
            self.fill_rr(lx, ly, lw, 20.0, 10.0, self.cc(bottom, 0.96));
            self.stroke_rr(lx, ly, lw, 20.0, 10.0, self.cc(fg, 0.14), 1.0, false);
            self.text(
                m.panel_label(p),
                &self.f.btn,
                lx,
                ly,
                lw,
                20.0,
                self.cc(fg, 0.95),
            );
        }
        if !live {
            self.hits.borrow_mut().truncate(n);
            self.mouse.set(mouse);
        }
    }

    pub(super) fn exp_shelf(&self, fr: &Frame, w: f32, _h: f32) {
        let m = fr.model;
        if m.shelf_collection_id.is_some() {
            self.text(
                "Shelf collection",
                &self.f.title,
                16.0,
                12.0,
                w - 32.0,
                24.0,
                self.cc(self.fg(), 1.0),
            );
            self.text_field(
                fr,
                Field::ShelfCollection,
                (16.0, 42.0, w - 32.0, 34.0),
                "Collection name",
                0.0,
            );
            self.text(
                "Leave empty to remove the item from its collection.",
                &self.f.small_l,
                16.0,
                82.0,
                w - 32.0,
                18.0,
                self.cc(self.fg(), 0.72),
            );
            self.primary(
                "Save",
                16.0,
                108.0,
                92.0,
                28.0,
                self.accent.get(),
                Action::SaveShelfCollection,
            );
            self.button(
                "Cancel",
                116.0,
                108.0,
                74.0,
                28.0,
                self.fg(),
                Action::CancelShelfCollection,
            );
            return;
        }
        if let Some((preview, item)) = m.shelf_preview_item() {
            self.exp_shelf_preview(fr, w, preview, item);
            return;
        }
        let thumbs = self.thumbs.borrow();
        // The row of tiles is centred (70 px a tile, 60 of it the tile itself).
        let (off, page) = m.shelf_page();
        let item_count = m.shelf_items().count();
        let x0 = (w - (page.len() as f32 * 70.0 - 10.0)) / 2.0;
        // More than fit: chevrons in the margins scroll the row (so does the wheel).
        if item_count > page.len() {
            let more = [
                (off > 0, -1, '\u{E76B}', 2.0),
                (off + page.len() < item_count, 1, '\u{E76C}', w - 18.0),
            ];
            for (on, by, icon, x) in more {
                if on {
                    let hov = self.hit(x, 14.0, 16.0, 60.0, Action::ShelfScroll(by));
                    let a = if hov { 0.95 } else { 0.5 };
                    self.glyph_s(icon, x + 8.0, 44.0, self.cc(self.fg(), a));
                }
            }
        }
        for (i, it) in page.iter().enumerate() {
            self.group(i as u8);
            let (x, y, s) = (x0 + i as f32 * 70.0, 14.0, 60.0);
            let batch = m.shelf_batch.as_ref();
            let sel = batch.map_or(m.shelf_sel == Some(it.id), |ids| ids.contains(&it.id));
            let hov = self.hit(
                x,
                y,
                s,
                s,
                if batch.is_none() {
                    Action::ShelfTile(it.id)
                } else {
                    Action::BatchSelect(it.id)
                },
            );
            let hover = self
                .tw(
                    tween::key("shelf-tile-hover", it.id),
                    hov as u8 as f32,
                    motion::QUICK,
                )
                .clamp(0.0, 1.0);
            let selected = self
                .tw(
                    tween::key("shelf-tile-selected", it.id),
                    sel as u8 as f32,
                    motion::QUICK,
                )
                .clamp(0.0, 1.0);
            self.surface(x, y, s, s, PURPLE, selected.max(hover * 0.45));
            if selected > 0.0 {
                self.stroke_rr(
                    x + 0.5,
                    y + 0.5,
                    s - 1.0,
                    s - 1.0,
                    11.0,
                    self.cc(PURPLE, 0.8 * selected),
                    1.2,
                    false,
                );
            }
            if let Some(b) = thumbs.get(&it.id) {
                self.paint_bitmap(b, x + 6.0, y + 6.0, 48.0, 7.0);
            } else if it.is_dir {
                self.fill_rr(x + 14.0, y + 20.0, 32.0, 22.0, 4.0, self.cc(AMBER, 0.85));
                self.fill_rr(x + 14.0, y + 16.0, 14.0, 8.0, 3.0, self.cc(AMBER, 0.85));
            } else {
                self.fill_rr(
                    x + 18.0,
                    y + 12.0,
                    24.0,
                    32.0,
                    4.0,
                    self.cc(self.fg(), 0.82),
                );
                for k in 0..3 {
                    self.fill_rr(
                        x + 22.0,
                        y + 19.0 + k as f32 * 7.0,
                        16.0,
                        2.0,
                        1.0,
                        self.cc([0.2; 3], 0.8),
                    );
                }
            }
            self.label(
                &it.name,
                &self.f.small_c,
                x - 2.0,
                y + s + 3.0,
                s + 4.0,
                14.0,
                self.cc(self.fg(), 0.7 + 0.25 * selected.max(hover)),
                hov,
            );
            if m.temporary_screenshot(it.id).is_some() {
                let (cx, cy) = (x + 10.0, y + 9.0);
                let fg = self.fg();
                self.circle(cx, cy, 8.0, self.cc(self.body_colors().1, 1.0));
                self.ring(cx, cy, 4.5, self.cc(fg, 0.85), 1.0);
                self.line((cx, cy - 2.5), (cx, cy), self.cc(fg, 0.85), 1.0);
                self.line((cx, cy), (cx + 2.0, cy + 1.0), self.cc(fg, 0.85), 1.0);
            }
            if it.pinned {
                self.circle(x + 9.0, y + s - 9.0, 3.5, self.cc(self.accent.get(), 1.0));
            }
            if batch.is_none() && (hov || sel) && !it.owned {
                let h2 = self.hit(
                    x + s - 14.0,
                    y - 5.0,
                    18.0,
                    18.0,
                    Action::RemoveShelf(it.id),
                );
                self.circle(
                    x + s - 5.0,
                    y + 4.0,
                    7.5,
                    self.cc(self.body_colors().1, 1.0),
                );
                self.ring(x + s - 5.0, y + 4.0, 7.5, self.cc(self.fg(), 0.12), 1.0);
                let a = if h2 { 1.0 } else { 0.7 };
                self.cross(x + s - 5.0, y + 4.0, 3.0, self.cc(self.fg(), a), 1.4);
            }
        }
        if let Some(ids) = &m.shelf_batch {
            let count = m.shelf.iter().filter(|item| ids.contains(&item.id)).count();
            let has_images = m.shelf.iter().any(|item| {
                ids.contains(&item.id) && !item.is_dir && crate::convert::batch_image(&item.path)
            });
            let label = if m.shelf_batch_running {
                "Exporting…".into()
            } else {
                format!("{count} selected · drag together or export images")
            };
            self.text(
                &label,
                &self.f.small_l,
                16.0,
                91.0,
                w - 94.0,
                22.0,
                self.cc(self.fg(), 0.78),
            );
            self.button(
                "Done",
                w - 72.0,
                91.0,
                56.0,
                22.0,
                self.fg(),
                Action::ShelfBatch,
            );
            for (i, &(label, op)) in crate::convert::BATCH_BUTTONS.iter().enumerate() {
                let x = 16.0 + (i % 4) as f32 * 88.0;
                let y = 121.0 + (i / 4) as f32 * 32.0;
                let available = !m.shelf_batch_running
                    && if op == crate::convert::BatchOp::Zip {
                        count > 0
                    } else {
                        has_images
                    };
                if available {
                    self.button(label, x, y, 84.0, 24.0, self.fg(), Action::BatchRun(op));
                } else {
                    self.text(label, &self.f.btn, x, y, 84.0, 24.0, self.cc(GRAY, 0.65));
                }
            }
            let has_files = m
                .shelf
                .iter()
                .any(|item| ids.contains(&item.id) && !item.is_dir);
            if has_files && !m.shelf_batch_running {
                self.button(
                    "Copy files to folder",
                    16.0,
                    183.0,
                    146.0,
                    24.0,
                    self.fg(),
                    Action::BatchRun(crate::convert::BatchOp::CopyFiles),
                );
            }
        } else if let Some(it) = m
            .shelf_sel
            .and_then(|id| m.shelf.iter().find(|i| i.id == id))
        {
            let mut chips: Vec<_> = m
                .chips_of(&it.path)
                .into_iter()
                .map(|(label, op)| (label, Action::ShelfOp(it.id, op)))
                .collect();
            if Model::can_preview_shelf(it) {
                chips.insert(0, ("Preview", Action::ShelfPreview(it.id)));
            }
            if let Some(deadline) = m.temporary_screenshot(it.id) {
                let status = screenshot_expiry_text(deadline, fr.now);
                self.fill_rr(16.0, 94.0, w - 32.0, 30.0, 9.0, self.cc(self.fg(), 0.07));
                self.text(
                    &status,
                    &self.f.small_l,
                    26.0,
                    100.0,
                    w - 178.0,
                    18.0,
                    self.cc(self.fg(), 0.86),
                );
                self.button(
                    "Keep screenshot",
                    w - 140.0,
                    97.0,
                    120.0,
                    24.0,
                    self.accent.get(),
                    Action::KeepScreenshot(it.id),
                );
            }
            chips.extend([
                (
                    if it.pinned { "Unpin" } else { "Pin" },
                    Action::ShelfPin(it.id),
                ),
                ("Collection", Action::ShelfCollection(it.id)),
            ]);
            if !it.is_dir && !m.shelf_batch_running {
                chips.push((
                    "Copy to folder",
                    Action::BatchRun(crate::convert::BatchOp::CopyFiles),
                ));
            }
            chips.push((
                if it.owned {
                    "Delete shelf copy"
                } else {
                    "Remove link"
                },
                Action::RemoveShelf(it.id),
            ));
            let labels: Vec<&str> = chips.iter().map(|c| c.0).collect();
            // Chip width from the label length; each line centred, a new line when full.
            for (row, line) in crate::transforms::chip_lines(&labels, w - 8.0)
                .iter()
                .enumerate()
            {
                let used: f32 = line
                    .iter()
                    .map(|&i| crate::transforms::chip_width(labels[i]))
                    .sum::<f32>()
                    + 6.0 * (line.len() - 1) as f32;
                let mut x = (w - used) / 2.0;
                for &i in line {
                    let (label, op) = &chips[i];
                    let cw = crate::transforms::chip_width(label);
                    self.button(
                        label,
                        x,
                        99.0 + m.shelf_details_h() + row as f32 * 32.0,
                        cw,
                        24.0,
                        PURPLE,
                        op.clone(),
                    );
                    x += cw + 6.0;
                }
            }
        } else if item_count > 0 {
            self.button(
                "Select items",
                (w - 110.0) / 2.0,
                92.0,
                110.0,
                24.0,
                self.fg(),
                Action::ShelfBatch,
            );
        } else if !m.shelf.is_empty() {
            self.text(
                "No items in this view",
                &self.f.small_c,
                0.0,
                96.0,
                w,
                16.0,
                self.cc(GRAY, 0.7),
            );
        }
        let filters = m.shelf_filters();
        if filters.len() > 1 {
            let y = m.shelf_tiles_h() as f32 - 29.0;
            let index = filters
                .iter()
                .position(|filter| filter == &m.shelf_filter)
                .unwrap_or(0);
            let previous = (index + filters.len() - 1) % filters.len();
            let next = (index + 1) % filters.len();
            self.button(
                "Previous",
                16.0,
                y,
                74.0,
                22.0,
                self.fg(),
                Action::ShelfFilter(filters[previous].clone()),
            );
            self.label(
                m.shelf_filter.label(),
                &self.f.center,
                96.0,
                y,
                w - 192.0,
                22.0,
                self.cc(self.fg(), 0.87),
                false,
            );
            self.button(
                "Next",
                w - 90.0,
                y,
                74.0,
                22.0,
                self.fg(),
                Action::ShelfFilter(filters[next].clone()),
            );
        }
        if m.clips_shown() {
            self.clip_block(m, w);
        }
    }

    fn exp_shelf_preview(
        &self,
        fr: &Frame,
        w: f32,
        preview: &crate::ui_state::ShelfPreview,
        item: &crate::shelf::ShelfItem,
    ) {
        let fg = self.fg();
        let crop = preview.crop.as_ref();
        let saving = preview.exporting;
        let ready = preview.image.as_ref().is_some_and(|image| image.is_ok());
        if saving {
            self.text(
                "Back",
                &self.f.btn,
                16.0,
                13.0,
                54.0,
                26.0,
                self.cc(fg, 0.46),
            );
        } else {
            self.button("Back", 16.0, 13.0, 54.0, 26.0, fg, Action::ShelfPreviewBack);
        }
        if ready && preview.redacting {
            self.button(
                "Done",
                w - 78.0,
                13.0,
                62.0,
                26.0,
                fg,
                Action::ShelfRedactToggle,
            );
        } else if ready {
            let label = if crop.is_some() {
                "Cancel crop"
            } else {
                "Crop"
            };
            let crop_width = if crop.is_some() { 94.0 } else { 56.0 };
            let crop_x = w - 16.0 - crop_width;
            if saving {
                self.text(
                    label,
                    &self.f.btn,
                    crop_x,
                    13.0,
                    crop_width,
                    26.0,
                    self.cc(fg, 0.46),
                );
            } else {
                self.button(
                    label,
                    crop_x,
                    13.0,
                    crop_width,
                    26.0,
                    fg,
                    Action::ShelfCropToggle,
                );
            }
            if crop.is_none() && saving {
                self.text(
                    "Rotate 90°",
                    &self.f.btn,
                    w - 152.0,
                    13.0,
                    72.0,
                    26.0,
                    self.cc(fg, 0.46),
                );
            } else if crop.is_none() {
                self.button(
                    "Rotate 90°",
                    w - 152.0,
                    13.0,
                    72.0,
                    26.0,
                    fg,
                    Action::ShelfPreviewRotate,
                );
            }
            if crop.is_none() && !saving {
                self.button(
                    "Redact",
                    w - 224.0,
                    13.0,
                    66.0,
                    26.0,
                    fg,
                    Action::ShelfRedactToggle,
                );
            }
        }
        self.label(
            &item.name,
            &self.f.small_l,
            82.0,
            13.0,
            w - if ready && crop.is_none() {
                312.0
            } else {
                200.0
            },
            26.0,
            self.cc(fg, 0.95),
            false,
        );
        let (pad, top, height) = (16.0, 49.0, 145.0);
        let width = w - 2.0 * pad;
        let toolbar = top + height + 5.0;
        let footer = toolbar + 38.0;
        self.fill_rr(pad, top, width, height, 10.0, self.cc(fg, 0.06));
        let cache = self.shelf_preview_bitmap.borrow();
        let status = match &preview.image {
            Some(Ok(image)) => {
                if let Some((_, Some(bmp))) = cache.as_ref() {
                    let viewport = rect(pad + 4.0, top + 4.0, width - 8.0, height - 8.0);
                    let (l, t, r, b) = preview.view.image_bounds(
                        (image.bitmap.w as f32, image.bitmap.h as f32),
                        (viewport.left, viewport.top, viewport.right, viewport.bottom),
                    );
                    let dest = rect(l, t, r - l, b - t);
                    unsafe {
                        self.rt
                            .PushAxisAlignedClip(&viewport, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        self.rt.DrawBitmap(
                            bmp,
                            Some(&dest),
                            self.ca.get(),
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            None,
                        );
                    }
                    self.shelf_redactions(&preview.redactions, image.dimensions, (l, t, r, b));
                    if let Some(crop) = crop {
                        self.draw_shelf_crop(crop, dest, viewport, saving, preview.redacting);
                    }
                    unsafe { self.rt.PopAxisAlignedClip() };
                    self.shelf_zoom_toolbar(preview, w, toolbar, fg, dest, viewport);
                    None
                } else {
                    Some("Image preview unavailable")
                }
            }
            Some(Err(_)) => Some("Could not open this image"),
            None => Some("Loading image…"),
        };
        if let Some(status) = status {
            self.text(
                status,
                &self.f.btn,
                pad,
                top,
                width,
                height,
                self.cc(fg, 0.8),
            );
        }
        if preview.redacting {
            let hint = if fr.model.keyboard {
                "Arrows resize the box"
            } else {
                "Drag over private content"
            };
            self.text(
                hint,
                &self.f.small_l,
                pad,
                footer,
                w - 218.0,
                26.0,
                self.cc(fg, 0.85),
            );
            let pending = crop.is_some_and(|crop| {
                crop.drag.is_none()
                    && preview.image.as_ref().is_some_and(|image| {
                        image
                            .as_ref()
                            .is_ok_and(|image| crop.region(image.dimensions).is_some())
                    })
            });
            for (label, x, width, enabled, action) in [
                (
                    "Undo",
                    w - 202.0,
                    62.0,
                    !preview.redactions.is_empty(),
                    Action::ShelfRedactUndo,
                ),
                (
                    "Apply redaction",
                    w - 132.0,
                    116.0,
                    pending,
                    Action::ShelfRedactApply,
                ),
            ] {
                if enabled {
                    self.button(label, x, footer, width, 26.0, self.accent.get(), action);
                } else {
                    self.text(
                        label,
                        &self.f.btn,
                        x,
                        footer,
                        width,
                        26.0,
                        self.cc(fg, 0.48),
                    );
                }
            }
            return;
        }
        if crop.is_some() || preview.turns != 0 || !preview.redactions.is_empty() {
            let dimensions = preview
                .image
                .as_ref()
                .and_then(|image| image.as_ref().ok())
                .map(|image| image.dimensions);
            let pixels = crop.and_then(|crop| crop.pixels(dimensions?));
            let hint = if saving {
                "Preparing image…".into()
            } else if let Some(region) = pixels {
                let (cw, ch) = region.size();
                format!("{cw} × {ch} px selected")
            } else if let (None, Some((iw, ih))) = (crop, dimensions) {
                match preview.redactions.len() {
                    0 => format!("{iw} × {ih} px"),
                    1 => "1 redaction".into(),
                    count => format!("{count} redactions"),
                }
            } else if fr.model.keyboard {
                "Arrows resize the crop".into()
            } else {
                "Drag over the area to keep".into()
            };
            self.text(
                &hint,
                &self.f.small_l,
                pad,
                footer,
                w - 218.0,
                26.0,
                self.cc(fg, 0.85),
            );
            let can_export = !saving
                && match crop {
                    Some(crop) => pixels.is_some() && crop.drag.is_none(),
                    None => dimensions.is_some(),
                };
            for (label, x, width, color, action) in [
                ("Copy", w - 202.0, 62.0, fg, Action::ShelfCropCopy),
                (
                    "Save copy",
                    w - 132.0,
                    116.0,
                    self.accent.get(),
                    Action::ShelfCropSave,
                ),
            ] {
                if can_export {
                    self.button(label, x, footer, width, 26.0, color, action);
                } else {
                    self.text(
                        label,
                        &self.f.btn,
                        x,
                        footer,
                        width,
                        26.0,
                        self.cc(fg, 0.48),
                    );
                }
            }
            return;
        }
        let mut details = Vec::new();
        let deadline = fr.model.temporary_screenshot(item.id);
        if let (None, Some(Ok(image))) = (deadline, &preview.image) {
            let (iw, ih) = image.dimensions;
            details.push(format!("{iw} × {ih} px"));
        }
        if ready {
            let x = w - if deadline.is_some() { 228.0 } else { 100.0 };
            self.button(
                "Read text",
                x,
                footer,
                84.0,
                26.0,
                fg,
                Action::ShelfOp(item.id, crate::transforms::Conv::Ocr),
            );
        }
        if let Some(deadline) = deadline {
            details.push(screenshot_expiry_text(deadline, fr.now));
            self.button(
                "Keep screenshot",
                w - 136.0,
                footer,
                120.0,
                26.0,
                self.accent.get(),
                Action::KeepScreenshot(item.id),
            );
        }
        self.text(
            &details.join(" · "),
            &self.f.small_l,
            pad,
            footer,
            w - if ready && deadline.is_some() {
                252.0
            } else if deadline.is_some() {
                160.0
            } else if ready {
                124.0
            } else {
                32.0
            },
            26.0,
            self.cc(fg, 0.8),
        );
    }

    fn shelf_zoom_toolbar(
        &self,
        preview: &crate::ui_state::ShelfPreview,
        w: f32,
        y: f32,
        fg: [f32; 3],
        image: D2D_RECT_F,
        viewport: D2D_RECT_F,
    ) {
        let zoom = preview.view.magnification();
        let fit = if zoom == 1 {
            "Fit".into()
        } else {
            format!("{zoom}× · Fit")
        };
        let active = !preview.exporting && !preview.crop.as_ref().is_some_and(|c| c.drag.is_some());
        let x = 16.0;
        let control = |label, x, width, enabled, action| {
            if active && enabled {
                self.button(label, x, y, width, 26.0, fg, action);
            } else {
                self.text(label, &self.f.btn, x, y, width, 26.0, self.cc(fg, 0.48));
            }
        };
        control(
            "−",
            x,
            30.0,
            preview.view.can_zoom(-1),
            Action::ShelfPreviewZoom(-1),
        );
        control(&fit, x + 34.0, 72.0, zoom > 1, Action::ShelfPreviewZoom(0));
        control(
            "+",
            x + 110.0,
            30.0,
            preview.view.can_zoom(1),
            Action::ShelfPreviewZoom(1),
        );
        if preview.crop.is_none() && !preview.exporting {
            self.button("Float", 162.0, y, 64.0, 26.0, fg, Action::ShelfFloat);
        }
        if zoom > 1 {
            for (i, (label, enabled, dx, dy)) in [
                ("←", image.left < viewport.left - 0.5, -1, 0),
                ("↑", image.top < viewport.top - 0.5, 0, -1),
                ("↓", image.bottom > viewport.bottom + 0.5, 0, 1),
                ("→", image.right > viewport.right + 0.5, 1, 0),
            ]
            .into_iter()
            .enumerate()
            {
                control(
                    label,
                    w - 148.0 + 34.0 * i as f32,
                    30.0,
                    enabled,
                    Action::ShelfPreviewPan(dx, dy),
                );
            }
        }
    }

    fn shelf_redactions(
        &self,
        redactions: &[crate::convert::CropPixels],
        (sw, sh): (u32, u32),
        (l, t, r, b): crate::ui_state::CropBounds,
    ) {
        let dx = (r - l) / sw as f32;
        let dy = (b - t) / sh as f32;
        for mark in redactions {
            let (mw, mh) = mark.size();
            self.fill_rr(
                l + mark.left as f32 * dx,
                t + mark.top as f32 * dy,
                mw as f32 * dx,
                mh as f32 * dy,
                0.0,
                self.cc([0.0; 3], 1.0),
            );
        }
    }

    pub fn draw_reference(
        &self,
        image: &std::sync::Arc<crate::ui_state::ShelfPreviewImage>,
        view: &crate::ui_state::ShelfPreviewView,
        redactions: &[crate::convert::CropPixels],
    ) {
        if !self.gpu.as_ref().is_none_or(|gpu| gpu.begin()) {
            return;
        }
        self.cache_shelf_image(Some(image));
        let (w, h) = (self.px.0 as f32 / self.scale, self.px.1 as f32 / self.scale);
        let (pad, footer) = (8.0, 28.0);
        self.ca.set(1.0);
        unsafe {
            self.rt.BeginDraw();
            self.rt.SetTransform(&mat(self.scale, 0.0, 0.0));
            self.rt.Clear(Some(&color([0.08, 0.085, 0.10], 1.0)));
        }
        if w > 2.0 * pad && h > footer + pad {
            let cache = self.shelf_preview_bitmap.borrow();
            if let Some((_, Some(bitmap))) = cache.as_ref() {
                let (l, t, r, b) = view.image_bounds(
                    (image.bitmap.w as f32, image.bitmap.h as f32),
                    (pad, pad, w - pad, h - footer),
                );
                unsafe {
                    self.rt.PushAxisAlignedClip(
                        &rect(pad, pad, w - 2.0 * pad, h - footer - pad),
                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                    self.rt.DrawBitmap(
                        bitmap,
                        Some(&rect(l, t, r - l, b - t)),
                        1.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                }
                self.shelf_redactions(redactions, image.dimensions, (l, t, r, b));
                unsafe { self.rt.PopAxisAlignedClip() };
            } else {
                self.text(
                    "Image unavailable",
                    &self.f.center,
                    pad,
                    pad,
                    w - 2.0 * pad,
                    h - footer - pad,
                    color([1.0; 3], 0.9),
                );
            }
            let zoom = match view.magnification() {
                1 => "Fit".into(),
                factor => format!("{factor}×"),
            };
            let hint = if w >= 335.0 {
                format!("{zoom}  ·  Scroll to zoom  ·  Arrows to pan  ·  F to fit")
            } else {
                zoom
            };
            self.text(
                &hint,
                &self.f.small_c,
                pad,
                h - footer,
                w - 2.0 * pad,
                footer,
                color([1.0; 3], 0.83),
            );
        }
        let ended = unsafe { self.rt.EndDraw(None, None) };
        if let Some(gpu) = &self.gpu {
            gpu.end();
            if ended.is_err() || !gpu.present(1.0) {
                self.lost.set(true);
            }
        }
    }

    fn draw_shelf_crop(
        &self,
        crop: &crate::ui_state::ShelfCrop,
        image: D2D_RECT_F,
        viewport: D2D_RECT_F,
        saving: bool,
        redacting: bool,
    ) {
        let (x, y) = (image.left, image.top);
        let (w, h) = (image.right - x, image.bottom - y);
        if !saving {
            let l = x.max(viewport.left);
            let t = y.max(viewport.top);
            let r = image.right.min(viewport.right);
            let b = image.bottom.min(viewport.bottom);
            self.hit(l, t, r - l, b - t, Action::ShelfCropArea);
            let (ox, oy) = (self.ox.get(), self.oy.get());
            if let Some(hit) = self.hits.borrow_mut().last_mut() {
                hit.crop_image = Some((x + ox, y + oy, image.right + ox, image.bottom + oy));
            }
        }
        let Some((l, t, r, b)) = crop.bounds().filter(|&(l, t, r, b)| l < r && t < b) else {
            return;
        };
        let (l, t, r, b) = (x + l * w, y + t * h, x + r * w, y + b * h);
        if redacting {
            self.fill_rr(l, t, r - l, b - t, 0.0, self.cc(self.accent.get(), 0.3));
        } else {
            for (x, y, w, h) in [
                (x, y, w, t - y),
                (x, b, w, image.bottom - b),
                (x, t, l - x, b - t),
                (r, t, image.right - r, b - t),
            ] {
                if w > 0.0 && h > 0.0 {
                    self.fill_rr(x, y, w, h, 0.0, self.cc([0.0; 3], 0.62));
                }
            }
        }
        if r > l && b > t {
            self.stroke_rr(l, t, r - l, b - t, 0.0, self.cc([0.0; 3], 0.9), 3.0, false);
            self.stroke_rr(l, t, r - l, b - t, 0.0, self.cc([1.0; 3], 1.0), 1.0, false);
        }
    }

    /// The clipboard block under the tiles (or alone): a header and the clips in view, each a
    /// row that puts its text back on the clipboard.
    fn clip_block(&self, m: &Model, w: f32) {
        use crate::ui_state::{CLIP_HEAD_H, CLIP_ROW_H};
        let fg = self.fg();
        // Under the tiles' own part; alone, from the top of the pane.
        let top = if m.shelf.is_empty() {
            10.0
        } else {
            m.shelf_tiles_h() as f32
        };
        let (off, shown) = m.clip_view();
        if !m.shelf.is_empty() {
            self.line(
                (16.0, top - 2.0),
                (w - 16.0, top - 2.0),
                self.cc(fg, 0.07),
                1.0,
            );
        }
        self.text(
            "Clipboard",
            &self.f.small,
            18.0,
            top + 2.0,
            120.0,
            16.0,
            self.cc(GRAY, 0.85),
        );
        let n = m.clips.len();
        {
            let hov = self.hit(w - 114.0, top, 50.0, 20.0, Action::ClearClips);
            self.text(
                "Clear",
                &self.f.small_r,
                w - 112.0,
                top + 2.0,
                44.0,
                16.0,
                self.cc(fg, if hov { 0.95 } else { 0.5 }),
            );
        }
        if n > shown {
            for (on, by, icon, x) in [
                (off > 0, -1, '\u{E70E}', w - 54.0),
                (off + shown < n, 1, '\u{E70D}', w - 30.0),
            ] {
                if on {
                    let hov = self.hit(x - 4.0, top, 24.0, 20.0, Action::ClipScroll(by));
                    self.glyph_s(
                        icon,
                        x + 8.0,
                        top + 10.0,
                        self.cc(fg, if hov { 0.95 } else { 0.5 }),
                    );
                }
            }
        }
        let open_row = m.clip_ai_row();
        for i in 0..shown {
            let idx = off + i;
            let Some(text) = m.clips.get(idx) else { break };
            // Rows below the open chips move down to make room for them.
            let below = open_row.is_some_and(|p| i > p);
            let y = top
                + CLIP_HEAD_H
                + i as f32 * CLIP_ROW_H
                + if below {
                    crate::ui_state::CLIP_AI_H
                } else {
                    0.0
                };
            let hov = self.hit(10.0, y, w - 20.0, CLIP_ROW_H - 2.0, Action::CopyClip(idx));
            let ai_on = m.ai.enabled;
            if hov {
                self.fill_rr(10.0, y, w - 20.0, CLIP_ROW_H - 2.0, 8.0, self.cc(fg, 0.07));
            }
            let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
            self.label(
                &crate::secrets::mask(&one),
                &self.f.small,
                18.0,
                y + 3.0,
                w - 36.0
                    - if hov {
                        70.0 + if ai_on { 26.0 } else { 0.0 }
                    } else {
                        0.0
                    },
                16.0,
                self.cc(fg, if hov { 0.95 } else { 0.75 }),
                hov,
            );
            if hov {
                self.text(
                    "Copy",
                    &self.f.small_r,
                    w - 88.0,
                    y + 3.0,
                    44.0,
                    16.0,
                    self.cc(self.accent.get(), 0.95),
                );
                let del = self.hit(w - 38.0, y, 26.0, CLIP_ROW_H - 2.0, Action::DeleteClip(idx));
                self.glyph_s(
                    '\u{E711}',
                    w - 25.0,
                    y + 11.0,
                    self.cc(fg, if del { 0.95 } else { 0.5 }),
                );
                if ai_on {
                    let ai = self.hit(w - 114.0, y, 24.0, CLIP_ROW_H - 2.0, Action::ClipAi(idx));
                    let open = m.clip_ai == Some(idx);
                    self.glyph_s(
                        '\u{E8BD}',
                        w - 102.0,
                        y + 11.0,
                        self.cc(self.accent.get(), if ai || open { 1.0 } else { 0.7 }),
                    );
                }
            }
            if open_row == Some(i) {
                let labels = [
                    ("Explain", crate::ui_state::AiKind::Explain),
                    ("Summarise", crate::ui_state::AiKind::Summarise),
                    ("Shorten", crate::ui_state::AiKind::Shorten),
                ];
                let mut x = 18.0;
                for (label, kind) in labels {
                    let cw = crate::transforms::chip_width(label);
                    self.button(
                        label,
                        x,
                        y + CLIP_ROW_H - 1.0,
                        cw,
                        24.0,
                        self.accent.get(),
                        Action::Ai(kind, crate::ui_state::AiSource::Clip(idx)),
                    );
                    x += cw + 6.0;
                }
            }
        }
    }
}
