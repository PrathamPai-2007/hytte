//! Direct2D / DirectWrite renderer.
//!
//! A Direct2D device context draws into a composition swap chain shown through
//! DirectComposition (`gpu.rs`): no readback, no per-frame copy.
//!
//! All drawing is in logical px; one scale transform maps to device px. The
//! pill hangs from the top-centre of a fixed transparent canvas, and only the
//! pill (plus its soft glow) is visible: a window region trims the rest.

use crate::animation::motion;
use crate::config::{Config, Val};
use crate::gpu::Gpu;
use crate::power::Mode;
use crate::ui_state::{
    Anim, Bubble, ChipAction, Field, InboxTaskAction, Model, Panel, Scene, TaskView, Tone, LOCK_W,
    TAB_H,
};
use hytte_proto::TaskEvent;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
use windows_numerics::{Matrix3x2, Vector2};

mod agents;
mod ask;
/// Logical canvas size (the window), pill hangs from the top centre.
mod cards;
mod compact;
mod home;
mod inbox;
mod jot;
mod media;
mod nudge;
mod pill;
mod prims;
mod projects;
mod script;
pub(crate) mod search;
mod settings;
mod settings_table;
mod shelf;
mod tasks;
mod timer;
mod weather;

pub use settings_table::*;

/// Derive the whole reveal from the scene spring, including during a reversal.
/// A quadratic delay keeps every row moving without a hard start threshold.
/// Limit the slope correction to 0.6 so opacity always increases with progress.
fn group_reveal(alpha: f32, index: u8) -> (f32, f32) {
    let depth = index.min(5) as f32;
    let a = alpha - 0.12 * depth * alpha * (1.0 - alpha);
    (a, 0.5 * depth * (1.0 - a))
}

#[test]
fn reveal_is_bounded_and_reversible() {
    for i in [0, 1, 2, 3, 4, 5, 255] {
        let mut prev = group_reveal(0.0, i);
        assert_eq!(prev.0, 0.0);
        for frame in 1..=100 {
            let alpha = frame as f32 / 100.0;
            let next = group_reveal(alpha, i);
            assert!(next.0 > prev.0 && next.0 <= alpha);
            assert!(next.1 <= prev.1 && prev.1 - next.1 < 0.05);
            prev = next;
        }
        assert_eq!(prev, (1.0, 0.0));
    }
}

type ShelfPreviewBitmap = (
    std::sync::Arc<crate::ui_state::ShelfPreviewImage>,
    Option<ID2D1Bitmap>,
);

/// Notes or to-dos with where each was drawn.
type JotRows = Vec<(crate::jot::Jot, f32)>;

