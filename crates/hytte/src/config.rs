//! Single TOML settings file in %APPDATA%\Hytte.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const DEFAULT_SEARCH_HOTKEY: &str = "Win+Shift+Q";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub autostart: bool,
    /// Put the folder holding `hytte.exe` on the user's PATH at startup.
    pub add_to_path: bool,
    /// Which monitor the pill hangs from: "primary", "active" (the foreground window's),
    /// "cursor" (under the pointer; re-checked when the foreground window changes) or a number
    /// ("1", "2", ...: the monitors from left to right). "Next monitor" sets the number.
    pub monitor: String,
    /// Tint the media glow with the album art's dominant colour.
    pub adaptive_glow: bool,
    pub compact_music_indicator: bool,
    pub compact_minimal: bool,
    pub idle_width: u32,
    /// The coloured glow around the pill. Off by default.
    pub glow: bool,
    /// How strong the border glow is while `glow` is on: 1.0 is the original look, 0 is none.
    pub glow_strength: f32,
    /// How opaque the pill's body is, 0.4..1.0 (text and icons stay solid).
    pub pill_opacity: f32,
    /// How long the pointer must rest on the pill (or sentinel) before it opens, in ms. 0 = at once.
    pub hover_delay_ms: u32,
    /// How long the pill stays open after the pointer leaves it, in ms.
    pub collapse_delay_ms: u32,
    /// "hover" opens the pill when the pointer rests on it; "click" waits for a click.
    pub open_on: String,
    /// Size of the pill, 0.7..1.6 (1.0 = as designed).
    pub pill_scale: f32,
    /// Opacity of the idle pill (nothing to show) until it is pointed at, 0.2..1.0, or 0 to follow the open pill.
    pub idle_opacity: f32,
    /// "calm", "normal" or "snappy": how fast the pill moves.
    pub animation: String,
    /// The panel the pill opens on: "last" (the one you left), "auto" (what is happening,
    /// else the quick controls) or "home".
    pub start_panel: String,
    /// Show a pin in the open pill: click it and the pill stays open until you click it again.
    pub pin_button: bool,
    /// With `start_panel = "last"`, also remember that panel across restarts.
    pub remember_panel: bool,
    /// Sounds stay silent in this window, "HH:MM-HH:MM" (may wrap midnight). Empty = never.
    pub quiet_hours: String,
    /// Task rows the list shows before it scrolls (2..8).
    pub task_rows: usize,
    /// Global hotkey that opens the pill for keyboard use, e.g. "Win+Alt+N". Empty = off.
    pub hotkey: String,
    /// Global hotkey that sends the pill to the next monitor, e.g. "Win+Alt+M". Empty = off.
    pub monitor_hotkey: String,
    /// "dark" (default), "light", or "auto" (follow the Windows app theme).
    pub theme: String,
    pub after_focus: String,
    pub profile: String,
    pub work_left: String,
    pub work_middle: String,
    pub work_right: String,
    pub gaming_left: String,
    pub gaming_middle: String,
    pub gaming_right: String,
    pub home_left: String,
    pub home_middle: String,
    pub home_right: String,

    /// Over a maximised window or a fullscreen video: "line" (shrink to a hairline), "hide",
    /// or "off" (stay as usual). Games always hide it completely.
    pub fullscreen: String,
    pub output_folder: Option<String>,
    pub allow_list: Vec<String>,
    pub deny_list: Vec<String>,
    /// Seconds the pill opens to show a finished or failed task (0 = don't open).
    pub finish_peek_secs: u64,
    /// Keep the pill out of screenshots, recordings and screen share.
    pub hide_from_capture: bool,
    /// Check the signed update feed once a day.
    pub check_updates: bool,
    /// Install verified updates when the app and Windows session are idle.
    pub auto_install_updates: bool,
    /// Global hotkey that opens Notes with the cursor ready, e.g. "Win+Alt+J". Empty = off.
    pub note_hotkey: String,
    pub search_hotkey: String,
    /// Global hotkey that opens Search ready to capture a note. Empty = off.
    pub capture_hotkey: String,
    /// Colour theme of the pill body: "graphite", "aurora", "ember", "moss", "dusk" or "accent".
    pub skin: String,
}

/// Modifier bits as `RegisterHotKey` wants them.
pub const MOD_ALT: u32 = 1;
pub const MOD_CONTROL: u32 = 2;
pub const MOD_SHIFT: u32 = 4;
pub const MOD_WIN: u32 = 8;

/// Parse a hotkey such as "Win+Alt+N" or "ctrl+shift+F9" into (modifiers, virtual key).
/// Needs at least one modifier and exactly one key (a letter, a digit or F1-F24), so a
/// typo can't claim a bare key system-wide.
/// Whether `now_min` (minutes since midnight) falls in a "HH:MM-HH:MM" window, which may wrap
/// past midnight. Empty or malformed means no quiet hours.
pub fn in_quiet_hours(spec: &str, now_min: u32) -> bool {
    let clock = |s: &str| {
        let (h, m) = s.trim().split_once(':')?;
        let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    };
    let Some((from, to)) = spec.split_once('-') else {
        return false;
    };
    let (Some(from), Some(to)) = (clock(from), clock(to)) else {
        return false;
    };
    if from <= to {
        (from..to).contains(&now_min)
    } else {
        now_min >= from || now_min < to
    }
}

/// The hotkeys Windows refused because another app has them, as bits by setting (see
/// [`HOTKEY_KEYS`]). Set where they are registered, read by the settings window.
pub static HOTKEYS_TAKEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The hotkey settings, in the order of their bits in [`HOTKEYS_TAKEN`].
pub const HOTKEY_KEYS: [&str; 6] = [
    "general.hotkey",
    "general.monitor_hotkey",
    "general.note_hotkey",
    "ai.hotkey",
    "general.search_hotkey",
    "general.capture_hotkey",
];

/// Whether Windows refused the hotkey in setting `key`.
pub fn hotkey_taken(key: &str) -> bool {
    HOTKEY_KEYS
        .iter()
        .position(|k| *k == key)
        .is_some_and(|i| HOTKEYS_TAKEN.load(std::sync::atomic::Ordering::Relaxed) & (1 << i) != 0)
}

/// A chord as `parse_hotkey` reads it, from modifier bits and a virtual key: "Win+Alt+J".
/// None for keys a hotkey can't use (only letters, digits and F1 to F24) or no modifier.
pub fn hotkey_text(mods: u32, vk: u32) -> Option<String> {
    let key = match vk {
        0x41..=0x5A | 0x30..=0x39 => char::from_u32(vk)?.to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        _ => return None,
    };
    let names = [
        (MOD_WIN, "Win"),
        (MOD_CONTROL, "Ctrl"),
        (MOD_ALT, "Alt"),
        (MOD_SHIFT, "Shift"),
    ];
    let mut parts: Vec<&str> = names
        .iter()
        .filter(|(m, _)| mods & m != 0)
        .map(|(_, n)| *n)
        .collect();
    if parts.is_empty() {
        return None;
    }
    parts.push(&key);
    Some(parts.join("+"))
}

