//! The Shelf pane: which tiles are in view.

use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ShelfFilter {
    #[default]
    All,
    Pinned,
    Collection(String),
}

impl ShelfFilter {
    pub fn label(&self) -> &str {
        match self {
            Self::All => "All items",
            Self::Pinned => "Pinned",
            Self::Collection(name) => name,
        }
    }

    fn contains(&self, item: &ShelfItem) -> bool {
        match self {
            Self::All => true,
            Self::Pinned => item.pinned,
            Self::Collection(name) => item.collection.as_ref() == Some(name),
        }
    }
}

/// Height of the clipboard block's header, of each clip row, and the padding under it.
pub const CLIP_HEAD_H: f32 = 22.0;
pub const CLIP_ROW_H: f32 = 24.0;
pub const CLIP_PAD_H: f32 = 8.0;
/// The row of Explain / Summarise / Shorten chips that opens under a clip.
pub const CLIP_AI_H: f32 = 28.0;

#[derive(Debug)]
pub struct ShelfPreviewImage {
    pub bitmap: ArtBitmap,
    pub dimensions: (u32, u32),
    pub version: Option<crate::convert::ImageVersion>,
}

#[derive(Debug)]
pub struct ShelfPreview {
    pub id: u64,
    pub request: Instant,
    pub image: Option<Result<Arc<ShelfPreviewImage>, String>>,
    pub crop: Option<ShelfCrop>,
    pub turns: u8,
    pub exporting: bool,
    pub view: ShelfPreviewView,
    pub redacting: bool,
    pub redactions: Vec<crate::convert::CropPixels>,
}

impl ShelfPreview {
    pub fn editing(&self) -> bool {
        self.crop.is_some()
            || self.turns != 0
            || self.exporting
            || self.redacting
            || !self.redactions.is_empty()
    }

    pub fn rotate_clockwise(&mut self) {
        if self.exporting || self.crop.is_some() {
            return;
        }
        if let Some(Ok(image)) = &mut self.image {
            *image = Arc::new(image.rotate_clockwise());
            self.turns = (self.turns + 1) % 4;
            self.view.center = ShelfPreviewView::default().center;
            for mark in &mut self.redactions {
                mark.rotate_clockwise();
            }
        }
    }
}

#[derive(Debug)]
pub struct ShelfPreviewView {
    level: u8,
    center: Point,
}

impl Default for ShelfPreviewView {
    fn default() -> Self {
        Self {
            level: 0,
            center: (0.5, 0.5),
        }
    }
}

impl ShelfPreviewView {
    const MAX_LEVEL: u8 = 3;

    pub fn magnification(&self) -> u32 {
        1 << self.level
    }

    pub fn can_zoom(&self, step: i8) -> bool {
        (0..=Self::MAX_LEVEL as i8).contains(&(self.level as i8 + step))
    }

    pub fn zoom(&mut self, step: i8) {
        if step == 0 {
            *self = Self::default();
        } else if self.can_zoom(step) {
            self.level = (self.level as i8 + step) as u8;
            if self.level == 0 {
                self.center = Self::default().center;
            }
        }
    }

    pub fn pan(&mut self, (dx, dy): (i8, i8)) {
        let step = 1.0 / (self.magnification() - 1).max(1) as f32;
        self.center.0 = (self.center.0 + f32::from(dx) * step).clamp(0.0, 1.0);
        self.center.1 = (self.center.1 + f32::from(dy) * step).clamp(0.0, 1.0);
    }

    pub fn image_bounds(&self, (iw, ih): Point, (l, t, r, b): CropBounds) -> CropBounds {
        let (w, h) = (r - l, b - t);
        let fit = (w / iw).min(h / ih).min(1.0);
        let scale = fit * self.magnification() as f32;
        let axis = |span: f32, image: f32, center: f32| {
            if image > span {
                (span - image) * center
            } else {
                (span - image) / 2.0
            }
        };
        let (dw, dh) = (iw * scale, ih * scale);
        let x = l + axis(w, dw, self.center.0);
        let y = t + axis(h, dh, self.center.1);
        (x, y, x + dw, y + dh)
    }
}