pub const CANVAS_W: f32 = 460.0;
pub const CANVAS_H: f32 = 310.0;
const HOT_ZONE_H: f32 = 40.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    BrowsePacks,
    PackInfo(String),
    InstallPack(String),
    ConfirmUninstallPack(String),
    UninstallPack(String),
    CancelUninstallPack,
    DismissTask(String),
    CopyText(String),
    SearchCalculation(Option<String>),
    SearchCurrency(String, String),
    SearchStatus(&'static str),
    SearchTodo(u64),
    SearchCapture(crate::jot::Kind, String, Option<crate::jot::ReminderTime>),
    SearchSchedule(u64, crate::jot::ReminderTime),
    OpenPath(PathBuf),
    DismissChip,
    /// One of a chip's extra buttons.
    Chip(crate::ui_state::ChipAction),
    MediaPrev,
    MediaToggle,
    MediaNext,
    /// The media timeline: a press seeks (and drags) to where the pointer is.
    Seek,
    /// Click on a task row: bring its terminal to the front.
    /// (owner pid, task id): focus the terminal window, then its tab when known.
    FocusTerminal(u32, String),
    /// Return from the quick Inbox, Projects or Search panel.
    Back,
    OpenInbox(bool),
    InboxPage(i32),
    InboxFilter(crate::ui_state::InboxFilter),
    InboxPin(crate::ui_state::OutcomeKey),
    InboxSnooze(crate::ui_state::OutcomeKey),
    InboxGroup(crate::ui_state::OutcomeKey),
    ClearInbox(Option<crate::ui_state::OutcomeKey>),
    UndoInbox,
    MarkInboxRead,
    CopyInboxError(crate::ui_state::OutcomeKey),
    InboxTask(String, InboxTaskAction),
    InboxTerminal(String, Instant),
    InboxLiveTask(String, Instant, InboxTaskAction),
    InboxFile(PathBuf, bool),
    DropTarget(crate::transforms::Conv),
    OpenSearch,
    OpenProfiles,
    RunFlow(String),
    SelectPanel(Panel),
    BrowsePane(Panel),
    SearchPage(i32),
    SearchExample(&'static str),
    SearchFilter(&'static str),
    SearchShelf(u64),
    SearchInbox(crate::ui_state::OutcomeKey),
    SearchSettings(String),
    SearchResult(Box<Action>),
    SearchSecondary(Box<Action>),
    SearchFocus(u32),
    SearchFocusPreset(String),
    SearchScript(String, Option<String>),
    SearchAgent(String, Instant),
    Presentation(bool),
    EditFocusPreset(String, Option<u32>),
    SearchMic(bool),
    SearchPin(crate::ui_state::Shortcut),
    Projects(Option<String>),
    ProjectCreate,
    ProjectPage(i32),
    ProjectPick(bool),
    ProjectPin(String),
    ProjectRemove(String),
    SetupHealth,
    ReplayWelcome,
    BackupChoose(Option<bool>),
    RetrySettings,
    ProjectAttach(String, crate::ui_state::Attachment),
    ProjectOpen(crate::ui_state::Attachment),
    OpenPort(u16),
    OpenLivePort(u16, u32),
    /// First click arms ("Kill?"), second confirms.
    KillPort(u16, u32),
    /// (port, pid, task id): stop the server and run its terminal command again. First click
    /// arms ("Restart?"), second confirms, like Stop.
    RestartPort(u16, u32, String),
    ShelfTile(u64),
    ShelfFilter(crate::ui_state::ShelfFilter),
    ShelfPin(u64),
    ShelfCollection(u64),
    SaveShelfCollection,
    CancelShelfCollection,
    ShelfPreview(u64),
    ShelfPreviewBack,
    ShelfPreviewRotate,
    ShelfPreviewZoom(i8),
    ShelfPreviewPan(i8, i8),
    ShelfFloat,
    ShelfRedactToggle,
    ShelfRedactApply,
    ShelfRedactUndo,
    ShelfCropToggle,
    ShelfCropArea,
    ShelfCropSave,
    ShelfCropCopy,
    ShelfBatch,
    BatchSelect(u64),
    BatchRun(crate::convert::BatchOp),
    /// Scroll the shelf row by this many tiles.
    ShelfScroll(i32),
    /// Put the clipboard history's clip at this place back on the clipboard.
    CopyClip(usize),
    /// Scroll the clipboard history by this many rows.
    ClipScroll(i32),
    /// Forget the clip at this place / every clip.
    DeleteClip(usize),
    ClearClips,
    RemoveShelf(u64),
    KeepScreenshot(u64),
    /// Run a Drop Vault transform on a shelf item.
    ShelfOp(u64, crate::transforms::Conv),
    ToggleMic,
    ToggleSpeaker,
    Brightness,
    /// Click on the volume bar: the level comes from where it was clicked.
    Volume,
    /// One app's bar in the per-app volume list (by exe name): drag, click or scroll.
    AppVolume(String),
    /// The pill-opacity slider in settings: drag or click; saved on release.
    Opacity,
    /// The glow-strength slider of the big settings window.
    Glow,
    /// The custom skin's hue and vividness sliders: drag or click; saved on release.
    Hue,
    Vivid,
    /// The Custom skin disc: the skin becomes this colour (0xRRGGBB).
    SkinColor(u32),
    /// A hotkey row: wait for the next key combination and write it to this setting.
    Hotkey(&'static str),
    /// A section in the settings window's list: scroll to it.
    Jump(usize),
    /// The settings window's search field: clear what was typed.
    ClearSearch,
    /// The pin in the tab strip: keep the pill open (or let it close again).
    Pin,
    /// "Custom" on a setting only `config.toml` can hold: open the file at it (the hint id).
    EditConfig(&'static str),
    /// The chevron at the end of the volume bar: open / close the per-app list.
    ToggleApps,
    /// Keep-awake tile: off -> an hour -> on -> off.
    CycleAwake,
    /// Open the Timer pane or its standalone setup card.
    OpenTimer,
    /// Timer setup: minutes up (+1) or down (-1) one wheel notch.
    TimerNudge(i32),
    /// Set the minutes the timer panel will start with.
    TimerMinutes(u32),
    NamePreset,
    SavePreset,
    CancelPreset,
    TimerStart(crate::timer::TimerKind),
    /// Start a break of this many minutes.
    TimerBreak(u32),
    TimerAdd(u32),
    TimerStop,
    TimerPause,
    TimerDismiss,
    /// Close the timer setup card.
    TimerClose,
    TimerView(crate::ui_state::TimerView),
    StopwatchToggle,
    StopwatchLap,
    StopwatchReset,
    StopwatchCopy,
    PickNotificationSound(&'static str),
    PreviewNotificationSound(&'static str),
    CountdownStart(Option<(u32, String)>),
    CountdownPause(u64),
    CountdownExtend(u64),
    CountdownStop(u64),
    SetPowerMode(Mode),
    /// Run a failed command again in a new terminal window (task id).
    Rerun(String),
    /// Bring the media app (AppUserModelId) to the front.
    FocusMedia(String),
    /// Open the settings pane on this group, or close it (None).
    /// Move a pane (`panes.<key>`) earlier (-1) or later (1) in the tab order.
    PaneMove(&'static str, i8),
    /// Write one `section.key` to `config.toml`; it applies straight away.
    Set(&'static str, Val),
    /// Open `config.toml` for the settings the pane doesn't have.
    OpenConfig,
    /// Open the manual (the settings window's Manual button).
    OpenManual,
    /// Fold or unfold a settings card's "More settings" rows (by the card's name).
    ToggleMore(&'static str),
    /// Run the `[[action]]` with this name (a script pane row or button), handing it the `arg`.
    Named(String, Option<String>),
    /// Run a script pane's command now, without waiting for its next turn.
    ScriptRefresh(u8),
    /// A text field: click to type in it.
    Field(Field),
    /// The Notes field's 24 h / Keep switch.
    NoteKeep(bool),
    /// Tick or untick a to-do.
    ToggleJot(u64),
    /// Edit an existing note or to-do in the field.
    EditJot(u64),
    RemindJot(u64),
    /// Keep a temporary note for good.
    KeepJot(u64),
    DeleteJot(u64),
    UndoJot,
    /// A suggestion in the Weather place chooser.
    PickPlace(usize),
    /// The place name in the Weather pane: choose another place.
    ChangePlace,
    /// "Search more widely": the OpenStreetMap lookup.
    SearchWide,
    /// Close the place chooser and keep the current place.
    CancelPlace,
    /// Fetch the forecast again after a failure.
    RetryWeather,
    /// Break reminder: remind me again in ten minutes.
    NudgeSnooze,
    /// Break reminder: done, or not now.
    NudgeSkip,
    /// The moon in the Media pane: open or close the sleep timer chips.
    SleepMenu,
    SleepSet(crate::sleep::Kind),
    SleepCancel,
    LyricsOpen,
    LyricsClose,
    LyricsRetry,
    /// The Ask pane: ask what is in the field / stop the answer / forget it.
    AskSend,
    AskStop,
    AskClear,
    /// Look at Ollama again.
    AskRetry,
    /// Start Ollama (or, when it isn't installed, open its download page).
    AskStart,
    /// Have Ollama download the model / stop the download.
    AskPull,
    AskWarm,
    AskUnload,
    AskRunAnyway,
    AskCancelTight,
    AskPullStop,
    /// A one-click action on a clip, a shelf file or a failed command.
    Ai(crate::ui_state::AiKind, crate::ui_state::AiSource),
    /// Close the AI card (and stop its answer).
    AiDismiss,
    /// Show / hide the Explain, Summarise and Shorten chips under a clip.
    ClipAi(usize),
}

/// What the big settings window tells the renderer about the pointer and the scroll.
#[derive(Default)]
pub struct PackBrowser {
    pub index: Option<std::sync::Arc<Vec<crate::registry::Entry>>>,
    pub selected: Option<String>,
    pub detail: Option<String>,
    pub status: Option<String>,
    pub busy: bool,
    pub installed: std::collections::BTreeMap<String, String>,
    pub confirm_remove: Option<String>,
}

impl PackBrowser {
    const TERMS: &'static str =
        "panes pane packs browse store install installed uninstall remove archive";

    fn matches(entry: &crate::registry::Entry, query: &str) -> bool {
        entry.name.contains(query) || entry.description.to_lowercase().contains(query)
    }
}

/// What the big settings window tells the renderer about the pointer and the scroll.
pub struct SettingsView<'a> {
    /// Pointer in client logical px.
    pub mouse: Option<(f32, f32)>,
    pub unsaved: bool,
    pub pressed: bool,
    pub light: bool,
    pub accent: [f32; 3],
    pub scroll: f32,
    /// The scroll bar was used or pointed at lately.
    pub scrolling: bool,
    /// Seconds since the last frame (drives the easing).
    pub dt: f32,
    /// 0 -> 1 over the first moments after the window opens.
    pub open: f32,
    /// A note shown over the bottom of the page, and how visible it is (0..1).
    pub toast: Option<(&'a str, f32)>,
    /// What was typed in the search field (rows and sections not matching it are hidden).
    pub query: &'a str,
    pub packs: Option<&'a PackBrowser>,
    pub health: Option<&'a [crate::cli::doctor::Line]>,
    pub health_busy: bool,
    /// The hotkey setting waiting for a key combination, if any.
    pub capture: Option<&'static str>,
}

/// What a settings-window frame laid out.
#[derive(Default)]
pub struct SettingsOut {
    /// Height of everything, for limiting the scroll.
    pub content: f32,
    /// Where each section starts (content px), for the section list's jumps.
    pub tops: Vec<f32>,
    /// Something is still easing: draw another frame soon.
    pub busy: bool,
}

#[derive(Debug, Clone)]
pub struct Hit {
    /// Canvas-logical rect: left, top, right, bottom.
    pub rect: (f32, f32, f32, f32),
    pub action: Action,
    /// Full image rect for a crop hit clipped to the preview viewport.
    pub crop_image: Option<crate::ui_state::CropBounds>,
}

/// Device/logical size of the region actually drawn and presented this frame.
#[derive(Debug, Clone, Copy)]
pub struct Crop {
    pub w_px: i32,
    pub h_px: i32,
    pub w_log: f32,
    /// Device-pixel rect (left, top, right, bottom) holding the pill and its glow. The
    /// GPU path presents the whole canvas and shows only this part (a window region).
    pub clip: (i32, i32, i32, i32),
}

pub struct Frame<'a> {
    pub model: &'a Model,
    pub anim: &'a Anim,
    pub now: Instant,
    pub dt: f32,
    pub mouse: Option<(f32, f32)>,
    /// The left button is held down (buttons under the pointer press in).
    pub pressed: bool,
    /// Light theme: a pale pill with dark text.
    pub light: bool,
    /// The Windows accent colour, in the shade that suits this theme (selection, primary
    /// buttons, the keyboard focus ring). Status colours don't follow it.
    pub accent: [f32; 3],
    /// Keyboard focus: the index of the clickable region that has it (Tab / Shift+Tab).
    pub focus: Option<usize>,
    /// A drag is in flight near the top edge: widen the (invisible) hit zone.
    pub armed: bool,
    /// The timer alarm is sounding.
    pub ringing: bool,
    /// The text caret is in its visible half of the blink.
    pub caret_on: bool,
}

struct Fmts {
    title: IDWriteTextFormat,
    body: IDWriteTextFormat,
    small: IDWriteTextFormat,
    small_r: IDWriteTextFormat,
    small_l: IDWriteTextFormat,
    mono: IDWriteTextFormat,
    big: IDWriteTextFormat,
    btn: IDWriteTextFormat,
    wrap: IDWriteTextFormat,
    center: IDWriteTextFormat,
    big_c: IDWriteTextFormat,
    /// Lyrics: centred, wraps to a second line.
    lyric: IDWriteTextFormat,
    small_c: IDWriteTextFormat,
    /// Segoe Fluent Icons glyphs, centred in their box (see `glyph`).
    icon: IDWriteTextFormat,
    /// The same, larger (tiles, placeholders).
    icon_l: IDWriteTextFormat,
    /// The same, smaller (tab strip).
    icon_s: IDWriteTextFormat,
    /// Big display numbers (timer, battery percent).
    hero: IDWriteTextFormat,
}

pub struct Renderer {
    factory: ID2D1Factory,
    factory1: ID2D1Factory1,
    /// What every draw call uses: the device context.
    rt: ID2D1RenderTarget,
    /// The swap chain and composition; None only for the offscreen snapshot renderer.
    gpu: Option<Gpu>,
    /// Window rect and region last applied, so they are only set on change.
    placed: Cell<(i32, i32, i32, i32)>,
    region: Cell<(i32, i32, i32, i32)>,
    /// The device was lost; the window layer calls `rebuild_gpu`.
    lost: Cell<bool>,
    br: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    dashed: ID2D1StrokeStyle,
    f: Fmts,
    dw: IDWriteFactory,
    /// The label scrolling under the pointer: (its text's hash, animation time it started).
    marquee: Cell<Option<(u64, f32)>>,
    /// A marquee ran this frame: the frame loop keeps ticking (see `wants_frames`).
    scrolling: Cell<bool>,
    px: (i32, i32),
    scale: f32,
    // per-frame scratch
    ca: Cell<f32>,
    /// Settings window: the extra vertical offset hits are registered at (its scroll).
    oy: Cell<f32>,
    /// Settings window: a hover note is still on its way (another frame is due).
    fx_busy: Cell<bool>,
    /// The live scene while it fades in: its opacity, the content fade for the pill's height,
    /// and its offset. `group` staggers what is drawn after it by it. None when settled.
    stagger: Cell<Option<(f32, f32, f32, f32)>>,
    /// The live scene is fully shown (not fading in): a row that appears now is new, and
    /// comes in on its own (`row`).
    steady: Cell<bool>,
    /// The scene drawn live in the frame before: a pane is only steady from its second frame.
    prev_live: Cell<Option<Scene>>,
    /// Notes and to-dos drawn last frame (with where), and the ones that have since gone and
    /// are fading out where they were (`render/jot.rs`).
    jot_last: RefCell<(Option<Scene>, JotRows)>,
    jot_ghosts: RefCell<JotRows>,
    /// Measured widths of single characters per text format: (format, char) -> px.
    char_ws: RefCell<HashMap<(usize, char), f32>>,
    /// Rolling numbers (`digits`): the text shown now and the one it rolled from, per key.
    rolls: RefCell<HashMap<u64, (String, String)>>,
    /// Reduced motion is on (Windows' animation effects are off).
    reduced: Cell<bool>,
    /// Keyed springs for hover, press, values and positions (`render/tween.rs`).
    tweens: RefCell<tween::Tweens>,
    /// The settings row the pointer is on this frame (key, row y), and how long the same one
    /// has been pointed at (for the hover note).
    tip_now: Cell<Option<(&'static str, f32)>>,
    /// The settings cards whose "More settings" rows are shown (not saved).
    more_open: RefCell<Vec<&'static str>>,
    tip: RefCell<(&'static str, f32)>,
    ox: Cell<f32>,
    t: Cell<f32>,
    mouse: Cell<Option<(f32, f32)>>,
    hits: RefCell<Vec<Hit>>,
    art: RefCell<Option<ID2D1Bitmap>>,
    thumbs: RefCell<HashMap<u64, ID2D1Bitmap>>,
    shelf_preview_bitmap: RefCell<Option<ShelfPreviewBitmap>>,
    art_gen: Cell<u32>,
    /// Cached gradient brushes (see `body_brush` / `shimmer_brush`).
    /// One slot per `Grad`, rebuilt only when its key (colour, theme) changes.
    grads: RefCell<[Option<CachedGrad>; GRADS]>,
    /// UTF-16 scratch for `text`, reused across calls.
    wide: RefCell<Vec<u16>>,
    /// While the pill morphs between a compact scene and its expanded twin: how far along
    /// (0 = compact, 1 = expanded). Shared elements slide by it; see `hero`.
    morph: Cell<Option<f32>>,
    pressed: Cell<bool>,
    light: Cell<bool>,
    skin: Cell<crate::skin::Skin>,
    accent: Cell<[f32; 3]>,
    focus: Cell<Option<usize>>,
    /// True while the live scene (not the one fading out) is drawing: only it shows focus.
    focus_live: Cell<bool>,
    /// Right edge available to the compact task label this frame (see `exp_label_w`): both
    /// scenes of a morph must agree on the shared label's two end positions.
    hero_right: Cell<f32>,
    /// The room kept at the pill's right for the mic lock and privacy dots (see `scene`).
    pad_r: Cell<f32>,
    /// Last pill silhouette, keyed by its size: ambient frames (spinner, pulses) repeat it.
    geom: RefCell<Option<([u32; 2], ID2D1PathGeometry)>>,
    /// Continuous-curvature rounded rectangles by their box (`smooth_rr`).
    smooth: RefCell<HashMap<[u32; 5], ID2D1PathGeometry>>,
    /// The steady pill's background as bitmaps (`render/pill.rs`).
    bg: RefCell<pill::BgCache>,
}

/// Cached gradient brushes (see `Renderer::grad`).
#[derive(Clone, Copy)]
enum Grad {
    Body,
    Shimmer,
    /// The context colour pooling up from the bottom of the body.
    /// The rim: faint at the top edge, brighter round the bottom curve.
    Rim,
}
const GRADS: usize = 4;
/// A cached brush and the key it was built for.
type CachedGrad = ([f32; 4], ID2D1LinearGradientBrush);

const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const BLUE: [f32; 3] = [0.35, 0.63, 1.0];
const GREEN: [f32; 3] = [0.20, 0.82, 0.48];
const RED: [f32; 3] = [1.0, 0.35, 0.37];
const PURPLE: [f32; 3] = [0.65, 0.54, 0.98];
const ORANGE: [f32; 3] = [1.0, 0.62, 0.04];
const CAM: [f32; 3] = [0.19, 0.82, 0.35];
const GRAY: [f32; 3] = [0.62, 0.62, 0.68];
const AMBER: [f32; 3] = [1.0, 0.72, 0.20];

fn color(c: [f32; 3], a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c[0],
        g: c[1],
        b: c[2],
        a: a.clamp(0.0, 1.0),
    }
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// One continuous-curvature corner of a clockwise path, from where the curve leaves the edge
/// before the corner (the path is drawn on to there with a line) to where it meets the edge
/// after it. (cx, cy) is the corner; `turn` 0..3 is which one (top right, bottom right, bottom
/// left, top left). `r` is the radius of the circle in the middle of the bend; the curve
/// starts 1.6 r from the corner, or as far as `room` allows (the smoothing shrinks first, then
/// the radius).
///
/// The construction is the usual smoothed corner: a straight edge eases into a shortened arc
/// through a cubic on each side, so the curvature rises from zero instead of jumping.
unsafe fn smooth_corner(s: &ID2D1GeometrySink, cx: f32, cy: f32, turn: u8, r: f32, room: f32) {
    let mut r = r.min(room);
    let mut sm = 0.6f32;
    if (1.0 + sm) * r > room {
        sm = (room / r - 1.0).max(0.0);
        r = r.min(room);
    }
    let p = (1.0 + sm) * r;
    let arc = 90.0 * (1.0 - sm);
    let arc_len = (arc / 2.0).to_radians().sin() * r * std::f32::consts::SQRT_2;
    let alpha = (90.0 - arc) / 2.0;
    let p3p4 = r * (alpha / 2.0).to_radians().tan();
    let beta = 45.0 * sm;
    let c = p3p4 * beta.to_radians().cos();
    let d = c * beta.to_radians().tan();
    let b = (p - arc_len - c - d) / 3.0;
    let a = 2.0 * b;
    // The top-right corner at the origin; the others are it turned by quarters.
    let at = |px: f32, py: f32| {
        let (x, y) = match turn {
            0 => (px, py),
            1 => (-py, px),
            2 => (-px, -py),
            _ => (py, -px),
        };
        v(cx + x, cy + y)
    };
    s.AddLine(at(-p, 0.0));
    s.AddBezier(&D2D1_BEZIER_SEGMENT {
        point1: at(-p + a, 0.0),
        point2: at(-p + a + b, 0.0),
        point3: at(-p + a + b + c, d),
    });
    let (ex, ey) = (-p + a + b + c + arc_len, d + arc_len);
    if arc_len > 0.01 {
        s.AddArc(&D2D1_ARC_SEGMENT {
            point: at(ex, ey),
            size: D2D_SIZE_F {
                width: r,
                height: r,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
    }
    s.AddBezier(&D2D1_BEZIER_SEGMENT {
        point1: at(ex + d, ey + c),
        point2: at(ex + d, ey + b + c),
        point3: at(0.0, p),
    });
}

fn mat(s: f32, tx: f32, ty: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: s,
        M12: 0.0,
        M21: 0.0,
        M22: s,
        M31: tx * s,
        M32: ty * s,
    }
}
fn task_color(t: &TaskView) -> [f32; 3] {
    match t.event {
        TaskEvent::Start | TaskEvent::Progress | TaskEvent::Resumed => BLUE,
        TaskEvent::NeedsInput => AMBER,
        TaskEvent::Done => GREEN,
        TaskEvent::Failed => RED,
        TaskEvent::Lost => GRAY,
    }
}

pub fn fmt_dur(ms: u64) -> String {
    let s = ms / 1000;
    if s < 1 {
        format!("{ms}ms")
    } else if s < 60 {
        format!("{}.{}s", s, (ms % 1000) / 100)
    } else {
        format!("{}m {:02}s", s / 60, s % 60)
    }
}

fn union_rect(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

fn contains_rect(outer: (i32, i32, i32, i32), inner: (i32, i32, i32, i32)) -> bool {
    outer.0 <= inner.0 && outer.1 <= inner.1 && outer.2 >= inner.2 && outer.3 >= inner.3
}

/// Fluent volume glyph for a level 0..1.
fn volume_glyph(v: f32) -> char {
    match v {
        v if v <= 0.0 => '\u{E992}',
        v if v < 0.34 => '\u{E993}',
        v if v < 0.67 => '\u{E994}',
        _ => '\u{E995}',
    }
}

/// Fluent glyph for a pane's icon in the strip.
fn panel_glyph(p: Panel) -> char {
    match p {
        Panel::Shelf => '\u{E7B8}',
        Panel::Media => '\u{EC4F}',
        Panel::Home => '\u{E80F}',
        Panel::Tasks => '\u{E756}',
        Panel::Agents => '\u{E99A}',
        Panel::Timer => '\u{E916}',
        Panel::Power => '\u{E83F}',
        Panel::Notes => '\u{E70B}',
        Panel::Todo => '\u{E73A}',
        Panel::Weather => '\u{E753}',
        Panel::Ask => '\u{E8BD}',
        Panel::Inbox => '\u{E715}',
        Panel::Search => '\u{E721}',
        Panel::Projects => '\u{E7B8}',
        Panel::Script(_) => '\u{E71D}',
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Rough width of a button label in logical px (10.5 px semibold).
fn text_w(s: &str) -> f32 {
    s.chars().count() as f32 * 6.1
}

fn fmt_clock(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Renderer {
    /// Renderer presenting through DirectComposition into `hwnd`, which must have been
    /// created with `WS_EX_NOREDIRECTIONBITMAP`.
    pub fn new(hwnd: HWND) -> windows::core::Result<Self> {
        let factory1: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let g = Gpu::new(&factory1, hwnd, CANVAS_W as u32, CANVAS_H as u32)?;
        Self::build(factory1, g.dc.cast()?, Some(g))
    }

    fn build(
        factory1: ID2D1Factory1,
        rt: ID2D1RenderTarget,
        gpu: Option<Gpu>,
    ) -> windows::core::Result<Self> {
        unsafe {
            let factory: ID2D1Factory = factory1.cast()?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let br = rt.CreateSolidColorBrush(&color(WHITE, 1.0), None)?;
            let sp = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 1.0,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.0,
            };
            let round = factory.CreateStrokeStyle(&sp, None)?;
            let dp = D2D1_STROKE_STYLE_PROPERTIES {
                dashStyle: D2D1_DASH_STYLE_CUSTOM,
                ..sp
            };
            let dashed = factory.CreateStrokeStyle(&dp, Some(&[2.0, 3.0]))?;

            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let f = Fmts::new(&dw)?;
            Ok(Self {
                factory,
                factory1,
                rt,
                gpu,
                placed: Cell::new((0, 0, 0, 0)),
                region: Cell::new((0, 0, 0, 0)),
                lost: Cell::new(false),
                br,
                round,
                dashed,
                f,
                dw,
                marquee: Cell::new(None),
                scrolling: Cell::new(false),
                px: (0, 0),
                scale: 1.0,
                ca: Cell::new(1.0),
                oy: Cell::new(0.0),
                fx_busy: Cell::new(false),
                stagger: Cell::new(None),
                steady: Cell::new(false),
                prev_live: Cell::new(None),
                jot_last: RefCell::new((None, Vec::new())),
                jot_ghosts: RefCell::new(Vec::new()),
                reduced: Cell::new(false),
                char_ws: RefCell::new(HashMap::new()),
                rolls: RefCell::new(HashMap::new()),
                tweens: RefCell::new(Default::default()),
                tip_now: Cell::new(None),
                more_open: RefCell::new(Vec::new()),
                tip: RefCell::new(("", 0.0)),
                ox: Cell::new(0.0),
                t: Cell::new(0.0),
                mouse: Cell::new(None),
                hits: RefCell::new(vec![]),
                art: RefCell::new(None),
                thumbs: RefCell::new(HashMap::new()),
                shelf_preview_bitmap: RefCell::new(None),
                art_gen: Cell::new(u32::MAX),
                grads: RefCell::new(Default::default()),
                wide: RefCell::new(Vec::new()),
                geom: RefCell::new(None),
                bg: RefCell::new(Default::default()),
                smooth: RefCell::new(HashMap::new()),
                morph: Cell::new(None),
                pressed: Cell::new(false),
                light: Cell::new(false),
                skin: Cell::new(crate::skin::Skin::Graphite),
                accent: Cell::new(BLUE),
                focus: Cell::new(None),
                focus_live: Cell::new(false),
                hero_right: Cell::new(0.0),
                pad_r: Cell::new(0.0),
            })
        }
    }

    /// Where the value `key` is this frame, easing to `target` (0..1 values; see
    /// `render/tween.rs`).
    pub(super) fn tw(&self, key: u64, target: f32, feel: crate::animation::Feel) -> f32 {
        self.tweens.borrow_mut().get(key, target, feel, 0.002)
    }

    /// A colour easing to `target`; with no target it keeps the colour it has (so something
    /// switching off fades out in its own colour) or, never drawn, `rest`.
    pub(super) fn tw_rgb(
        &self,
        tag: &str,
        id: u64,
        target: Option<[f32; 3]>,
        rest: [f32; 3],
    ) -> [f32; 3] {
        let k = |i: usize| tween::key(tag, (id, i));
        let mut out = rest;
        for (i, c) in out.iter_mut().enumerate() {
            let want = target
                .map(|t| t[i])
                .or_else(|| self.tweens.borrow().peek(k(i)))
                .unwrap_or(rest[i]);
            *c = self.tw(k(i), want, motion::QUICK);
        }
        out
    }

    /// A 0..1 value the user may be dragging: while `dragging` it is drawn exactly where it is,
    /// otherwise it eases to its new value (a wheel nudge, a seek, the player moving on).
    pub(super) fn tw_drag(&self, key: u64, target: f32, dragging: bool) -> f32 {
        if dragging {
            self.tweens
                .borrow_mut()
                .set(key, target, motion::GLIDE, 0.002);
            return target;
        }
        self.tw(key, target, motion::GLIDE)
    }

    /// `tw` for a position or a length in logical px.
    pub(super) fn tw_px(&self, key: u64, target: f32, feel: crate::animation::Feel) -> f32 {
        self.tweens.borrow_mut().get(key, target, feel, 0.05)
    }

    /// What is drawn next belongs to the scene's `i`-th group (0 = its first). While the scene
    /// fades in, later groups come in a little after the earlier ones and rise a few px into
    /// place, so a pane builds from the top instead of appearing as one block. Leaving panes
    /// follow the same curve in reverse. Settled panes skip this work.
    pub(super) fn group(&self, i: u8) {
        let Some((alpha, fit, dx, dy)) = self.stagger.get() else {
            return;
        };
        let (a, rise) = group_reveal(alpha, i);
        self.ca.set(a * fit);
        unsafe {
            self.rt.SetTransform(&mat(
                self.scale,
                self.ox.get() + dx,
                self.oy.get() + dy + rise,
            ))
        };
    }

    /// A list row keyed `key` that belongs at `y`: where to draw it and how opaque. It slides
    /// to a new place when the rows above it change; one that appears while its pane is
    /// already showing comes in from a little below and fades in. Rows there when the pane
    /// opens just are there.
    pub(super) fn row(&self, key: u64, y: f32) -> (f32, f32) {
        let (ky, ka) = (tween::key("row-y", key), tween::key("row-a", key));
        let new = self.tweens.borrow().peek(ky).is_none();
        if new && self.steady.get() && !self.reduced.get() {
            let mut tw = self.tweens.borrow_mut();
            tw.set(ky, y + 10.0, motion::GLIDE, 0.05);
            tw.set(ka, 0.0, motion::ENTER, 0.002);
        }
        let a = self.tw(ka, 1.0, motion::ENTER);
        (self.tw_px(ky, y, motion::GLIDE), a)
    }

    /// A value drawn with `tw` is still on its way: keep frames coming at the refresh rate.
    pub fn tweening(&self) -> bool {
        self.tweens.borrow().moving()
    }

    /// Forget every eased value: the next frame draws each at its target.
    #[cfg(test)]
    pub(super) fn reset_tweens(&self) {
        self.tweens.borrow_mut().clear();
        self.prev_live.set(None);
    }

    /// A hovered label is scrolling: keep frames coming until the pointer leaves it.
    pub fn wants_frames(&self) -> bool {
        self.scrolling.get()
    }

    /// True once the GPU device was lost (driver reset, adapter removed).
    pub fn lost(&self) -> bool {
        self.lost.get()
    }

    /// Recreate the GPU pipeline after a device loss. Everything made by the old device
    /// (brushes, bitmaps) is dropped and rebuilt on demand.
    pub fn rebuild_gpu(&mut self, hwnd: HWND) -> windows::core::Result<()> {
        // The old DirectComposition target must go before a new one can attach to the window.
        self.gpu = None;
        let g = Gpu::new(&self.factory1, hwnd, CANVAS_W as u32, CANVAS_H as u32)?;
        let rt: ID2D1RenderTarget = g.dc.cast()?;
        unsafe {
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.br = rt.CreateSolidColorBrush(&color(WHITE, 1.0), None)?;
        }
        self.rt = rt;
        self.gpu = Some(g);
        *self.grads.borrow_mut() = Default::default();
        *self.art.borrow_mut() = None;
        self.art_gen.set(u32::MAX);
        self.thumbs.borrow_mut().clear();
        *self.geom.borrow_mut() = None;
        self.drop_background();
        self.placed.set((0, 0, 0, 0));
        self.region.set((0, 0, 0, 0));
        self.lost.set(false);
        self.px = (0, 0);
        self.set_scale(self.scale);
        Ok(())
    }

    /// Size the swap chain for a new device scale.
    pub fn set_scale(&mut self, scale: f32) {
        let w = (CANVAS_W * scale).ceil() as i32;
        let h = (CANVAS_H * scale).ceil() as i32;
        if let Some(g) = &self.gpu {
            g.resize(w as u32, h as u32);
        }
        self.px = (w, h);
        self.scale = scale;
    }

    /// Bounding box of the pill + glow (or the whole hot zone while a drag is armed).
    /// `room` is extra width (each side, so the pill stays centred) for a bubble beside it.
    /// The box is also what eats clicks, so without a glow it hugs the pill: the thin line
    /// over a fullscreen video must not block the browser tabs around it.
    pub fn plan(&self, pw: f32, ph: f32, armed: bool, room: f32, glow: bool) -> Crop {
        let margin = if glow { 28.0 } else { 4.0 };
        let (mut w, mut h) = (pw + 2.0 * (margin + room), ph + margin);
        if armed {
            w = w.max(CANVAS_W);
            h = h.max(HOT_ZONE_H);
        }
        let w_px = ((w * self.scale).ceil() as i32).min(self.px.0);
        let h_px = ((h * self.scale).ceil() as i32).min(self.px.1);
        // The whole canvas is the surface; only the pill's box is visible and clickable.
        let x0 = (self.px.0 - w_px) / 2;
        Crop {
            w_px: self.px.0,
            h_px: self.px.1,
            w_log: self.px.0 as f32 / self.scale,
            clip: (x0, 0, x0 + w_px, h_px),
        }
    }

    /// Draw one frame into `hits`: the clickable regions it laid out. The caller's
    /// previous list is recycled as next frame's scratch, so steady state allocates nothing.
    pub fn draw(&mut self, fr: &Frame, crop: Crop, hits: &mut Vec<Hit>) {
        self.hits.borrow_mut().clear();
        self.mouse.set(fr.mouse);
        self.t.set(fr.anim.t as f32);
        self.pressed.set(fr.pressed);
        self.light.set(fr.light);
        self.skin.set(fr.model.skin);
        self.accent.set(fr.accent);
        self.focus.set(fr.focus);
        self.focus_live.set(false);
        self.scrolling.set(false);
        self.tweens
            .borrow_mut()
            .begin(fr.dt as f64, !fr.anim.reduce);
        self.reduced.set(fr.anim.reduce);
        self.sync_art(fr.model);
        self.sync_shelf_preview(fr.model);
        let (pw, ph) = (fr.anim.rect.w.pos as f32, fr.anim.rect.h.pos as f32);
        let ox = (crop.w_log - pw) / 2.0;
        self.ox.set(ox);
        unsafe {
            // Offscreen (snapshots), the target is already bound.
            if !self.gpu.as_ref().is_none_or(|g| g.begin()) {
                hits.clear();
                return;
            }
            self.rt.BeginDraw();
            self.rt.Clear(Some(&color(WHITE, 0.0)));
            self.rt.SetTransform(&mat(self.scale, 0.0, 0.0));
            if fr.armed {
                // The deref picks the ID2D1Brush upcast; plain `&` does not satisfy the bound.
                #[allow(clippy::borrow_deref_ref)]
                self.rt.FillRectangle(
                    &rect(0.0, 0.0, crop.w_log, HOT_ZONE_H),
                    &*self.solid(color([0.0; 3], 0.008)),
                );
            }
            self.rt.SetTransform(&mat(self.scale, ox, 0.0));
            self.scene(fr, pw, ph);
            let ended = self.rt.EndDraw(None, None);
            if let Some(g) = &self.gpu {
                g.end();
                if ended.is_err() {
                    // D2DERR_RECREATE_TARGET and friends: the device has to be rebuilt.
                    self.lost.set(true);
                }
            }
        }
        self.tweens.borrow_mut().end();
        {
            // A rolling number no longer drawn is forgotten with its spring.
            let tw = self.tweens.borrow();
            self.rolls.borrow_mut().retain(|k, _| tw.peek(*k).is_some());
        }
        std::mem::swap(hits, &mut *self.hits.borrow_mut());
    }

    /// Renderer for an ordinary window (the settings window), `w` x `h` device px.
    pub fn new_for_window(hwnd: HWND, w: u32, h: u32) -> windows::core::Result<Self> {
        let factory1: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let g = Gpu::new(&factory1, hwnd, w, h)?;
        let mut r = Self::build(factory1, g.dc.cast()?, Some(g))?;
        r.px = (w as i32, h as i32);
        Ok(r)
    }

    /// The settings window was resized or moved to a monitor with another scale.
    pub fn resize_window(&mut self, w: i32, h: i32, scale: f32) {
        if let Some(g) = &self.gpu {
            g.resize(w.max(1) as u32, h.max(1) as u32);
        }
        self.px = (w, h);
        self.scale = scale;
    }

    /// Draw the big settings window: a section list on the left (when there is room) and
    /// every setting in `settings_table` on the right, scrolled by `view.scroll`. Fills `hits`
    /// with where things are on screen.
    pub fn draw_settings_window(
        &mut self,
        cfg: &Config,
        view: &SettingsView<'_>,
        hits: &mut Vec<Hit>,
    ) -> SettingsOut {
        const COL: f32 = 624.0;
        const SIDE: f32 = 188.0;
        const ROW: f32 = 40.0;
        /// A sub-heading inside a card.
        const HEAD_H: f32 = 30.0;
        /// Right-hand column the reset button lives in, the same on every row.
        const RESET_GUT: f32 = 30.0;
        let (w, h) = (self.px.0 as f32 / self.scale, self.px.1 as f32 / self.scale);
        let side = if w >= 720.0 { SIDE } else { 0.0 };
        let cw = COL
            .min(w - side - if side > 0.0 { 48.0 } else { 24.0 })
            .max(280.0);
        let x0 = side + ((w - side - cw) / 2.0).max(0.0);
        self.hits.borrow_mut().clear();
        self.mouse.set(view.mouse);
        self.pressed.set(view.pressed);
        self.light.set(view.light);
        self.accent.set(view.accent);
        self.focus.set(None);
        self.focus_live.set(false);
        self.tweens.borrow_mut().begin(view.dt as f64, true);
        self.fx_busy.set(false);
        self.tip_now.set(None);
        let (fg, acc) = (self.fg(), view.accent);
        let bg = if view.light {
            [0.955, 0.955, 0.965]
        } else {
            [0.047, 0.047, 0.052]
        };
        let mut sections = settings_table(cfg);
        for row in sections.iter_mut().flat_map(|s| s.rows.iter_mut()) {
            if let Row::Hotkey(_, k, _, _, waiting) = row {
                *waiting = view.capture == Some(*k);
            }
        }
        let q = view.query.trim().to_lowercase();
        let changed_only = q == "changed settings" || q == "changed";
        let sounds = [
            (
                "Timer alarm",
                "timer.sound_file",
                cfg.timer.sound_file.as_str(),
            ),
            (
                "Agent requests",
                "agent.sound_file",
                cfg.agent.sound_file.as_str(),
            ),
            (
                "Terminal results",
                "notifications.task_sound_file",
                cfg.notifications.task_sound_file.as_str(),
            ),
        ];
        let show_sounds = q == "sound" || q == "sounds" || q == "notification sounds";
        let any_sound_controls =
            show_sounds || (changed_only && sounds.iter().any(|(_, _, path)| !path.is_empty()));
        let defaults: std::collections::HashMap<&str, (f32, Option<Action>)> =
            settings_table(&Config::default())
                .into_iter()
                .flat_map(|s| s.rows)
                .map(|r| (r.key(), (r.at(), r.set_action())))
                .collect();
        let differs = |row: &Row| {
            defaults
                .get(row.key())
                .is_some_and(|(at, _)| (at - row.at()).abs() > 0.004)
        };
        let show_backup = q.is_empty() || "backup export restore data shelf".contains(&q);
        let show_health = q.is_empty()
            || "general setup health terminal agents hooks pane packs diagnostics doctor"
                .contains(&q);
        let show_welcome = q.is_empty() || "replay welcome tour onboarding first run".contains(&q);
        let show_packs = view.packs.is_some_and(|packs| {
            q.is_empty()
                || PackBrowser::TERMS.contains(&q)
                || packs
                    .installed
                    .keys()
                    .any(|name| name.to_lowercase().contains(&q))
                || packs
                    .index
                    .as_ref()
                    .is_some_and(|index| index.iter().any(|e| PackBrowser::matches(e, &q)))
        });
        if !q.is_empty() {
            for s in &mut sections {
                if changed_only || !s.name.to_lowercase().contains(&q) {
                    let keep: Vec<bool> = s
                        .rows
                        .iter()
                        .zip(&s.groups)
                        .map(|(r, g)| {
                            if changed_only {
                                differs(r)
                            } else {
                                g.to_lowercase().contains(&q)
                                    || r.label().to_lowercase().contains(&q)
                                    || help(r.key()).to_lowercase().contains(&q)
                            }
                        })
                        .collect();
                    let mut k = keep.iter();
                    s.rows.retain(|_| *k.next().unwrap_or(&false));
                    let mut k = keep.iter();
                    s.groups.retain(|_| *k.next().unwrap_or(&false));
                }
            }
            sections.retain(|s| {
                !s.rows.is_empty()
                    || (s.name == "Panes" && show_packs)
                    || (s.name == "General" && (show_welcome || show_backup || show_health))
            });
        }
        let searching = !q.is_empty();
        let names: Vec<&str> = sections.iter().map(|s| s.name).collect();
        let mut tops: Vec<f32> = Vec::with_capacity(sections.len());
        // A narrow window with little width: the two buttons get a row of their own.
        let two_rows = side == 0.0 && cw < 380.0;
        let mut y = if side > 0.0 {
            30.0
        } else if two_rows {
            112.0
        } else {
            74.0
        };
        unsafe {
            if !self.gpu.as_ref().is_none_or(|g| g.begin()) {
                hits.clear();
                return SettingsOut::default();
            }
            self.rt.BeginDraw();
            self.rt.Clear(Some(&color(bg, 1.0)));

            // ---- content, scrolled
            self.rt.SetTransform(&mat(self.scale, x0, 0.0));
            self.ox.set(x0);
            self.oy.set(-view.scroll);
            self.rt.SetTransform(&mat(self.scale, x0, -view.scroll));
            if side == 0.0 {
                self.ca.set(1.0);
                self.text(
                    "Settings",
                    &self.f.big,
                    22.0,
                    20.0,
                    cw - 200.0,
                    34.0,
                    self.cc(fg, 1.0),
                );
                if two_rows {
                    self.manual_button(22.0, 64.0, 100.0);
                    self.open_button(130.0, 64.0, 132.0);
                } else {
                    self.manual_button(cw - 22.0 - 132.0 - 8.0 - 84.0, 24.0, 84.0);
                    self.open_button(cw - 22.0 - 132.0, 24.0, 132.0);
                }
            }
            self.ca.set(1.0);
            let filter_width = if cw >= 360.0 { 126.0 } else { 0.0 };
            self.search_field(
                view.query,
                0.0,
                y,
                cw - filter_width - if filter_width > 0.0 { 10.0 } else { 0.0 },
            );
            if filter_width > 0.0 {
                self.window_button(
                    if changed_only {
                        "All settings"
                    } else {
                        "Changed settings"
                    },
                    if changed_only {
                        Action::ClearSearch
                    } else {
                        Action::SearchSettings("changed settings".into())
                    },
                    "settings-changed-filter",
                    cw - filter_width,
                    y + 2.0,
                    filter_width,
                );
            }
            y += 54.0;
            for (label, key, path) in sounds {
                if !show_sounds && !(changed_only && !path.is_empty()) {
                    continue;
                }
                let name = if path.is_empty() {
                    if key == "notifications.task_sound_file" {
                        "Silent by default"
                    } else {
                        "Default"
                    }
                } else if path.eq_ignore_ascii_case("silent") {
                    "Silent"
                } else {
                    std::path::Path::new(path)
                        .file_name()
                        .and_then(|x| x.to_str())
                        .unwrap_or("Custom WAV")
                };
                self.text(
                    label,
                    &self.f.body,
                    16.0,
                    y,
                    cw - 32.0,
                    24.0,
                    self.cc(fg, 1.0),
                );
                self.text(
                    name,
                    &self.f.small,
                    16.0,
                    y + 23.0,
                    cw - 32.0,
                    18.0,
                    self.cc(fg, 0.7),
                );
                y += 44.0;
                let width = (cw - 56.0) / 4.0;
                for (i, (text, action)) in [
                    ("Choose WAV", Action::PickNotificationSound(key)),
                    ("Preview", Action::PreviewNotificationSound(key)),
                    ("Silent", Action::Set(key, Val::S("silent"))),
                    ("Reset", Action::Set(key, Val::S(""))),
                ]
                .into_iter()
                .enumerate()
                {
                    self.window_button(
                        text,
                        action,
                        &format!("sound:{key}:{i}"),
                        16.0 + i as f32 * (width + 8.0),
                        y,
                        width,
                    );
                }
                y += 42.0;
            }
            if view.unsaved {
                self.window_button(
                    "Setting could not be saved · Retry",
                    Action::RetrySettings,
                    "h:retry",
                    0.0,
                    y,
                    cw.min(275.0),
                );
                y += 46.0;
            }
            if sections.is_empty() && !any_sound_controls {
                self.text(
                    if changed_only {
                        "No changed settings"
                    } else {
                        "No setting matches"
                    },
                    &self.f.body,
                    0.0,
                    y + 10.0,
                    cw,
                    24.0,
                    self.cc(GRAY, 0.9),
                );
                y += 60.0;
            }
            for (i, sec) in sections.into_iter().enumerate() {
                // Each card eases in, one after the other, when the window opens.
                let p = (view.open * 1.7 - i as f32 * 0.12).clamp(0.0, 1.0);
                let p = 1.0 - (1.0 - p).powi(3);
                self.ca.set(p);
                let lift = (1.0 - p) * 14.0;
                tops.push(y);
                self.text(
                    sec.name,
                    &self.f.big,
                    4.0,
                    y + lift,
                    cw - 8.0,
                    24.0,
                    self.cc(fg, 0.97),
                );
                y += 34.0;
                if sec.name == "Look and feel" && !searching {
                    self.settings_preview(cfg, y + lift, cw);
                    y += 92.0;
                }
                let top = y + lift;
                // What the card shows: its rows (the rare ones only when unfolded or searched
                // for), a small heading above each group, and the fold line last.
                enum Item<'row> {
                    Head(&'static str),
                    Row(Row),
                    More(usize, bool, bool),
                    Packs,
                    ReplayWelcome,
                    HealthButton,
                    HealthLine(&'row crate::cli::doctor::Line),
                    Backup(&'static str, Option<bool>),
                }
                let name = sec.name;
                let open = searching || self.more_open.borrow().contains(&name);
                let rare = sec.rows.iter().filter(|r| is_rare(r.key())).count();
                let changed = sec.rows.iter().any(|r| is_rare(r.key()) && differs(r));
                let mut items: Vec<Item> = Vec::new();
                if name == "General" && show_health {
                    items.push(Item::HealthButton);
                    if let Some(lines) = view.health {
                        items.extend(lines.iter().map(Item::HealthLine));
                    }
                }
                let mut last = "";
                for (row, g) in sec.rows.into_iter().zip(sec.groups) {
                    if is_rare(row.key()) && !open {
                        continue;
                    }
                    if !g.is_empty() && g != last {
                        items.push(Item::Head(g));
                    }
                    last = g;
                    items.push(Item::Row(row));
                }
                if rare > 0 && !searching {
                    items.push(Item::More(rare, open, changed));
                }
                if name == "General" && show_backup && open {
                    items.push(Item::Head("Backup and restore"));
                    items.push(Item::Backup("Export backup", Some(false)));
                    items.push(Item::Backup("Export with Shelf files", Some(true)));
                    items.push(Item::Backup("Restore backup…", None));
                }
                if name == "General" && show_welcome && open {
                    items.push(Item::ReplayWelcome);
                }
                if name == "Panes" && show_packs {
                    items.push(Item::Head("Pane packs"));
                    items.push(Item::Packs);
                }
                let pack_rows = view
                    .packs
                    .filter(|_| name == "Panes" && show_packs)
                    .map(|packs| self.pack_rows(packs, &q, cw));
                let height = |it: &Item<'_>| match it {
                    Item::HealthLine(line) => {
                        let width = cw - 44.0;
                        24.0 + self.wrapped_h(&line.what, width)
                            + line
                                .fix
                                .as_ref()
                                .map_or(0.0, |fix| 4.0 + self.wrapped_h(fix, width))
                    }
                    Item::Head(_) => HEAD_H,
                    Item::Packs => pack_rows
                        .as_ref()
                        .map_or(0.0, |rows| rows.iter().map(|row| row.height).sum()),
                    _ => ROW,
                };
                let ch = items.iter().map(height).sum::<f32>() + 8.0;
                self.fill_rr(
                    0.0,
                    top,
                    cw,
                    ch,
                    14.0,
                    if view.light {
                        self.cc([1.0; 3], 0.95)
                    } else {
                        self.cc(fg, 0.055)
                    },
                );
                self.stroke_rr(
                    0.5,
                    top + 0.5,
                    cw - 1.0,
                    ch - 1.0,
                    14.0,
                    self.cc(fg, 0.07),
                    1.0,
                    false,
                );
                let mut ry = top + 4.0;
                for (k, item) in items.into_iter().enumerate() {
                    if k > 0 {
                        self.line((22.0, ry), (cw - 22.0, ry), self.cc(fg, 0.05), 1.0);
                    }
                    let h = height(&item);
                    match item {
                        Item::HealthButton => {
                            if view.health_busy {
                                self.text(
                                    "Checking setup…",
                                    &self.f.body,
                                    22.0,
                                    ry,
                                    cw - 44.0,
                                    h,
                                    self.cc(fg, 0.85),
                                );
                            } else {
                                let label = if view.health.is_some() {
                                    "Recheck setup health"
                                } else {
                                    "Setup health"
                                };
                                self.window_button(
                                    label,
                                    Action::SetupHealth,
                                    "setup-health",
                                    22.0,
                                    ry + 5.0,
                                    182.0,
                                );
                            }
                        }
                        Item::HealthLine(line) => {
                            use crate::cli::doctor::Level;
                            let (status, color) = match line.level {
                                Level::Ok => ("Ready", GREEN),
                                Level::Warn => ("Check", AMBER),
                                Level::Fail => ("Needs attention", RED),
                            };
                            self.text(
                                status,
                                &self.f.small_l,
                                22.0,
                                ry + 2.0,
                                cw - 44.0,
                                16.0,
                                self.cc(color, 1.0),
                            );
                            let width = cw - 44.0;
                            let detail_h = self.wrapped_h(&line.what, width);
                            self.text(
                                &line.what,
                                &self.f.wrap,
                                22.0,
                                ry + 18.0,
                                width,
                                detail_h + 2.0,
                                self.cc(fg, 0.95),
                            );
                            if let Some(fix) = &line.fix {
                                self.text(
                                    fix,
                                    &self.f.wrap,
                                    22.0,
                                    ry + 22.0 + detail_h,
                                    width,
                                    self.wrapped_h(fix, width) + 2.0,
                                    self.cc(fg, 0.72),
                                );
                            }
                        }
                        Item::Backup(label, mode) => self.window_button(
                            label,
                            Action::BackupChoose(mode),
                            label,
                            22.0,
                            ry + 5.0,
                            196.0,
                        ),
                        Item::ReplayWelcome => self.window_button(
                            "Replay welcome tour",
                            Action::ReplayWelcome,
                            "h:replay",
                            22.0,
                            ry + 5.0,
                            182.0,
                        ),
                        Item::Head(g) => {
                            self.text(
                                g,
                                &self.f.small,
                                22.0,
                                ry + 7.0,
                                cw - 44.0,
                                18.0,
                                self.cc(GRAY, 0.9),
                            );
                        }
                        Item::Row(row) => {
                            let reset = defaults
                                .get(row.key())
                                .filter(|(at, _)| (at - row.at()).abs() > 0.004)
                                .and_then(|(_, a)| a.clone());
                            self.setting_row(row, reset, ry + (h - 30.0) / 2.0, cw, RESET_GUT);
                        }
                        Item::Packs => {
                            if let Some(rows) = &pack_rows {
                                self.draw_pack_rows(rows, ry, cw);
                            }
                        }
                        Item::More(n, open, changed) => {
                            let hov = self.hit(0.0, ry, cw, ROW, Action::ToggleMore(name));
                            let hh = self.ease(&format!("more:{name}"), hov as u8 as f32);
                            if hh > 0.01 {
                                self.fill_rr(
                                    6.0,
                                    ry + 2.0,
                                    cw - 12.0,
                                    ROW - 4.0,
                                    10.0,
                                    self.cc(fg, 0.05 * hh),
                                );
                            }
                            let mut x = 22.0;
                            if changed {
                                // A value in here differs from its default: don't hide that.
                                self.fill_rr(
                                    x,
                                    ry + ROW / 2.0 - 3.0,
                                    6.0,
                                    6.0,
                                    3.0,
                                    self.cc(acc, 0.95),
                                );
                                x += 14.0;
                            }
                            let label = if open {
                                "Show fewer settings".to_string()
                            } else if name == "General" {
                                "More settings, backups and welcome tour".to_string()
                            } else {
                                format!("Show {n} more settings")
                            };
                            self.text(
                                &label,
                                &self.f.body,
                                x,
                                ry,
                                cw - x - 22.0,
                                ROW,
                                self.cc(acc, 0.9),
                            );
                        }
                    }
                    ry += h;
                }
                y += ch + 22.0;
            }
            self.ca.set(1.0);
            self.text(
                concat!(
                    "Hytte ",
                    env!("CARGO_PKG_VERSION"),
                    "  ·  lists and folders live in config.toml"
                ),
                &self.f.small_c,
                0.0,
                y - 6.0,
                cw,
                18.0,
                self.cc(GRAY, 0.75),
            );
            y += 40.0;
            let viewport = h;
            let max = (y - viewport).max(0.0);
            // A slim scroll bar, seen while it is being used or pointed at.
            if max > 0.0 {
                self.rt.SetTransform(&mat(self.scale, 0.0, 0.0));
                self.ox.set(0.0);
                self.oy.set(0.0);
                let lit = self.ease("sb", view.scrolling as u8 as f32);
                if lit > 0.01 {
                    let th = (viewport * viewport / y).max(36.0);
                    let ty = 4.0 + (view.scroll / max) * (viewport - th - 8.0);
                    self.fill_rr(w - 9.0, ty, 4.0, th, 2.0, self.cc(fg, 0.28 * lit));
                }
            }

            // ---- section list, fixed
            if side > 0.0 {
                self.rt.SetTransform(&mat(self.scale, 0.0, 0.0));
                self.ox.set(0.0);
                self.oy.set(0.0);
                self.ca.set(1.0);
                self.fill_rr(0.0, 0.0, side, h, 0.0, self.cc(fg, 0.03));
                self.line((side, 0.0), (side, h), self.cc(fg, 0.06), 1.0);
                self.text(
                    "Settings",
                    &self.f.big,
                    24.0,
                    22.0,
                    side - 40.0,
                    30.0,
                    self.cc(fg, 1.0),
                );
                let active = tops
                    .iter()
                    .rposition(|t| *t <= view.scroll + 70.0)
                    .unwrap_or(0);
                let at = self.ease("nav", active as f32);
                let ny = 74.0;
                self.fill_rr(
                    12.0,
                    ny + at * 36.0,
                    side - 24.0,
                    32.0,
                    10.0,
                    self.cc(acc, if names.is_empty() { 0.0 } else { 0.16 }),
                );
                for (i, name) in names.iter().enumerate() {
                    let top = ny + i as f32 * 36.0;
                    let hov = self.hit(12.0, top, side - 24.0, 32.0, Action::Jump(i));
                    let hh = self.ease(&format!("nh:{i}"), (hov && i != active) as u8 as f32);
                    if hh > 0.01 {
                        self.fill_rr(12.0, top, side - 24.0, 32.0, 10.0, self.cc(fg, 0.06 * hh));
                    }
                    let a = if i == active { 1.0 } else { 0.62 + 0.3 * hh };
                    let icon = match *name {
                        "Look and feel" => '\u{E790}',
                        "Home and focus" => '\u{E80F}',
                        "Hotkeys" => '\u{E765}',
                        "Panes" => '\u{ECA5}',
                        "Alerts and reminders" => '\u{EA8F}',
                        _ => '\u{E713}',
                    };
                    self.glyph_s(
                        icon,
                        30.0,
                        top + 16.0,
                        self.cc(if i == active { acc } else { fg }, a),
                    );
                    self.text(
                        name,
                        &self.f.body,
                        46.0,
                        top,
                        side - 60.0,
                        32.0,
                        self.cc(fg, a),
                    );
                }
                self.manual_button(12.0, h - 122.0, side - 24.0);
                self.open_button(12.0, h - 84.0, side - 24.0);
                self.text(
                    concat!("Hytte ", env!("CARGO_PKG_VERSION")),
                    &self.f.small_c,
                    0.0,
                    h - 42.0,
                    side,
                    18.0,
                    self.cc(GRAY, 0.75),
                );
            }
            // ---- the note for the setting under the pointer, after a short rest on it
            let pointed = self.tip_now.take().map(|(k, _)| k).unwrap_or("");
            {
                let mut t = self.tip.borrow_mut();
                if t.0 != pointed {
                    *t = (pointed, 0.0);
                } else if !pointed.is_empty() {
                    t.1 += view.dt;
                }
                if !pointed.is_empty() && t.1 < 0.6 {
                    self.fx_busy.set(true);
                }
                if let (false, true, Some((mx, my))) = (pointed.is_empty(), t.1 >= 0.6, view.mouse)
                {
                    let text = if pointed == "reset" {
                        "Put this setting back to its default."
                    } else {
                        help(pointed)
                    };
                    let a = ((t.1 - 0.6) * 7.0).min(1.0);
                    if a < 1.0 {
                        self.fx_busy.set(true);
                    }
                    self.rt.SetTransform(&mat(self.scale, 0.0, 0.0));
                    self.ox.set(0.0);
                    self.oy.set(0.0);
                    self.ca.set(a);
                    let tw = 290.0f32.min(w - 24.0);
                    let lines = (text.chars().count() as f32 * 6.4 / (tw - 24.0))
                        .ceil()
                        .max(1.0);
                    let th = lines * 17.0 + 18.0;
                    let tx = (mx + 12.0).min(w - tw - 12.0).max(12.0);
                    let ty = if my + 22.0 + th > h {
                        my - th - 10.0
                    } else {
                        my + 22.0
                    };
                    self.fill_rr(tx, ty, tw, th, 12.0, color(mix3(bg, fg, 0.16), a));
                    self.stroke_rr(
                        tx + 0.5,
                        ty + 0.5,
                        tw - 1.0,
                        th - 1.0,
                        12.0,
                        self.cc(fg, 0.12),
                        1.0,
                        false,
                    );
                    self.text(
                        text,
                        &self.f.wrap,
                        tx + 12.0,
                        ty + 9.0,
                        tw - 24.0,
                        th - 12.0,
                        self.cc(fg, 0.95),
                    );
                }
            }
            // ---- a note over the bottom of the page
            if let Some((text, a)) = view.toast {
                self.rt.SetTransform(&mat(self.scale, 0.0, 0.0));
                self.ox.set(0.0);
                self.oy.set(0.0);
                self.ca.set(a);
                let (tx, tw, th) = (side + 24.0, w - side - 48.0, 78.0);
                let ty = h - th - 24.0 + (1.0 - a) * 10.0;
                self.fill_rr(tx, ty, tw, th, 14.0, color(mix3(bg, fg, 0.12), a));
                self.fill_rr(tx, ty + 12.0, 3.0, th - 24.0, 1.5, self.cc(acc, 0.95));
                self.text(
                    text,
                    &self.f.wrap,
                    tx + 20.0,
                    ty + 10.0,
                    tw - 40.0,
                    th - 20.0,
                    self.cc(fg, 0.95),
                );
            }
            let ended = self.rt.EndDraw(None, None);
            if let Some(g) = &self.gpu {
                g.end();
                if ended.is_err() || !g.present(1.0) {
                    self.lost.set(true);
                }
            }
        }
        self.oy.set(0.0);
        let mut tw = self.tweens.borrow_mut();
        tw.end();
        std::mem::swap(hits, &mut *self.hits.borrow_mut());
        SettingsOut {
            content: y,
            tops,
            busy: self.fx_busy.get() || tw.moving(),
        }
    }

    /// Fold or unfold one settings card's "More settings" rows.
    pub fn toggle_more(&self, card: &'static str) {
        let mut v = self.more_open.borrow_mut();
        if let Some(i) = v.iter().position(|c| *c == card) {
            v.remove(i);
        } else {
            v.push(card);
        }
    }

    /// The "Open config.toml" button of the settings window.
    fn open_button(&self, x: f32, y: f32, w: f32) {
        self.window_button("Open config.toml", Action::OpenConfig, "h:open", x, y, w);
    }

    /// The "Manual" button, above (or beside) "Open config.toml".
    fn manual_button(&self, x: f32, y: f32, w: f32) {
        self.window_button("Manual", Action::OpenManual, "h:manual", x, y, w);
    }

    fn window_button(&self, label: &str, action: Action, key: &str, x: f32, y: f32, w: f32) {
        let fg = self.fg();
        let hov = self.hit(x, y, w, 30.0, action);
        let h = self.ease(key, hov as u8 as f32);
        self.fill_rr(x, y, w, 30.0, 9.0, self.cc(fg, 0.055 + 0.065 * h));
        self.text(label, &self.f.btn, x, y, w, 30.0, self.cc(fg, 0.9));
    }

    /// Show the frame with the window at screen position (x, y).
    /// `heading` is the clip the pill is animating towards (equal to `crop.clip` once settled).
    pub fn present(
        &self,
        hwnd: HWND,
        crop: Crop,
        x: i32,
        y: i32,
        alpha: u8,
        heading: (i32, i32, i32, i32),
    ) {
        let Some(g) = &self.gpu else { return };
        unsafe {
            let want = (x, y, crop.w_px, crop.h_px);
            if self.placed.get() != want {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    x,
                    y,
                    crop.w_px,
                    crop.h_px,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                self.placed.set(want);
            }
            // A region change is a window-manager round trip, so don't chase every frame
            // of a resize: grow straight to where the pill is heading, keep that while it
            // moves, and trim to the exact box once it settles.
            let cur = self.region.get();
            let want = if heading == crop.clip {
                crop.clip
            } else {
                let need = union_rect(crop.clip, heading);
                if cur.2 > cur.0 && contains_rect(cur, need) {
                    cur
                } else if cur.2 > cur.0 {
                    union_rect(cur, need)
                } else {
                    need
                }
            };
            if cur != want {
                // The system owns the region once it is set.
                SetWindowRgn(
                    hwnd,
                    Some(CreateRectRgn(want.0, want.1, want.2, want.3)),
                    false,
                );
                self.region.set(want);
            }
        }
        if !g.present(alpha as f32 / 255.0) {
            self.lost.set(true);
        }
    }

    // -------------------------------------------------------------- album art

    /// Shelf item ids that still need a thumbnail (and forget stale ones).
    pub fn missing_thumbs(&self, m: &Model) -> Vec<u64> {
        let mut t = self.thumbs.borrow_mut();
        t.retain(|id, _| m.shelf.iter().any(|i| i.id == *id));
        m.shelf_page()
            .1
            .iter()
            .filter(|i| !t.contains_key(&i.id))
            .map(|i| i.id)
            .collect()
    }

    pub fn set_thumb(&self, id: u64, a: &crate::ui_state::ArtBitmap) {
        if let Some(b) = self.upload(a) {
            self.thumbs.borrow_mut().insert(id, b);
        }
    }

    fn sync_shelf_preview(&self, m: &Model) {
        let image = m
            .shelf_preview_item()
            .and_then(|(preview, _)| preview.image.as_ref())
            .and_then(|result| result.as_ref().ok());
        self.cache_shelf_image(image);
    }

    fn cache_shelf_image(
        &self,
        image: Option<&std::sync::Arc<crate::ui_state::ShelfPreviewImage>>,
    ) {
        let mut cache = self.shelf_preview_bitmap.borrow_mut();
        match image {
            Some(image)
                if !cache
                    .as_ref()
                    .is_some_and(|(old, _)| std::sync::Arc::ptr_eq(old, image)) =>
            {
                *cache = Some((image.clone(), self.upload(&image.bitmap)));
            }
            None => *cache = None,
            _ => {}
        }
    }

    fn sync_art(&self, m: &Model) {
        if self.art_gen.get() == m.art_gen {
            return;
        }
        self.art_gen.set(m.art_gen);
        *self.art.borrow_mut() = m.art.as_ref().and_then(|a| self.upload(a));
        if m.art.is_some() && !self.reduced.get() {
            let key = tween::key("media-cover", m.art_gen);
            self.tweens.borrow_mut().set(key, 0.0, motion::ENTER, 0.002);
        }
    }

    fn upload(&self, a: &crate::ui_state::ArtBitmap) -> Option<ID2D1Bitmap> {
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let size = D2D_SIZE_U {
            width: a.w,
            height: a.h,
        };
        unsafe {
            self.rt
                .CreateBitmap(size, Some(a.bgra.as_ptr() as *const _), a.w * 4, &props)
                .ok()
        }
    }
}

impl Fmts {
    fn new(dw: &IDWriteFactory) -> windows::core::Result<Self> {
        unsafe {
            let mk = |face: PCWSTR,
                      size: f32,
                      weight: DWRITE_FONT_WEIGHT|
             -> windows::core::Result<IDWriteTextFormat> {
                let f = dw.CreateTextFormat(
                    face,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-us"),
                )?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                if let Ok(sign) = dw.CreateEllipsisTrimmingSign(&f) {
                    f.SetTrimming(&trim, &sign)?;
                }
                Ok(f)
            };
            // Five sizes: caption 10.5 (in Segoe UI Variable's cut drawn for small text), body
            // 12, title 13, heading 15 and display 27. Mono stays a touch smaller, as code.
            let ui = w!("Segoe UI Variable Text");
            let cap = w!("Segoe UI Variable Small");
            let title = mk(ui, 13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            let body = mk(ui, 12.0, DWRITE_FONT_WEIGHT_NORMAL)?;
            let small = mk(cap, 10.5, DWRITE_FONT_WEIGHT_NORMAL)?;
            let small_r = mk(cap, 10.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            small_r.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            let small_l = mk(cap, 10.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            let mono = mk(w!("Cascadia Mono"), 10.0, DWRITE_FONT_WEIGHT_NORMAL)?;
            let big = mk(ui, 15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            let btn = mk(cap, 10.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            btn.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let center = mk(ui, 12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            center.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let wrap = mk(ui, 12.0, DWRITE_FONT_WEIGHT_NORMAL)?;
            wrap.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            wrap.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            let big_c = mk(ui, 15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            big_c.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let lyric = mk(ui, 15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            lyric.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            lyric.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            let small_c = mk(cap, 10.5, DWRITE_FONT_WEIGHT_NORMAL)?;
            small_c.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            // Windows 11 ships Segoe Fluent Icons; the glyphs used here are also in its
            // predecessor, Segoe MDL2 Assets, which the font fallback covers on older builds.
            let icon = mk(w!("Segoe Fluent Icons"), 16.0, DWRITE_FONT_WEIGHT_NORMAL)?;
            icon.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let icon_l = mk(w!("Segoe Fluent Icons"), 20.0, DWRITE_FONT_WEIGHT_NORMAL)?;
            icon_l.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let icon_s = mk(w!("Segoe Fluent Icons"), 12.5, DWRITE_FONT_WEIGHT_NORMAL)?;
            icon_s.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let hero = mk(
                w!("Segoe UI Variable Display"),
                27.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
            )?;
            Ok(Self {
                title,
                body,
                small,
                small_r,
                small_l,
                mono,
                big,
                btn,
                wrap,
                center,
                big_c,
                lyric,
                small_c,
                icon,
                icon_l,
                icon_s,
                hero,
            })
        }
    }
}

#[cfg(test)]
mod film;
#[cfg(test)]
mod snap;
/// Offscreen pictures of the expanded scenes, for eyeballing UI changes without running the
/// pill: `HYTTE_SNAP_DIR=<dir> cargo test snapshots -- --ignored` writes one BMP per scene,
/// composited over a dark wallpaper grey.
mod tokens;
mod tween;
use tokens::*;