pub fn parse_hotkey(s: &str) -> Option<(u32, u32)> {
    let (mut mods, mut key) = (0u32, None);
    for part in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        let p = part.to_ascii_lowercase();
        match p.as_str() {
            "alt" => mods |= MOD_ALT,
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "shift" => mods |= MOD_SHIFT,
            "win" | "windows" | "super" => mods |= MOD_WIN,
            _ => {
                let vk = match p.as_bytes() {
                    [c @ b'a'..=b'z'] => Some(c.to_ascii_uppercase() as u32),
                    [c @ b'0'..=b'9'] => Some(*c as u32),
                    [b'f', rest @ ..] => std::str::from_utf8(rest)
                        .ok()
                        .and_then(|n| n.parse::<u32>().ok())
                        .filter(|n| (1..=24).contains(n))
                        .map(|n| 0x70 + n - 1),
                    _ => None,
                };
                if key.replace(vk?).is_some() {
                    return None;
                }
            }
        }
    }
    (mods != 0).then_some(())?;
    Some((mods, key?))
}

impl General {
    pub fn body_opacity(&self, idle: bool) -> f32 {
        if idle && self.idle_opacity != 0.0 {
            self.idle_opacity.clamp(0.2, 1.0)
        } else {
            self.pill_opacity.clamp(0.4, 1.0)
        }
    }

    /// What the border glow is multiplied by: `glow_strength` while `glow` is on, else 0.
    pub fn glow_gain(&self) -> f32 {
        if self.glow {
            self.glow_strength.clamp(0.0, 3.0)
        } else {
            0.0
        }
    }
}