#[cfg(test)]
#[test]
fn zoomed_crop_uses_the_full_image_and_clamps_at_the_viewport_edge() {
    let mut view = ShelfPreviewView::default();
    let viewport = (0.0, 0.0, 200.0, 100.0);
    view.zoom(1);
    assert_eq!(
        view.image_bounds((400.0, 200.0), viewport),
        (-100.0, -50.0, 300.0, 150.0)
    );
    view.pan((1, -1));
    let image = view.image_bounds((400.0, 200.0), viewport);
    assert_eq!(image, (-200.0, 0.0, 200.0, 200.0));
    let mut drag = CropDrag::new(image, viewport, (100.0, 50.0));
    drag.update((-5.0, 120.0));
    let crop = ShelfCrop {
        selection: None,
        drag: Some(drag),
    };
    let region = crop.pixels((800, 400)).unwrap();
    assert_eq!(
        (region.left, region.top, region.right, region.bottom),
        (400, 100, 600, 200)
    );
    view.zoom(0);
    assert_eq!(view.image_bounds((400.0, 200.0), viewport), viewport);
}

impl ShelfPreviewImage {
    fn rotate_clockwise(&self) -> Self {
        let bitmap = &self.bitmap;
        let pixels = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(
            bitmap.w,
            bitmap.h,
            bitmap.bgra.as_slice(),
        )
        .expect("preview bitmap has four bytes per pixel");
        let rotated = image::imageops::rotate90(&pixels);
        let (w, h) = rotated.dimensions();
        Self {
            bitmap: ArtBitmap {
                w,
                h,
                bgra: rotated.into_raw(),
            },
            dimensions: (self.dimensions.1, self.dimensions.0),
            version: self.version,
        }
    }
}

type Point = (f32, f32);
pub type CropBounds = (f32, f32, f32, f32);

#[derive(Debug, Default)]
pub struct ShelfCrop {
    pub selection: Option<CropBounds>,
    pub drag: Option<CropDrag>,
}

#[derive(Debug)]
pub struct CropDrag {
    bounds: CropBounds,
    visible: CropBounds,
    anchor: Point,
    cursor: Point,
}

impl CropDrag {
    pub fn new(bounds: CropBounds, visible: CropBounds, mouse: Point) -> Self {
        let mut drag = Self {
            bounds,
            visible,
            anchor: (0.0, 0.0),
            cursor: (0.0, 0.0),
        };
        drag.update(mouse);
        drag.anchor = drag.cursor;
        drag
    }

    pub fn update(&mut self, mouse: Point) {
        let (l, t, r, b) = self.bounds;
        let (vl, vt, vr, vb) = self.visible;
        self.cursor = (
            ((mouse.0.clamp(vl, vr) - l) / (r - l)).clamp(0.0, 1.0),
            ((mouse.1.clamp(vt, vb) - t) / (b - t)).clamp(0.0, 1.0),
        );
    }

    pub fn selection(&self) -> CropBounds {
        let ((ax, ay), (x, y)) = (self.anchor, self.cursor);
        (ax.min(x), ay.min(y), ax.max(x), ay.max(y))
    }
}

impl ShelfCrop {
    pub fn bounds(&self) -> Option<CropBounds> {
        self.drag
            .as_ref()
            .map(CropDrag::selection)
            .or(self.selection)
    }

    pub fn pixels(&self, (w, h): (u32, u32)) -> Option<crate::convert::CropPixels> {
        let region = self.region((w, h))?;
        (region.size() != region.source).then_some(region)
    }

    pub fn region(&self, (w, h): (u32, u32)) -> Option<crate::convert::CropPixels> {
        let (l, t, r, b) = self.bounds()?;
        let x = |edge: f32| (edge * w as f32).round() as u32;
        let y = |edge: f32| (edge * h as f32).round() as u32;
        let (left, top, right, bottom) = (x(l), y(t), x(r), y(b));
        (left < right && top < bottom).then_some(crate::convert::CropPixels {
            source: (w, h),
            left,
            top,
            right,
            bottom,
        })
    }

    pub fn resize(&mut self, start: bool, dx: f32, dy: f32) {
        let (mut l, mut t, mut r, mut b) = self.selection.unwrap_or((0.0, 0.0, 1.0, 1.0));
        if start {
            l = (l + dx).clamp(0.0, (r - 0.01).max(0.0));
            t = (t + dy).clamp(0.0, (b - 0.01).max(0.0));
        } else {
            r = (r + dx).clamp((l + 0.01).min(1.0), 1.0);
            b = (b + dy).clamp((t + 0.01).min(1.0), 1.0);
        }
        self.selection = Some((l, t, r, b));
    }
}

impl Model {
    pub fn shelf_preview_item(&self) -> Option<(&ShelfPreview, &ShelfItem)> {
        let preview = self.shelf_preview.as_ref()?;
        Some((
            preview,
            self.shelf.iter().find(|item| item.id == preview.id)?,
        ))
    }