impl Default for General {
    fn default() -> Self {
        Self {
            autostart: true,
            add_to_path: true,
            monitor: "primary".into(),
            adaptive_glow: true,
            compact_music_indicator: false,
            compact_minimal: false,
            idle_width: 96,
            glow: false,
            // 70 % of the settings slider (`render::GLOW_MAX`).
            glow_strength: 1.75,
            pill_opacity: 0.95,
            hover_delay_ms: 200,
            collapse_delay_ms: 100,
            open_on: "hover".into(),
            pill_scale: 1.0,
            idle_opacity: 0.0,
            animation: "normal".into(),
            start_panel: "last".into(),
            pin_button: true,
            remember_panel: false,
            quiet_hours: String::new(),
            task_rows: 4,
            hotkey: String::new(),
            monitor_hotkey: String::new(),
            theme: "auto".into(),
            after_focus: String::new(),
            profile: "personal".into(),
            work_left: "timer".into(),
            work_middle: "awake".into(),
            work_right: "search".into(),
            gaming_left: "mic".into(),
            gaming_middle: "timer".into(),
            gaming_right: "awake".into(),
            home_left: "mic".into(),
            home_middle: "awake".into(),
            home_right: "search".into(),

            fullscreen: "line".into(),
            output_folder: None,
            allow_list: vec![],
            deny_list: vec![],
            finish_peek_secs: 3,
            hide_from_capture: false,
            check_updates: true,
            auto_install_updates: true,
            note_hotkey: String::new(),
            search_hotkey: DEFAULT_SEARCH_HOTKEY.into(),
            capture_hotkey: String::new(),
            skin: "graphite".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shell {
    /// Commands shorter than this never show (the daemon enforces it).
    pub threshold_ms: u32,
    pub ignore: Vec<String>,
}
impl Default for Shell {
    fn default() -> Self {
        Self {
            threshold_ms: 3000,
            ignore: [
                "vim",
                "nvim",
                "vi",
                "nano",
                "less",
                "more",
                "man",
                "ssh",
                "top",
                "htop",
                "tmux",
                "fzf",
                "git-credential-manager",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    /// "reference" keeps the original path; "copy" stashes a copy in %APPDATA%\Hytte\shelf.
    pub mode: String,
    pub max_items: usize,
    pub persist: bool,
    pub remove_after_drag: bool,
    /// Put Snipping Tool screenshots (Win+Shift+S) on the shelf as they are copied.
    pub screenshots: bool,
    /// Seconds a screenshot stays on the shelf before it is removed (0 = keep it).
    pub screenshot_secs: u64,
    /// Accepted for compatibility with older settings files.
    pub delete_after_paste: bool,
    /// Put files you copy (Ctrl+C, not cut) on the shelf, by reference. Off unless switched on.
    pub shelve_copied: bool,
}
impl Default for Shelf {
    fn default() -> Self {
        Self {
            mode: "reference".into(),
            max_items: 12,
            persist: true,
            remove_after_drag: true,
            screenshots: true,
            screenshot_secs: 60,
            delete_after_paste: false,
            shelve_copied: false,
        }
    }
}

/// `[clipboard]`: a short text history under the shelf tiles. Off unless switched on; kept in
/// memory only (never written to disk) and cleared on lock, sleep and when switched off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clipboard {
    pub history: bool,
    /// Programs whose copies are never kept (their exe name, any case, with or without `.exe`).
    pub ignore_apps: Vec<String>,
    /// Seconds a clip is kept before it is forgotten (0: until lock, sleep or quit).
    pub expire_secs: u64,
    /// Forget the whole history when the Windows clipboard is emptied.
    pub clear_when_emptied: bool,
}
impl Default for Clipboard {
    fn default() -> Self {
        Self {
            history: false,
            expire_secs: 120,
            clear_when_emptied: false,
            ignore_apps: ["keepass", "keepassxc", "1password", "bitwarden"]
                .map(String::from)
                .to_vec(),
        }
    }
}

/// `[ai]`: ask a small model running in your own Ollama, and one-click Explain / Summarise /
/// Shorten on a clip, a shelf file or a failed command. On by default, but it only looks for Ollama when its tab is opened. Only this PC's
/// Ollama is ever contacted (`host` must be loopback); nothing is written to disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    pub enabled: bool,
    /// Where Ollama listens. Must be this PC (127.0.0.1, localhost or [::1]).
    pub host: String,
    /// The model to ask. Hytte can have Ollama download the default for you.
    pub model: String,
    /// How long Ollama keeps the model in memory after a question ("2m", "10m").
    pub keep_alive: String,
    /// Global hotkey that opens the Ask pane with the cursor ready, e.g. "Win+Alt+A". Empty = off.
    pub hotkey: String,
}
impl Default for Ai {
    fn default() -> Self {
        Self {
            enabled: true,
            host: crate::ollama::DEFAULT_HOST.into(),
            model: crate::ollama::DEFAULT_MODEL.into(),
            keep_alive: "2m".into(),
            hotkey: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ports {
    pub watch: Vec<u16>,
    pub show_all: bool,
    pub poll_secs: u64,
}
impl Default for Ports {
    fn default() -> Self {
        Self {
            watch: hytte_proto::ports::DEFAULT_WATCH.to_vec(),
            show_all: false,
            poll_secs: 5,
        }
    }
}

/// A heads-up before the next calendar event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Calendar {
    /// Off by default: event titles are private and the pill is on screen. Read at startup.
    pub enabled: bool,
    /// Minutes before the start to show the heads-up.
    pub lead_min: u32,
}
impl Default for Calendar {
    fn default() -> Self {
        Self {
            enabled: false,
            lead_min: 10,
        }
    }
}

/// Show browser downloads as tasks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Downloads {
    pub enabled: bool,
    /// Folder to watch; empty = the user's Downloads folder.
    pub folder: Option<String>,
}
impl Default for Downloads {
    fn default() -> Self {
        Self {
            enabled: true,
            folder: None,
        }
    }
}

/// Alert when one process keeps using a lot of CPU or memory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hog {
    pub enabled: bool,
    /// Percent of the whole machine, all cores together.
    pub cpu_pct: u32,
    /// Working set in MB.
    pub mem_mb: u64,
    /// How long the CPU has to stay over the limit.
    pub secs: u64,
}
impl Default for Hog {
    fn default() -> Self {
        Self {
            enabled: true,
            cpu_pct: 70,
            mem_mb: 4096,
            secs: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Agent {
    pub peek_secs: u64,
    pub sound: bool,
    pub sound_file: String,
    /// A working agent that has said nothing for this long shows "quiet" (0 = never). A label
    /// only: no sound, no alert.
    pub quiet_after_secs: u64,
}
impl Default for Agent {
    fn default() -> Self {
        Self {
            peek_secs: 6,
            sound: true,
            sound_file: String::new(),
            quiet_after_secs: 300,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timer {
    pub presets: BTreeMap<String, u32>,
    pub sound: bool,
    pub sound_file: String,
    pub break_min: u32,
    pub long_break_min: u32,
    /// Focus sessions before a long break.
    pub rounds: u32,
    /// A Focus session turns on Windows Do Not Disturb (and puts it back afterwards).
    pub focus_dnd: bool,
}
impl Default for Timer {
    fn default() -> Self {
        Self {
            sound: true,
            sound_file: String::new(),
            break_min: 5,
            long_break_min: 15,
            rounds: 2,
            focus_dnd: true,
            presets: BTreeMap::new(),
        }
    }
}

/// Which of the optional panes show in the tab strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panes {
    pub media: bool,
    pub shelf: bool,
    pub tasks: bool,
    /// The Agents pane: coding agents listed apart from terminal tasks.
    pub agents: bool,
    pub timer: bool,
    pub power: bool,
    pub notes: bool,
    pub todo: bool,
    pub weather: bool,
    /// The Ask pane (shows only while `[ai] enabled`).
    pub ask: bool,
    pub inbox: bool,
    pub inbox_history: bool,
    pub inbox_keep_errors: bool,
    /// The tab order, as pane names ("home,media,..."). Set by the arrows in the settings
    /// window; panes not named keep their usual place after the ones that are.
    pub order: String,
    /// Legacy pane favorites. Read for config compatibility; no longer affects navigation.
    pub pinned: String,
    /// Switches for the `[[script_pane]]`s, by place: `script1`, `script2` ... Only written
    /// when off. Read them with [`Panes::script_on`].
    #[serde(flatten, skip_serializing_if = "BTreeMap::is_empty")]
    pub scripts: BTreeMap<String, bool>,
}

impl Panes {
    /// Whether the script pane in this place (0..[`MAX_SCRIPT_PANES`]) is switched on.
    pub fn script_on(&self, slot: usize) -> bool {
        slot < MAX_SCRIPT_PANES && self.scripts.get(&script_key(slot)).copied().unwrap_or(true)
    }

    /// Switch the script pane in this place on or off (on is the default, so it is not stored).
    #[cfg(test)]
    pub fn set_script(&mut self, slot: usize, on: bool) {
        if on {
            self.scripts.remove(&script_key(slot));
        } else {
            self.scripts.insert(script_key(slot), false);
        }
    }
}

/// A script pane's key in `[panes]`: `script1` for the first place.
pub fn script_key(slot: usize) -> String {
    format!("script{}", slot + 1)
}

/// Whether `key` is a script pane switch (`script1`, `script12` ...).
fn is_script_key(key: &str) -> bool {
    key.strip_prefix("script")
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

impl Default for Panes {
    fn default() -> Self {
        Self {
            media: true,
            shelf: true,
            tasks: true,
            agents: true,
            timer: true,
            power: true,
            notes: false,
            todo: false,
            weather: true,
            ask: false,
            inbox: true,
            inbox_history: false,
            inbox_keep_errors: false,
            pinned: String::new(),
            order: String::new(),
            scripts: BTreeMap::new(),
        }
    }
}

/// The Weather pane. The place itself is chosen in the pane and kept in `place.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Weather {
    /// "auto" (follow Windows), "metric" or "imperial".
    pub units: String,
}
impl Default for Weather {
    fn default() -> Self {
        Self {
            units: "auto".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Media {
    /// Look up lyrics (sends the song title and artist to lrclib.net).
    pub lyrics: bool,
    /// Follow the song line by line when the lyrics are timed.
    pub lyrics_live: bool,
}
impl Default for Media {
    fn default() -> Self {
        Self {
            lyrics: true,
            lyrics_live: true,
        }
    }
}

/// Break reminders: each kind has its own interval in minutes (0 = off).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Breaks {
    pub eyes_min: u32,
    pub stretch_min: u32,
    pub water_min: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub flows: BTreeMap<String, Flow>,
    pub notifications: Notifications,
    pub panes: Panes,
    pub weather: Weather,
    pub media: Media,
    pub breaks: Breaks,
    pub timer: Timer,
    pub general: General,
    pub shell: Shell,
    pub shelf: Shelf,
    pub ports: Ports,
    pub hog: Hog,
    pub downloads: Downloads,
    pub calendar: Calendar,
    pub agent: Agent,
    pub moments: Moments,
    pub clipboard: Clipboard,
    pub ai: Ai,
    /// Your own panes (`[[script_pane]]`), fed by a command Hytte runs and/or by
    /// `hytte pane set`. Read through [`Config::script_panes`], which applies the limits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub script_pane: Vec<ScriptPane>,
    /// Commands a card button or a script pane row may run by name (`[[action]]`). Read through
    /// [`Config::named_actions`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action: Vec<NamedAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Delivery {
    Interrupt,
    Inbox,
    Mute,
}

impl Delivery {
    pub fn key(self) -> &'static str {
        match self {
            Self::Interrupt => "interrupt",
            Self::Inbox => "inbox",
            Self::Mute => "mute",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notifications {
    pub completed: Delivery,
    pub failed: Delivery,
    pub downloads: Delivery,
    pub resources: Delivery,
    pub meetings: Delivery,
    pub reminders: Delivery,
    pub presentation: bool,
    pub task_sound_file: String,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            completed: Delivery::Inbox,
            failed: Delivery::Interrupt,
            downloads: Delivery::Interrupt,
            resources: Delivery::Interrupt,
            meetings: Delivery::Interrupt,
            reminders: Delivery::Interrupt,
            presentation: false,
            task_sound_file: String::new(),
        }
    }
}

impl Notifications {
    pub fn route(&self, rule: Delivery, focusing: bool) -> Delivery {
        match rule {
            Delivery::Interrupt if self.presentation || focusing => Delivery::Inbox,
            rule => rule,
        }
    }
}

/// `[moments]`: short cards for things that happen to the PC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Moments {
    /// A card when earbuds, a mouse or another Bluetooth device connects (with its battery when
    /// it reports one).
    pub bluetooth: bool,
    /// A brief card naming the app that starts using the camera or microphone.
    pub privacy: bool,
}
impl Default for Moments {
    fn default() -> Self {
        Self {
            bluetooth: true,
            privacy: true,
        }
    }
}

/// Most `[[action]]`s Hytte keeps.
pub const MAX_ACTIONS: usize = 32;
/// How long an action may run unless it says otherwise, and the longest it may ask for (seconds).
pub const ACTION_TIMEOUT: u64 = 60;
pub const ACTION_MAX_TIMEOUT: u64 = 600;

/// One `[[action]]`: a command with a name. A card button written `Label:name` (`hytte card
/// --button "Restart:restart-api"`) or a script pane row with `"action": "name"` runs it, hidden,
/// in a Job object, stopped after `timeout` seconds. Nothing that arrives on the pipe carries a
/// command, only a name from this list, so a script can press your buttons but not add its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NamedAction {
    pub name: String,
    pub command: String,
    /// The first click arms it ("Sure?"), the second runs it.
    pub confirm: bool,
    pub timeout: u64,
    /// The folder it runs in: a pane pack's own. Not a config setting.
    #[serde(skip)]
    pub dir: Option<PathBuf>,
}
impl Default for NamedAction {
    fn default() -> Self {
        Self {
            name: String::new(),
            command: String::new(),
            confirm: false,
            timeout: ACTION_TIMEOUT,
            dir: None,
        }
    }
}

/// Most script panes the tab strip takes.
pub const MAX_SCRIPT_PANES: usize = 12;
/// Longest tab label, in characters.
pub const SCRIPT_NAME_CHARS: usize = 16;
/// Fastest a script pane's command repeats, in seconds.
pub const SCRIPT_MIN_EVERY: u64 = 30;

/// One `[[script_pane]]`: a tab named `name`, showing what `command` prints (run with
/// `cmd /c` every `every` seconds while the pane is open) or what scripts send it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScriptPane {
    pub name: String,
    /// Empty: the pane only shows what `hytte pane set` sends.
    pub command: String,
    pub every: u64,
    /// For a pane that comes from a pack: the prefix of its actions. Not a config setting.
    #[serde(skip)]
    pub pack: Option<String>,
    /// For a pane that comes from a pack: the folder its command runs in.
    #[serde(skip)]
    pub dir: Option<PathBuf>,
}
impl Default for ScriptPane {
    fn default() -> Self {
        Self {
            name: String::new(),
            command: String::new(),
            every: 300,
            pack: None,
            dir: None,
        }
    }
}

impl Config {
    /// The script panes Hytte uses: unnamed ones skipped, names cut to
    /// [`SCRIPT_NAME_CHARS`], repeats of a name dropped, at most [`MAX_SCRIPT_PANES`], and
    /// `every` no faster than [`SCRIPT_MIN_EVERY`].
    pub fn script_panes(&self) -> Vec<ScriptPane> {
        let mut out: Vec<ScriptPane> = vec![];
        for p in &self.script_pane {
            let name: String = p.name.trim().chars().take(SCRIPT_NAME_CHARS).collect();
            let name = name.trim().to_string();
            if name.is_empty() || out.iter().any(|q| q.name.eq_ignore_ascii_case(&name)) {
                continue;
            }
            out.push(ScriptPane {
                name,
                command: p.command.trim().to_string(),
                every: p.every.max(SCRIPT_MIN_EVERY),
                pack: None,
                dir: None,
            });
            if out.len() == MAX_SCRIPT_PANES {
                break;
            }
        }
        out
    }
}

impl Config {
    /// The actions Hytte uses: a name that isn't letters, digits, `-` and `_`, an empty command
    /// and repeats of a name (any case) skipped, at most [`MAX_ACTIONS`], `timeout` between 1 s
    /// and [`ACTION_MAX_TIMEOUT`].
    pub fn named_actions(&self) -> Vec<NamedAction> {
        let mut out: Vec<NamedAction> = vec![];
        for a in &self.action {
            let name = a.name.trim().to_string();
            let command = a.command.trim().to_string();
            if !crate::scriptpane::valid_action_name(&name)
                || command.is_empty()
                || out.iter().any(|b| b.name.eq_ignore_ascii_case(&name))
            {
                continue;
            }
            out.push(NamedAction {
                name,
                command,
                confirm: a.confirm,
                // 0 means "not set", as in a pack's pane.toml.
                timeout: if a.timeout == 0 {
                    ACTION_TIMEOUT
                } else {
                    a.timeout.clamp(1, ACTION_MAX_TIMEOUT)
                },
                dir: None,
            });
            if out.len() == MAX_ACTIONS {
                break;
            }
        }
        out
    }
}

pub fn data_dir() -> PathBuf {
    config_path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default()
}

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Hytte").join("config.toml")
}

pub fn load() -> Config {
    let path = config_path();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    if text.trim().is_empty() {
        let cfg = Config::default();
        let _ = save(&cfg);
        return cfg;
    }
    parse(&text).unwrap_or_default()
}

/// Settings that are read but are not in a default file (an unset `Option`), or that older
/// versions wrote and that are ignored now (so nobody is told off for a file Hytte made).
const ALSO_KNOWN: [(&str, &str); 9] = [
    ("general", "output_folder"),
    ("downloads", "folder"),
    ("general", "suppress_fullscreen"),
    ("general", "fullscreen_mode"),
    ("general", "solid_pill"),
    ("general", "acrylic"),
    ("general", "config_version"),
    ("general", "renderer"),
    ("general", "top_offset"),
];

/// Settings in `text` that Hytte has no such key for (a typo), as "section.key".
fn unknown_keys(text: &str) -> Vec<String> {
    let (Ok(user), Ok(known)) = (
        text.parse::<toml::Table>(),
        toml::Table::try_from(Config::default()),
    ) else {
        return vec![];
    };
    let mut out = vec![];
    for (sec, v) in &user {
        // `[[script_pane]]` is a list (absent from the defaults): check each entry's keys.
        // `[[action]]` is a list too.
        let list_keys: Option<&[&str]> = match sec.as_str() {
            "script_pane" => Some(&["name", "command", "every"]),
            "action" => Some(&["name", "command", "confirm", "timeout"]),
            _ => None,
        };
        if let Some(allowed) = list_keys {
            for k in v
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e.as_table())
            {
                for key in k.keys() {
                    if !allowed.contains(&key.as_str()) {
                        out.push(format!("{sec}.{key}"));
                    }
                }
            }
            continue;
        }
        let Some(known_sec) = known.get(sec) else {
            out.push(sec.clone());
            continue;
        };
        let (Some(keys), Some(known_keys)) = (v.as_table(), known_sec.as_table()) else {
            continue;
        };
        for k in keys.keys() {
            let script_switch = sec == "panes" && is_script_key(k);
            if !known_keys.contains_key(k)
                && !script_switch
                && !ALSO_KNOWN.contains(&(sec.as_str(), k.as_str()))
            {
                out.push(format!("{sec}.{k}"));
            }
        }
    }
    out
}

/// What to tell the user about `config.toml`'s text, if anything: the line and column of a
/// mistake that stops it loading, or the settings it names that don't exist (ignored, but a
/// typo is worth hearing about). `startup`: there are no earlier settings to keep.
pub fn problem(text: &str, startup: bool) -> Option<String> {
    match toml::from_str::<Config>(text) {
        Err(e) => {
            let at = e.span().map_or(String::new(), |s| {
                let before = &text[..s.start.min(text.len())];
                let line = before.matches('\n').count() + 1;
                let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
                format!(" (line {line}, column {col})")
            });
            let keep = if startup {
                "using the defaults until it is fixed"
            } else {
                "keeping your current settings"
            };
            Some(format!(
                "config.toml has a mistake{at}: {}. {keep}.",
                e.message()
            ))
        }
        Ok(_) => {
            let unknown = unknown_keys(text);
            (!unknown.is_empty()).then(|| {
                let shown: Vec<_> = unknown.iter().take(3).cloned().collect();
                format!(
                    "config.toml: no such setting {} (ignored).",
                    shown.join(", ")
                )
            })
        }
    }
}

/// `None` for invalid TOML, so a half-typed edit never replaces working settings.
pub fn parse(text: &str) -> Option<Config> {
    let mut cfg: Config = toml::from_str(text).ok()?;
    migrate(&mut cfg, text);
    Some(cfg)
}

/// Settings from before 1.2.2: `suppress_fullscreen = false` / `fullscreen_mode = "hide"` are
/// now `fullscreen = "off"` / `"hide"`. Only when the new key isn't set yet.
fn migrate(cfg: &mut Config, text: &str) {
    let Ok(v) = text.parse::<toml::Table>() else {
        return;
    };
    let Some(g) = v.get("general").and_then(|g| g.as_table()) else {
        return;
    };
    if g.contains_key("fullscreen") {
        return;
    }
    if g.get("suppress_fullscreen").and_then(|x| x.as_bool()) == Some(false) {
        cfg.general.fullscreen = "off".into();
    } else if g.get("fullscreen_mode").and_then(|x| x.as_str()) == Some("hide") {
        cfg.general.fullscreen = "hide".into();
    }
}

pub fn save(cfg: &Config) -> std::io::Result<()> {
    let text = toml::to_string_pretty(cfg).unwrap_or_default();
    write_atomic(&config_path(), &text)
}

/// Temp file + rename, so the config watcher never reads a half-written file.
pub fn write_atomic(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Watches `config.toml` and sends every valid change to the UI. The thread sleeps on a directory
/// change notification, so it costs nothing until a file in the data folder changes; writes to
/// other files there (`shelf.json`, `timer.json`) are filtered out by comparing the text.
pub fn spawn_watcher(ui_tx: crossbeam_channel::Sender<crate::ui_state::UiEvent>) {
    #[cfg(windows)]
    std::thread::spawn(move || unsafe {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::WAIT_OBJECT_0;
        use windows::Win32::Storage::FileSystem::{
            FindFirstChangeNotificationW, FindNextChangeNotification, FILE_NOTIFY_CHANGE_FILE_NAME,
            FILE_NOTIFY_CHANGE_LAST_WRITE,
        };
        use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
        let Ok(h) = FindFirstChangeNotificationW(
            &HSTRING::from(data_dir().as_os_str()),
            false,
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
        ) else {
            return;
        };
        let mut last = std::fs::read_to_string(config_path()).unwrap_or_default();
        while WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 {
            // Editors save in bursts (truncate, write, rename): let them finish.
            std::thread::sleep(std::time::Duration::from_millis(150));
            if FindNextChangeNotification(h).is_err() {
                return;
            }
            let Ok(text) = std::fs::read_to_string(config_path()) else {
                continue;
            };
            if text == last || text.trim().is_empty() {
                continue;
            }
            // Say what is wrong (a mistake, or a setting that doesn't exist), once per edit.
            if let Some(p) = problem(&text, false) {
                crate::logging::line(&p);
                let _ = ui_tx.send(crate::ui_state::UiEvent::ConfigProblem(p));
            }
            // A half-typed, invalid file keeps the current settings until it parses again.
            if let Some(cfg) = parse(&text) {
                if ui_tx
                    .send(crate::ui_state::UiEvent::Config(Box::new(cfg)))
                    .is_err()
                {
                    return;
                }
            }
            last = text;
        }
    });
    #[cfg(not(windows))]
    let _ = ui_tx;
}

/// A value the settings pane writes (see [`set`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Val {
    B(bool),
    S(&'static str),
    I(i64),
    F(f64),
}

impl From<Val> for toml_edit::Value {
    fn from(v: Val) -> Self {
        match v {
            Val::B(b) => b.into(),
            Val::S(s) => s.into(),
            Val::I(i) => i.into(),
            Val::F(f) => f.into(),
        }
    }
}

/// Sets one `section.key` in `config.toml` in place, keeping the user's comments and layout,
/// and returns the settings it now holds. `Ok(None)`: the file doesn't parse, so it is left
/// alone (the user is mid-edit; their file wins).
pub fn set(key: &str, v: Val) -> std::io::Result<Option<Config>> {
    set_any(key, v)
}

/// `set` for a text value (the one setting that is a list written as a string).
pub fn set_focus_presets(presets: &BTreeMap<String, u32>) -> std::io::Result<Option<Config>> {
    let mut table = toml_edit::InlineTable::new();
    for (name, &minutes) in presets {
        table.insert(name, i64::from(minutes).into());
    }
    set_any("timer.presets", table)
}

pub fn set_text(key: &str, v: &str) -> std::io::Result<Option<Config>> {
    set_any(key, v.to_string())
}

fn set_any(key: &str, v: impl Into<toml_edit::Value>) -> std::io::Result<Option<Config>> {
    let path = config_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            toml::to_string_pretty(&Config::default()).unwrap_or_default()
        }
        Err(err) => return Err(err),
    };
    let Some(next) = with_value(&text, key, v) else {
        return Ok(None);
    };
    let Some(config) = parse(&next) else {
        return Ok(None);
    };
    if next != text {
        write_atomic(&path, &next)?;
    }
    Ok(Some(config))
}

/// Make sure `key` is in config.toml with a comment above it saying what it takes, so
/// "Custom" in the settings window lands the user on the line with its instructions. A value
/// already there is kept (a new key is written as `v`), and so is a comment already there.
pub fn ensure_noted(key: &str, v: Val, note: &str) -> std::io::Result<()> {
    let path = config_path();
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| toml::to_string_pretty(&Config::default()).unwrap_or_default());
    let Some((section, name)) = key.split_once('.') else {
        return Ok(());
    };
    // A file with a mistake in it is left for the user to fix, not rewritten.
    let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>() else {
        return Ok(());
    };
    let Some(table) = doc
        .entry(section)
        .or_insert_with(toml_edit::table)
        .as_table_like_mut()
    else {
        return Ok(());
    };
    if !table.contains_key(name) {
        table.insert(name, toml_edit::value(toml_edit::Value::from(v)));
    }
    if let Some(mut k) = table.key_mut(name) {
        let has_note = k
            .leaf_decor()
            .prefix()
            .and_then(|p| p.as_str())
            .is_some_and(|p| p.contains('#'));
        if !has_note {
            let lines: String = note.lines().map(|l| format!("# {l}\n")).collect();
            k.leaf_decor_mut().set_prefix(format!("\n{lines}"));
        }
    }
    let next = doc.to_string();
    if next != text {
        write_atomic(&path, &next)?;
    }
    Ok(())
}

pub(crate) fn with_value(text: &str, key: &str, v: impl Into<toml_edit::Value>) -> Option<String> {
    let (section, name) = key.split_once('.')?;
    let mut doc: toml_edit::DocumentMut = text.parse().ok()?;
    let table = doc
        .entry(section)
        .or_insert_with(toml_edit::table)
        .as_table_like_mut()?;
    match table.get_mut(name).and_then(|i| i.as_value_mut()) {
        // Keep the spacing and any trailing comment on the line.
        Some(old) => {
            let decor = old.decor().clone();
            *old = v.into();
            *old.decor_mut() = decor;
        }
        None => {
            table.insert(name, toml_edit::value(v.into()));
        }
    }
    Some(doc.to_string())
}

/// Opt-in autostart via HKCU\...\Run. No-op off Windows.
pub fn ensure_autostart(enable: bool) {
    if !hytte_proto::instance_suffix().is_empty() {
        return;
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
            HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
        };
        let sub: Vec<u16> = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run\0"
            .encode_utf16()
            .collect();
        let mut hkey = HKEY::default();
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                windows::core::PCWSTR(sub.as_ptr()),
                None,
                KEY_SET_VALUE | KEY_QUERY_VALUE,
                &mut hkey,
            ) == ERROR_SUCCESS
            {
                if enable {
                    if let Some(exe) = crate::setup::stable_exe() {
                        let v: Vec<u16> =
                            format!("\"{}\"\0", exe.display()).encode_utf16().collect();
                        let name: Vec<u16> = "Hytte\0".encode_utf16().collect();
                        let bytes =
                            std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
                        let _ = RegSetValueExW(
                            hkey,
                            windows::core::PCWSTR(name.as_ptr()),
                            None,
                            REG_SZ,
                            Some(bytes),
                        );
                    }
                } else {
                    // Only this copy's entry, or one whose exe is gone: a second copy (a dev
                    // build, a portable one) must not switch off the installed one's autostart.
                    let name: Vec<u16> = "Hytte\0".encode_utf16().collect();
                    let mut buf = [0u16; 1024];
                    let mut len = (buf.len() * 2) as u32;
                    let read = RegQueryValueExW(
                        hkey,
                        windows::core::PCWSTR(name.as_ptr()),
                        None,
                        None,
                        Some(buf.as_mut_ptr() as *mut u8),
                        Some(&mut len),
                    ) == ERROR_SUCCESS;
                    let set = String::from_utf16_lossy(&buf[..(len as usize / 2).min(buf.len())]);
                    let set = set.trim_end_matches('\0').trim().trim_matches('"');
                    let mine = crate::setup::stable_exe()
                        .is_some_and(|e| e.display().to_string().eq_ignore_ascii_case(set));
                    if read && (mine || !std::path::Path::new(set).is_file()) {
                        let _ = RegDeleteValueW(hkey, windows::core::PCWSTR(name.as_ptr()));
                    }
                }
                let _ = RegCloseKey(hkey);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enable;
    }
}

/// Start Menu shortcut so Windows search finds Hytte. Rewritten each launch so a moved exe self-heals.
pub fn ensure_start_menu() {
    #[cfg(windows)]
    std::thread::spawn(|| unsafe {
        use windows::core::{Interface, HSTRING};
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        let (Ok(exe), Ok(appdata)) = (std::env::current_exe(), std::env::var("APPDATA")) else {
            return;
        };
        let dir = std::path::Path::new(&appdata).join(r"Microsoft\Windows\Start Menu\Programs");
        if !dir.is_dir() {
            return;
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            if let Some(d) = exe.parent() {
                link.SetWorkingDirectory(&HSTRING::from(d.as_os_str()))?;
            }
            link.cast::<IPersistFile>()?
                .Save(&HSTRING::from(dir.join("Hytte.lnk").as_os_str()), true)
        })();
        if let Err(e) = res {
            crate::logging::line(&format!("start menu shortcut failed: {e}"));
        }
        CoUninitialize();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_are_sanitised_and_limited() {
        let cfg = parse(
            r#"
            [[action]]
            name = "restart-api"
            command = "docker restart api"
            confirm = true

            [[action]]
            name = "Restart-API"
            command = "dupe, same name"

            [[action]]
            name = "has space"
            command = "x"

            [[action]]
            name = "empty"
            command = "  "

            [[action]]
            name = "slow"
            command = "x"
            timeout = 99999

            [[action]]
            name = "instant"
            command = "x"
            timeout = 0
            "#,
        )
        .unwrap();
        let a = cfg.named_actions();
        let names: Vec<&str> = a.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["restart-api", "slow", "instant"]);
        assert!(a[0].confirm && a[0].timeout == ACTION_TIMEOUT);
        assert_eq!(a[1].timeout, ACTION_MAX_TIMEOUT);
        assert_eq!(a[2].timeout, ACTION_TIMEOUT, "0 means not set");
        let many: String = (0..50)
            .map(|i| {
                format!(
                    "[[action]]
name = \"a{i}\"
command = \"x\"
"
                )
            })
            .collect();
        assert_eq!(parse(&many).unwrap().named_actions().len(), MAX_ACTIONS);
        assert!(Config::default().named_actions().is_empty());
    }

    #[test]
    fn autostart_edit_keeps_comments_and_other_keys() {
        let text = "# my settings\n[general]\nautostart = false # login\nadaptive_glow = false\n\n[shell]\n# keep me\nthreshold_ms = 5000\n";
        let next = with_value(text, "general.autostart", Val::B(true)).unwrap();
        assert_eq!(next, text.replace("autostart = false", "autostart = true"));
        let cfg = parse(&next).unwrap();
        assert!(cfg.general.autostart && !cfg.general.adaptive_glow);
        assert_eq!(cfg.shell.threshold_ms, 5000);
    }

    #[test]
    fn autostart_edit_adds_missing_key_or_section() {
        let next = with_value(
            "[shell]\nthreshold_ms = 1\n",
            "general.autostart",
            Val::B(true),
        )
        .unwrap();
        assert!(parse(&next).unwrap().general.autostart);
        let next = with_value(
            "[general]\nadaptive_glow = false\n",
            "general.autostart",
            Val::B(true),
        )
        .unwrap();
        assert!(parse(&next).unwrap().general.autostart);
        let next = with_value("[general]\n", "general.theme", Val::S("light")).unwrap();
        assert_eq!(parse(&next).unwrap().general.theme, "light");
        let next = with_value("", "general.finish_peek_secs", Val::I(5)).unwrap();
        assert_eq!(parse(&next).unwrap().general.finish_peek_secs, 5);
        let next = with_value("", "general.glow_strength", Val::F(0.5)).unwrap();
        assert_eq!(parse(&next).unwrap().general.glow_strength, 0.5);
    }

    #[test]
    fn invalid_toml_is_rejected_not_defaulted() {
        assert!(parse("[general\nautostart = ").is_none());
        assert!(with_value("[general\n", "general.autostart", Val::B(true)).is_none());
        assert!(parse("").is_some(), "an empty file is all defaults");
    }

    #[test]
    fn script_panes_are_read_with_their_limits() {
        let text = r#"
[general]
skin = "moss"

[[script_pane]]
name = "  Server status, the long name  "
command = "curl -s localhost:3000/health"
every = 5

[[script_pane]]
name = "Deploys"

[[script_pane]]
name = "deploys"
command = "echo repeat"

[[script_pane]]
name = "   "

"#;
        // Past the limit the rest are dropped.
        let many: String = (0..MAX_SCRIPT_PANES + 3)
            .map(|i| {
                format!(
                    "[[script_pane]]
name = \"P{i}\"
"
                )
            })
            .collect();
        let c: Config = toml::from_str(&format!("{text}{many}")).unwrap();
        let p = c.script_panes();
        assert_eq!(p.len(), MAX_SCRIPT_PANES);
        let names: Vec<&str> = p.iter().take(3).map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Server status, t", "Deploys", "P0"]);
        assert_eq!(p[0].every, SCRIPT_MIN_EVERY, "no faster than 30 s");
        assert_eq!((p[1].command.as_str(), p[1].every), ("", 300));
        assert_eq!(problem(text, false), None, "a list of panes is not a typo");
        let typo = "[[script_pane]]\nname = \"x\"\ncomand = \"y\"\n";
        assert!(problem(typo, false).unwrap().contains("script_pane.comand"));
        // A file with no panes writes none.
        assert!(!toml::to_string_pretty(&Config::default())
            .unwrap()
            .contains("script_pane"));
    }

    #[test]
    fn an_action_timeout_of_zero_means_the_default_like_in_a_pack() {
        let c: Config = toml::from_str(
            "[[action]]\nname = \"a\"\ncommand = \"x\"\ntimeout = 0\n[[action]]\nname = \"b\"\ncommand = \"x\"\ntimeout = 9999\n",
        )
        .unwrap();
        let t: Vec<u64> = c.named_actions().iter().map(|a| a.timeout).collect();
        assert_eq!(t, [ACTION_TIMEOUT, ACTION_MAX_TIMEOUT]);
    }

    #[test]
    fn action_blocks_are_not_typos_but_their_misspelt_keys_are() {
        let ok = "[[action]]
name = \"a\"
command = \"b\"
confirm = true
timeout = 5
";
        assert_eq!(problem(ok, false), None);
        let typo = "[[action]]
name = \"a\"
comand = \"b\"
";
        assert!(problem(typo, false).unwrap().contains("action.comand"));
    }

    #[test]
    fn script_pane_switches_are_stored_by_place_and_only_when_off() {
        let mut c = Config::default();
        assert!((0..MAX_SCRIPT_PANES).all(|i| c.panes.script_on(i)));
        assert!(!c.panes.script_on(MAX_SCRIPT_PANES), "no such place");
        c.panes.set_script(0, false);
        c.panes.set_script(11, false);
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(text.contains("script1 = false") && text.contains("script12 = false"));
        assert!(!text.contains("script2"));
        let back: Config = toml::from_str(&text).unwrap();
        assert!(!back.panes.script_on(0) && back.panes.script_on(1) && !back.panes.script_on(11));
        assert_eq!(problem(&text, false), None, "pane switches are not typos");
        assert!(problem(
            "[panes]
script3x = false
",
            false
        )
        .is_some());
        c.panes.set_script(0, true);
        assert!(c.panes.script_on(0) && !toml::to_string_pretty(&c).unwrap().contains("script1 "));
    }

    #[test]
    fn search_shortcut_defaults_without_overwriting_saved_choices() {
        let default: Config = toml::from_str("[general]\ntheme = 'dark'").unwrap();
        assert_eq!(default.general.search_hotkey, "Win+Shift+Q");
        assert_eq!(
            parse_hotkey(&default.general.search_hotkey),
            Some((MOD_WIN | MOD_SHIFT, u32::from(b'Q')))
        );
        for saved in ["", "Ctrl+Alt+F9"] {
            let cfg: Config =
                toml::from_str(&format!("[general]\nsearch_hotkey = '{saved}'")).unwrap();
            assert_eq!(cfg.general.search_hotkey, saved);
        }
    }

    #[test]
    fn hotkey_parsing() {
        assert_eq!(
            parse_hotkey("Win+Alt+N"),
            Some((MOD_WIN | MOD_ALT, b'N' as u32))
        );
        assert_eq!(
            parse_hotkey("ctrl + shift + f9"),
            Some((MOD_CONTROL | MOD_SHIFT, 0x78))
        );
        assert_eq!(parse_hotkey("Alt+1"), Some((MOD_ALT, b'1' as u32)));
        // Needs a modifier, one key, and a key we know.
        assert_eq!(parse_hotkey("N"), None);
        assert_eq!(parse_hotkey("Alt"), None);
        assert_eq!(parse_hotkey("Alt+N+M"), None);
        assert_eq!(parse_hotkey("Alt+F25"), None);
        assert_eq!(parse_hotkey("Alt+Enter"), None);
        assert_eq!(parse_hotkey(""), None);
    }

    #[test]
    fn a_recorded_hotkey_reads_back_the_same() {
        assert_eq!(
            hotkey_text(MOD_WIN | MOD_ALT, 0x4A).as_deref(),
            Some("Win+Alt+J")
        );
        assert_eq!(
            hotkey_text(MOD_CONTROL | MOD_SHIFT, 0x7B).as_deref(),
            Some("Ctrl+Shift+F12")
        );
        assert_eq!(hotkey_text(0, 0x4A), None, "a key alone is no hotkey");
        assert_eq!(hotkey_text(MOD_ALT, 0x0D), None, "Enter can't be one");
        for (mods, vk) in [
            (MOD_WIN | MOD_ALT, 0x4A),
            (MOD_CONTROL, 0x37),
            (MOD_SHIFT | MOD_WIN, 0x70),
        ] {
            let t = hotkey_text(mods, vk).unwrap();
            assert_eq!(parse_hotkey(&t), Some((mods, vk)), "{t}");
        }
    }

    #[test]
    fn old_fullscreen_keys_carry_over() {
        let f = |t: &str| parse(t).unwrap().general.fullscreen;
        assert_eq!(f(""), "line");
        assert_eq!(f("[general]\nsuppress_fullscreen = false\n"), "off");
        assert_eq!(f("[general]\nfullscreen_mode = \"hide\"\n"), "hide");
        assert_eq!(f("[general]\nfullscreen_mode = \"sentinel\"\n"), "line");
        // The new key wins over leftovers.
        let both = "[general]\nfullscreen = \"line\"\nfullscreen_mode = \"hide\"\n";
        assert_eq!(f(both), "line");
    }

    #[test]
    fn missing_keys_take_their_defaults() {
        let cfg = parse("[general]\ntheme = \"light\"\n[timer]\nrounds = 6\n").unwrap();
        assert_eq!(cfg.general.theme, "light");
        assert_eq!(cfg.timer.rounds, 6);
        let d = Config::default();
        assert_eq!(cfg.general.glow_strength, d.general.glow_strength);
        assert_eq!(cfg.timer.break_min, d.timer.break_min);
        assert_eq!(cfg.shell, d.shell);
        // A key that no longer exists is ignored, not an error.
        let gone = "[general]\nrenderer = \"classic\"\nsolid_pill = true\nacrylic = true\n";
        assert!(parse(gone).is_some());
    }

    #[test]
    fn a_mistake_names_its_line_and_a_typo_its_key() {
        // A value of the wrong kind: where it is, and what happens next.
        let bad = "[general]
autostart = false
hover_delay_ms = \"soon\"
";
        let p = problem(bad, false).unwrap();
        assert!(p.contains("line 3"), "{p}");
        assert!(p.contains("keeping your current settings"), "{p}");
        assert!(problem(bad, true).unwrap().contains("defaults"));
        // A key that doesn't exist (a typo) loads, and is named.
        let typo = "[general]
hover_dely_ms = 100
[nosuch]
x = 1
";
        let p = problem(typo, false).unwrap();
        assert!(
            p.contains("general.hover_dely_ms") && p.contains("nosuch"),
            "{p}"
        );
        // A clean file, an empty one and the file written by default say nothing.
        assert_eq!(problem("", false), None);
        let written = toml::to_string_pretty(&Config::default()).unwrap();
        assert_eq!(problem(&written, false), None);
        // Settings that are only written once set, and the old names, are known.
        let rare = "[general]
output_folder = \"C:/x\"
suppress_fullscreen = false
[downloads]
folder = \"C:/d\"
";
        assert_eq!(problem(rare, false), None);
    }

    /// The file on this machine, for a look at what a real user's config says about itself.
    #[test]
    #[ignore]
    fn this_machines_config_has_no_problems() {
        let text = std::fs::read_to_string(config_path()).unwrap_or_default();
        assert_eq!(problem(&text, false), None);
    }

    #[test]
    fn new_installs_show_the_pill_in_screenshots_and_old_files_keep_their_choice() {
        assert!(!Config::default().general.hide_from_capture);
        // A file written before this change says `true` outright: that is respected.
        let old = parse(
            "[general]
hide_from_capture = true
",
        )
        .unwrap();
        assert!(old.general.hide_from_capture);
        // A first run writes every default, so the choice is then in the file either way.
        let first_run = toml::to_string_pretty(&Config::default()).unwrap();
        assert!(first_run.contains("hide_from_capture = false"));
    }

    #[test]
    fn quiet_hours_wrap_midnight() {
        let at = |h: u32, m: u32| h * 60 + m;
        assert!(in_quiet_hours("22:00-07:00", at(23, 30)));
        assert!(in_quiet_hours("22:00-07:00", at(6, 59)));
        assert!(!in_quiet_hours("22:00-07:00", at(7, 0)));
        assert!(!in_quiet_hours("22:00-07:00", at(12, 0)));
        assert!(in_quiet_hours("09:00-17:00", at(9, 0)));
        assert!(!in_quiet_hours("09:00-17:00", at(17, 0)));
        for bad in ["", "22:00", "25:00-07:00", "a-b", "22:00-"] {
            assert!(!in_quiet_hours(bad, at(23, 0)), "{bad:?}");
        }
    }

    #[test]
    fn a_note_goes_above_the_key_once() {
        let mut doc: toml_edit::DocumentMut = "[general]\nquiet_hours = \"\"\n".parse().unwrap();
        // The same edit `ensure_noted` makes, on text instead of the file.
        for _ in 0..2 {
            let t = doc["general"].as_table_like_mut().unwrap();
            let mut k = t.key_mut("quiet_hours").unwrap();
            let has = k
                .leaf_decor()
                .prefix()
                .and_then(|p| p.as_str())
                .is_some_and(|p| p.contains('#'));
            if !has {
                k.leaf_decor_mut().set_prefix("\n# how to\n");
            }
        }
        let out = doc.to_string();
        assert_eq!(out.matches("# how to").count(), 1, "{out}");
        assert!(parse(&out).is_some());
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flow {
    pub profile: String,
    pub focus_minutes: u32,
    pub awake: Option<bool>,
}

impl Flow {
    pub fn valid(&self) -> bool {
        matches!(self.profile.as_str(), "" | "personal" | "work" | "gaming")
            && self.focus_minutes <= 180
            && (!self.profile.is_empty() || self.awake.is_some() || self.focus_minutes > 0)
    }

    pub fn choices(cfg: &Config) -> BTreeMap<String, Self> {
        let mut flows = BTreeMap::from([
            (
                "Deep work".into(),
                Self {
                    profile: "work".into(),
                    focus_minutes: 50,
                    awake: Some(true),
                },
            ),
            (
                "Quick focus".into(),
                Self {
                    profile: "work".into(),
                    focus_minutes: 25,
                    awake: Some(true),
                },
            ),
            (
                "Take a break".into(),
                Self {
                    profile: "personal".into(),
                    focus_minutes: 0,
                    awake: Some(false),
                },
            ),
        ]);
        flows.extend(cfg.flows.clone());
        flows.retain(|name, flow| !name.trim().is_empty() && flow.valid());
        flows
    }
}

impl General {
    pub fn layout(&self) -> [(&'static str, &str); 3] {
        match self.profile.as_str() {
            "work" => [
                ("general.work_left", self.work_left.as_str()),
                ("general.work_middle", self.work_middle.as_str()),
                ("general.work_right", self.work_right.as_str()),
            ],
            "gaming" => [
                ("general.gaming_left", self.gaming_left.as_str()),
                ("general.gaming_middle", self.gaming_middle.as_str()),
                ("general.gaming_right", self.gaming_right.as_str()),
            ],
            _ => [
                ("general.home_left", self.home_left.as_str()),
                ("general.home_middle", self.home_middle.as_str()),
                ("general.home_right", self.home_right.as_str()),
            ],
        }
    }
}

/// Commit both positions in one write, preserving comments and other profiles.
pub fn swap_tiles(g: &General, a: usize, b: usize) -> std::io::Result<Option<Config>> {
    let slots = g.layout();
    let path = config_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            toml::to_string_pretty(&Config::default()).unwrap_or_default()
        }
        Err(e) => return Err(e),
    };
    let Some(current) = parse(&text) else {
        return Ok(None);
    };
    if current.general.layout() != slots {
        return Ok(None);
    }
    let Some(next) = with_value(&text, slots[a].0, slots[b].1.to_owned())
        .and_then(|s| with_value(&s, slots[b].0, slots[a].1.to_owned()))
    else {
        return Ok(None);
    };
    let Some(cfg) = parse(&next) else {
        return Ok(None);
    };
    write_atomic(&path, &next)?;
    Ok(Some(cfg))
}

#[test]
fn profiles_and_flows_keep_separate_layouts() {
    let mut cfg = Config::default();
    let personal = cfg.general.layout().map(|(_, v)| v.to_owned());
    cfg.general.profile = "work".into();
    assert_ne!(cfg.general.layout().map(|(_, v)| v.to_owned()), personal);
    cfg.general.work_left = "hide".into();
    cfg.general.profile = "personal".into();
    assert_eq!(cfg.general.layout().map(|(_, v)| v.to_owned()), personal);
    assert!(Flow::choices(&cfg).contains_key("Deep work"));
    assert!(!Flow {
        focus_minutes: 181,
        ..Flow::default()
    }
    .valid());
}