    pub fn can_preview_shelf(item: &ShelfItem) -> bool {
        !item.is_dir && crate::convert::batch_image(&item.path)
    }

    /// `[clipboard] history` as the config has it now: off forgets every clip.
    pub fn apply_clipboard(&mut self, on: bool, ttl_secs: u64) {
        self.clips_on = on;
        self.clip_ttl = Duration::from_secs(ttl_secs);
        if !on {
            self.clear_clips();
        }
    }

    /// Forget every clip (the Clear link, lock, sleep, an emptied clipboard).
    pub fn clear_clips(&mut self) {
        self.clips.clear();
        self.clip_ai = None;
        self.clip_off = 0;
    }

    /// Forget clip `i`.
    pub fn remove_clip(&mut self, i: usize) {
        if i < self.clips.len() {
            self.clips.remove(i);
            self.clip_ai = None;
        }
        // Stay within what is left.
        self.scroll_clips(0);
    }

    /// A clip taken from the clipboard (after the rules said it may be kept).
    pub fn add_clip(&mut self, text: &str) {
        if self.clips_on {
            self.clips.add(text);
            self.clip_ai = None;
            self.clip_off = 0;
        }
    }

    /// Whether the Shelf pane has a clipboard block to show.
    pub fn clips_shown(&self) -> bool {
        self.clips_on && self.clips.len() > 0
    }

    /// Clips in view: where they start and how many.
    pub fn clip_view(&self) -> (usize, usize) {
        let n = self.clips.len();
        let off = self
            .clip_off
            .min(n.saturating_sub(crate::clipboard::CLIP_ROWS));
        (off, n.saturating_sub(off).min(crate::clipboard::CLIP_ROWS))
    }

    /// Scroll the clips by `by` rows, staying within them.
    pub fn scroll_clips(&mut self, by: i32) {
        let max = self.clips.len().saturating_sub(crate::clipboard::CLIP_ROWS) as i32;
        let (off, _) = self.clip_view();
        self.clip_off = (off as i32 + by).clamp(0, max) as usize;
    }

    /// Height of the clipboard block (0 without clips).
    pub fn clips_h(&self) -> f64 {
        if !self.clips_shown() {
            return 0.0;
        }
        let ai = if self.clip_ai_row().is_some() {
            CLIP_AI_H
        } else {
            0.0
        };
        (CLIP_HEAD_H + self.clip_view().1 as f32 * CLIP_ROW_H + CLIP_PAD_H + ai) as f64
    }

    pub fn temporary_screenshot(&self, id: u64) -> Option<Instant> {
        if self.screenshot_lifetime.is_zero() {
            return None;
        }
        self.expiring_shots
            .get(&id)?
            .checked_add(self.screenshot_lifetime)
    }

    pub fn selected_temporary_screenshot(&self) -> Option<Instant> {
        self.temporary_screenshot(self.shelf_sel?)
    }

    /// Height of the shelf's own part (tiles, hint or the selected item's chips), without the tab
    /// strip and the clips. Nothing when only clips are there.
    pub fn shelf_tiles_h(&self) -> f64 {
        if self.shelf_collection_id.is_some() {
            return 154.0;
        }
        self.shelf_content_h()
            + if self.shelf_filters().len() > 1 {
                32.0
            } else {
                0.0
            }
    }

    fn shelf_content_h(&self) -> f64 {
        if self.shelf.is_empty() {
            0.0
        } else if self.shelf_batch.is_some() {
            211.0
        } else if self.shelf_sel.is_some() {
            136.0 + self.shelf_details_h() as f64 + 32.0 * (self.shelf_chip_lines() - 1) as f64
        } else {
            if self
                .shelf
                .iter()
                .any(|item| !item.is_dir && crate::convert::batch_image(&item.path))
            {
                126.0
            } else {
                118.0
            }
        }
    }

    pub fn shelf_details_h(&self) -> f32 {
        if self.selected_temporary_screenshot().is_some() {
            34.0
        } else {
            0.0
        }
    }

    /// How many lines the selected shelf item's action chips take (1 when none is selected).
    pub fn shelf_chip_lines(&self) -> usize {
        let Some(it) = self
            .shelf_sel
            .and_then(|id| self.shelf.iter().find(|i| i.id == id))
        else {
            return 1;
        };
        let chips = self.chips_of(&it.path);
        let mut labels: Vec<&str> = chips.iter().map(|c| c.0).collect();
        if Self::can_preview_shelf(it) {
            labels.insert(0, "Preview");
        }
        labels.extend([if it.pinned { "Unpin" } else { "Pin" }, "Collection"]);
        if !it.is_dir && !self.shelf_batch_running {
            labels.push("Copy to folder");
        }
        labels.push(if it.owned {
            "Delete shelf copy"
        } else {
            "Remove link"
        });
        crate::transforms::chip_lines(&labels, 380.0 - 8.0).len()
    }

    /// Panels that currently have something to show, in priority order.
    /// Left to right: shelf, music, the quick controls (home), then what comes and goes (dev
    /// work, a running timer), and the battery at the right end.
    /// The shelf tiles in view, and where they start (clamped, so removing items never
    /// leaves the row scrolled past its end).
    pub fn shelf_filters(&self) -> Vec<ShelfFilter> {
        let mut filters = vec![ShelfFilter::All];
        if self.shelf.iter().any(|item| item.pinned) || self.shelf_filter == ShelfFilter::Pinned {
            filters.push(ShelfFilter::Pinned);
        }
        let collections: std::collections::BTreeSet<_> = self
            .shelf
            .iter()
            .filter_map(|item| item.collection.as_ref())
            .chain(match &self.shelf_filter {
                ShelfFilter::Collection(name) => Some(name),
                _ => None,
            })
            .collect();
        filters.extend(
            collections
                .into_iter()
                .cloned()
                .map(ShelfFilter::Collection),
        );
        filters
    }

    pub fn shelf_items(&self) -> impl Iterator<Item = &ShelfItem> {
        self.shelf
            .iter()
            .filter(|item| item.pinned)
            .chain(self.shelf.iter().filter(|item| !item.pinned))
            .filter(|item| self.shelf_filter.contains(item))
    }

    pub fn shelf_page(&self) -> (usize, Vec<&ShelfItem>) {
        let off = self
            .shelf_off
            .min(self.shelf_items().count().saturating_sub(SHELF_VISIBLE));
        (
            off,
            self.shelf_items().skip(off).take(SHELF_VISIBLE).collect(),
        )
    }

    pub fn choose_shelf_filter(&mut self, filter: ShelfFilter) {
        self.shelf_filter = filter;
        self.shelf_off = 0;
        self.shelf_sel = None;
        self.shelf_batch = None;
    }

    /// Scroll the shelf row by `by` tiles, staying within it.
    pub fn scroll_shelf(&mut self, by: i32) {
        let (off, _) = self.shelf_page();
        let max = self.shelf_items().count().saturating_sub(SHELF_VISIBLE) as i32;
        self.shelf_off = (off as i32 + by).clamp(0, max) as usize;
    }
}

impl Model {
    /// The chips of a shelf item: its file actions, and (with `[ai]` on) the ones that ask Ollama.
    pub fn chips_of(&self, path: &std::path::Path) -> Vec<(&'static str, crate::transforms::Conv)> {
        let mut c = crate::transforms::chips_for(path);
        if self.ai.enabled {
            c.extend(crate::transforms::ai_chips(path));
        }
        c
    }

    /// Where the open clip AI row sits among the clips in view, when it is in view.
    pub fn clip_ai_row(&self) -> Option<usize> {
        if !self.ai.enabled {
            return None;
        }
        let idx = self.clip_ai?;
        let (off, shown) = self.clip_view();
        (idx >= off && idx < off + shown).then(|| idx - off)
    }

    /// The ✦ on a clip: open (or close) its chips.
    pub fn toggle_clip_ai(&mut self, i: usize) {
        self.clip_ai = if self.clip_ai == Some(i) || i >= self.clips.len() {
            None
        } else {
            Some(i)
        };
    }
}

#[cfg(test)]
mod crop_tests {
    use super::*;

    #[test]
    fn reversed_drag_maps_to_source_pixels_and_clamps_at_the_image_edge() {
        let bounds = (10.0, 20.0, 210.0, 120.0);
        let mut drag = CropDrag::new(bounds, bounds, (160.0, 100.0));
        drag.update((-10.0, 45.0));
        let crop = ShelfCrop {
            drag: Some(drag),
            ..Default::default()
        };
        let pixels = crop.pixels((1000, 500)).unwrap();
        assert_eq!(
            (pixels.left, pixels.top, pixels.right, pixels.bottom),
            (0, 125, 750, 400)
        );
    }
}
