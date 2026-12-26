//! The settings table: every row of the settings pane and window, and the notes that explain them.

use super::*;

pub(super) type Choice = (&'static str, Val);

/// One line of settings: a switch, a few steps, or the opacity slider.
pub enum Row {
    Switch(&'static str, &'static str, bool),
    /// Steps; the the last is the value in the file, and how it reads, when it is none of them (numbers only).
    Pick(
        &'static str,
        &'static str,
        Vec<Choice>,
        usize,
        Option<(String, Val)>,
    ),
    /// Steps plus a last "Custom" segment for a value only `config.toml` can hold: the
    /// segment opens the file with a note (`Action::EditConfig(hint)`). `String` is what the
    /// file holds when it is none of the steps (shown beside the label), empty otherwise.
    PickCustom(
        &'static str,
        &'static str,
        Vec<Choice>,
        usize,
        &'static str,
        String,
    ),
    /// Pill opacity slider, current value.
    Opacity(f32),
    /// Glow strength slider, current value (0 to `GLOW_MAX`), and whether the glow is on (the
    /// slider is dimmed while it is off).
    Glow(f32, bool),
    /// The custom skin's hue (0..1), under the skin discs while the skin is a colour of its own.
    Hue(f32, f32),
    /// The custom skin's vividness (0..1), with its hue.
    Vivid(f32, f32),
    /// A global hotkey: label, key, the chord ("" = off), whether another app has it, and
    /// whether the window is waiting for a new chord for it.
    Hotkey(&'static str, &'static str, String, bool, bool),
}

impl Row {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Row::Switch(l, ..) | Row::Pick(l, ..) | Row::PickCustom(l, ..) | Row::Hotkey(l, ..) => {
                l
            }
            Row::Opacity(_) => "Pill opacity when open",
            Row::Glow(..) => "Glow strength",
            Row::Hue(..) => "Skin colour",
            Row::Vivid(..) => "Skin vividness",
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            Row::Switch(_, k, _)
            | Row::Pick(_, k, ..)
            | Row::PickCustom(_, k, ..)
            | Row::Hotkey(_, k, ..) => k,
            Row::Opacity(_) => "general.pill_opacity",
            Row::Glow(..) => "general.glow_strength",
            Row::Hue(..) => "general.skin_hue",
            Row::Vivid(..) => "general.skin_vivid",
        }
    }

    /// Where the value sits, to compare with the default's.
    pub(super) fn at(&self) -> f32 {
        match self {
            Row::Switch(_, _, on) => *on as u8 as f32,
            Row::Pick(_, "general.idle_opacity", _, _, Some((_, Val::F(v)))) => 10.0 + *v as f32,
            Row::Pick(_, _, _, i, off) => *i as f32 + if off.is_none() { 0.0 } else { 0.5 },
            Row::PickCustom(_, _, _, i, ..) => *i as f32,
            Row::Opacity(v) | Row::Glow(v, _) | Row::Hue(v, _) | Row::Vivid(v, _) => *v,
            Row::Hotkey(_, _, spec, ..) => !spec.is_empty() as u8 as f32,
        }
    }

    /// The action that writes this row's value as it is shown (for a default, the reset).
    pub fn set_action(&self) -> Option<Action> {
        match self {
            Row::Switch(_, k, on) => Some(Action::Set(k, Val::B(*on))),
            Row::Pick(_, k, _, _, Some((_, v))) => Some(Action::Set(k, *v)),
            Row::Pick(_, k, o, i, None) | Row::PickCustom(_, k, o, i, ..) => {
                o.get(*i).map(|(_, v)| Action::Set(k, *v))
            }
            Row::Opacity(v) => Some(Action::Set("general.pill_opacity", Val::F(*v as f64))),
            Row::Glow(v, _) => Some(Action::Set("general.glow_strength", Val::F(*v as f64))),
            // Not settings of their own: they write `skin` (see `Action::SkinColor`).
            Row::Hue(..) | Row::Vivid(..) => None,
            // Only "off" is a static value (it is the reset); a chord is written as text.
            Row::Hotkey(_, k, spec, ..) => spec.is_empty().then_some(Action::Set(k, Val::S(""))),
        }
    }
}

/// A titled run of rows, as built row by row (`regroup` turns these into the cards).
struct Raw {
    name: &'static str,
    rows: Vec<Row>,
}

/// A card of the settings window: a title and its rows. `groups` says, row by row, which small
/// sub-heading the row sits under ("" for none).
pub struct Section {
    pub name: &'static str,
    pub rows: Vec<Row>,
    pub groups: Vec<&'static str>,
}

/// The settings cards, and which of the table's runs go into each (run, sub-heading), in order.
const CARDS: [(&str, &[(&str, &str)]); 6] = [
    ("Look and feel", &[("Look and feel", "")]),
    ("Home and focus", &[("Home and focus", "")]),
    ("General", &[("Behaviour", "")]),
    ("Hotkeys", &[("Hotkeys", "")]),
    (
        "Panes",
        &[
            ("Panes", "Show and order"),
            ("Media", "Music"),
            ("Clipboard", "Clipboard"),
            ("Inbox history", "Inbox history"),
            ("Ask (local AI)", "Ask (local AI)"),
            ("Timer", "Timer"),
            ("AI agents", "Coding agents"),
            ("Shelf", "Shelf"),
            ("Ports and terminal", "Ports and terminal"),
        ],
    ),
    (
        "Alerts and reminders",
        &[
            ("Alerts", "Alerts"),
            ("Notifications", "Notification rules"),
            ("Moments", "Devices"),
            ("Breaks", "Reminders"),
        ],
    ),
];

const HOME_CHOICES: &[(&str, &str)] = &[
    ("Mic", "mic"),
    ("Awake", "awake"),
    ("Search", "search"),
    ("Timer", "timer"),
    ("Hide", "hide"),
];

/// Settings that are tuning, not everyday switches: each card folds them behind "More settings"
/// (search and the card's own toggle still show them).
const RARE: &[&str] = &[
    "general.idle_width",
    "general.compact_minimal",
    "general.compact_music_indicator",
    "general.hover_delay_ms",
    "general.open_on",
    "general.collapse_delay_ms",
    "general.animation",
    "general.glow_strength",
    "general.adaptive_glow",
    "general.remember_panel",
    "general.pin_button",
    "general.quiet_hours",
    "general.monitor",
    "general.finish_peek_secs",
    "general.hide_from_capture",
    "media.lyrics_live",
    "clipboard.expire_secs",
    "clipboard.clear_when_emptied",
    "ai.keep_alive",
    "timer.break_min",
    "timer.long_break_min",
    "timer.rounds",
    "general.task_rows",
    "agent.quiet_after_secs",
    "shelf.max_items",
    "shelf.screenshot_secs",
    "shelf.remove_after_drag",
    "ports.poll_secs",
    "shell.threshold_ms",
    "calendar.lead_min",
    "hog.cpu_pct",
    "hog.mem_mb",
    "hog.secs",
];

/// True for a row the card hides until "More settings" is opened.
pub fn is_rare(key: &str) -> bool {
    RARE.contains(&key)
}

/// Gather the table's runs into the settings cards.
fn regroup(mut raw: Vec<Raw>) -> Vec<Section> {
    let mut cards = Vec::new();
    for (name, parts) in CARDS {
        let (mut rows, mut groups) = (Vec::new(), Vec::new());
        for (src, group) in parts {
            if let Some(i) = raw.iter().position(|r| r.name == *src) {
                let r = raw.remove(i);
                groups.extend(std::iter::repeat_n(*group, r.rows.len()));
                rows.extend(r.rows);
            }
        }
        if !rows.is_empty() {
            cards.push(Section { name, rows, groups });
        }
    }
    cards
}

/// Every setting that is a switch, a slider or a short list of steps. Lists and text
/// (allow / deny lists, ports, hotkey, folders) stay in config.toml.
pub fn settings_table(c: &Config) -> Vec<Section> {
    regroup(raw_table(c))
}

pub(super) fn pick_s(
    label: &'static str,
    key: &'static str,
    opts: &[(&'static str, &'static str)],
    cur: &str,
) -> Row {
    let i = opts.iter().position(|(_, v)| *v == cur).unwrap_or(0);
    Row::Pick(
        label,
        key,
        opts.iter().map(|(n, v)| (*n, Val::S(v))).collect(),
        i,
        None,
    )
}

/// `pick_s` with a trailing "Custom" segment (see `Row::PickCustom`).
pub(super) fn pick_s_custom(
    label: &'static str,
    key: &'static str,
    opts: &[(&'static str, &'static str)],
    cur: &str,
    hint: &'static str,
) -> Row {
    let found = opts.iter().position(|(_, v)| *v == cur);
    let custom = if found.is_none() {
        cur.to_string()
    } else {
        String::new()
    };
    Row::PickCustom(
        label,
        key,
        opts.iter().map(|(n, v)| (*n, Val::S(v))).collect(),
        found.unwrap_or(opts.len()),
        hint,
        custom,
    )
}

pub(super) fn is_numeric(opts: &[Choice]) -> bool {
    matches!(opts.first(), Some((_, Val::I(_) | Val::F(_))))
}

pub(super) fn row_label_opacity() -> &'static str {
    "Pill opacity when open"
}

/// Where the glow slider ends (2.5x the original glow).
pub const GLOW_MAX: f32 = 2.5;

/// The unit a number in `config.toml` is in, from the end of its key.
pub(super) fn unit(key: &str) -> &'static str {
    match key {
        k if k.ends_with("_ms") => " ms",
        k if k.ends_with("secs") => " s",
        k if k.ends_with("_min") => " min",
        k if k.ends_with("_mb") => " MB",
        k if k.ends_with("_pct") => "%",
        _ => "",
    }
}

pub(super) fn label_key(key: &str) -> &str {
    key.rsplit('.').next().unwrap_or(key)
}

/// What a setting does, for the hover note and the note "Custom" writes above the key. Empty
/// for a setting whose label says it all.
pub fn help(key: &str) -> &'static str {
    match key {
        "general.after_focus" => "When Focus finishes, Take a break returns to Personal and turns off Keep Awake.",
        "general.profile" => "Each profile saves its own Home tiles. Drag one tile onto another to swap them.",
        "general.work_left" | "general.work_middle" | "general.work_right" | "general.gaming_left" | "general.gaming_middle" | "general.gaming_right" | "general.home_left" | "general.home_middle" | "general.home_right" => "Choose a Home tile. Repeated tiles appear once. Hiding all three leaves Search.",
        "general.theme" => "Dark, light, or follow the Windows color mode.",
        "general.hover_delay_ms" => "How long the pointer must rest on the pill before it opens. Instant opens at once.",
        "general.open_on" => "Hover opens the pill when you rest the pointer on it; Click waits for a click.",
        "general.collapse_delay_ms" => "How long the pill stays open after the pointer leaves it.",
        "general.pill_opacity" => "Controls transparency without changing the skin colour. Choose 100% to hide the desktop behind the pill.",
        "general.idle_opacity" => "Same as open follows the opacity slider. For a custom value, set idle_opacity from 0.2 to 1.0 in config.toml.",
        "general.pill_scale" => "Scales the whole pill and its panels (1.0 is normal).",
        "general.animation" => "Speed of the open and close animation.",
        "general.hotkey" => "A key combination that opens the pill from any app, to use it with the keyboard. Click, then press the keys; Backspace turns it off.",
        "general.monitor_hotkey" => "A key combination that moves the pill to the next screen. Click, then press the keys; Backspace turns it off.",
        "general.note_hotkey" => "A key combination that opens Notes with the cursor ready, from any app. The Notes pane has to be on.",
        "general.capture_hotkey" => "Open Search from any app with the note command ready to type.",
        "ai.hotkey" => "A key combination that opens Ask with the cursor ready, from any app. The Ask pane has to be on.",
        "general.glow" => "A colored glow around the pill's edge, in the color of what it shows. Off by default.",
        "general.glow_strength" => "How strong the glow is while it is on. 100% is the strongest the slider goes.",
        "general.skin_hue" => "The color of your own skin. Its code is written in config.toml as skin = \"#rrggbb\"; you can type one there.",
        "general.skin_vivid" => "How much color your skin has: low is nearly grey, high is the full color.",
        "general.adaptive_glow" => "Tints the glow with the colors of the album art that is playing.",
        "general.compact_music_indicator" => "Shows music alongside a task and timer on the collapsed pill.",
        "general.compact_minimal" => "Keeps the closed pill small. Timer and privacy indicators and urgent alerts stay visible.",
        "general.idle_width" => "Sets the width of the idle pill when it has room for its indicators.",
        "general.autostart" => "Starts Hytte when you sign in to Windows.",
        "general.start_panel" => "Which panel opens first: the last one you used, the busiest one, or Home.",
        "general.remember_panel" => "Keeps the last-used panel after Hytte restarts. Works with Panel on launch = Last used.",
        "general.pin_button" => "Adds a pin to the open pill. Pinned, it stays open until you unpin it.",
        "general.quiet_hours" => "No sounds between these hours. Custom lets you type your own times.",
        "general.fullscreen" => "What the pill does over a fullscreen or maximized window: shrink to a thin line, hide, or carry on as usual.",
        "general.monitor" => "Which screen the pill sits on: the primary one, the one with the active window, or the one under the cursor.",
        "general.finish_peek_secs" => "Opens the pill for a moment to show a task that finished or failed. Off keeps it closed.",
        "general.hide_from_capture" => "Keeps the pill out of screenshots, screen shares and recordings.",
        "general.add_to_path" => "Lets you run the hytte command from any terminal.",
        "general.check_updates" => "Checks the signed Hytte update feed once a day.",
        "general.auto_install_updates" => "Installs verified updates and restarts Hytte while your PC is idle.",
        "timer.focus_dnd" => "Turns on Windows Do Not Disturb during a focus session and puts it back afterwards.",
        "breaks.eyes_min" => "Every so often, a card asks you to look 20 feet away for 20 seconds.",
        "breaks.stretch_min" => "A card suggests standing up to stretch.",
        "breaks.water_min" => "A card reminds you to drink some water.",
        "media.lyrics_live" => "Highlights the line being sung when the lyrics are timed. Off shows the words to scroll through.",
        "media.lyrics" => "Shows the words of the song that is playing. Looking them up sends the song title and artist to lrclib.net.",
        "general.skin" => "The colours of the pill: Obsidian is pure black in dark mode; Accent follows your Windows accent colour; Custom is a colour you choose.",
        "panes.home" => "The Quick controls are the home pane and always show. You can move them.",
        "panes.media" => "Shows the Music pane while something plays.",
        "panes.shelf" => "Shows the Shelf while it holds files.",
        "panes.tasks" => "Shows terminal tasks and dev servers in the tab strip.",
        "panes.timer" => "Shows Timer in pane navigation.",
        "panes.power" => "Shows the Battery pane when the PC has a battery.",
        "clipboard.history" => "Shows your last copied texts under the shelf tiles, to copy back. Off by default. Kept only in memory, forgotten on lock, sleep and switch-off, and never texts that look like passwords or come from a password manager. Windows has its own history on Win+V.",
        "shelf.shelve_copied" => "Files you copy (Ctrl+C, not cut) in Explorer go on the shelf by reference. Off by default.",
        "moments.bluetooth" => "A short card with the name (and battery, if it reports one) when earbuds, a mouse or a keyboard connects.",
        "moments.privacy" => "A three-second card naming the app that starts using the camera or microphone. Not during Focus or quiet hours.",
        "panes.agents" => "Lists Claude Code, Codex and other coding agents in their own pane, apart from terminal tasks.",
        "panes.notes" => "Shows the Notes pane in the tab strip. Off by default.",
        "panes.inbox_history" => "Keeps recent Inbox activity on this PC for seven days.",
        "panes.inbox_keep_errors" => "Also saves masked command error output when Inbox history is on.",
        "panes.todo" => "Shows the To-do pane in the tab strip. Off by default.",
        "panes.weather" => "Shows the Weather pane in the tab strip.",
        "panes.ask" => "Shows the Ask pane in the tab strip. Off by default. It appears only while Ask is switched on under Ask (local AI).",
        "ai.enabled" => "Ask a small model that runs on your own PC through Ollama, and use Explain, Summarise and Shorten on a clip, a shelf file or a failed command. On by default, and quiet until you open the tab. Nothing leaves this PC: only Ollama on this machine is contacted, and nothing is written to disk. Install Ollama from ollama.com; Hytte can have it download the model.",
        "ai.model" => "Which model answers. qwen3:1.7b is small (1.4 GB) and good enough to explain an error; qwen3:0.6b is smaller and weaker. Custom: any model you have pulled (gemma3:1b, llama3.2 and so on), in config.toml under [ai] model.",
        "ai.keep_alive" => "How long Ollama keeps the model in memory after a question. Shorter frees memory sooner; longer answers the next question faster.",
        "timer.sound" => "Plays a short chime when a timer or focus round ends.",
        "timer.break_min" => "Length of the short break between focus rounds, in minutes.",
        "timer.long_break_min" => "Length of the longer break after several focus rounds, in minutes.",
        "timer.rounds" => "How many focus rounds run before a long break.",
        "general.task_rows" => "How many terminal and agent tasks show before the list scrolls.",
        "agent.sound" => "Plays a sound when an AI agent is waiting for your answer.",
        "agent.quiet_after_secs" => "A working agent that has said nothing for this long shows quiet in grey. Only a label, with no sound or alert: a long model call or test run is normal.",
        "shelf.mode" => "Link keeps a pointer to the original file; Copy stores its own copy on the shelf.",
        "shelf.max_items" => "The most items the shelf holds; the oldest drops off first.",
        "shelf.persist" => "Keeps shelf items after Hytte restarts.",
        "shelf.screenshot_secs" => "How long a screenshot stays on the shelf, in seconds. Keep never removes it.",
        "shelf.remove_after_drag" => "Takes an item off the shelf once you have dragged it out.",
        "shelf.screenshots" => "Adds new screenshots (Win+Shift+S, Print Screen) to the shelf.",
        "notifications.presentation" => "Routes ordinary interruptions to the Inbox during presentations. Live approvals and timer alarms still appear.",
        "downloads.enabled" => "Shows a card when a file finishes downloading.",
        "calendar.enabled" => "Warns shortly before an event in your Windows calendar starts.",
        "calendar.lead_min" => "How many minutes before an event the warning appears.",
        "hog.enabled" => "Alerts when one app keeps using a lot of CPU or memory.",
        "hog.cpu_pct" => "CPU use that counts as heavy, in percent.",
        "hog.mem_mb" => "Memory use that counts as heavy, in megabytes.",
        "hog.secs" => "How long the usage must last before you are alerted, in seconds.",
        "ports.show_all" => "Lists every program listening on a port, not only likely dev servers.",
        "ports.poll_secs" => "How often the ports list refreshes while it is open, in seconds.",
        "shell.threshold_ms" => "Terminal commands that run longer than this show up as tasks, in milliseconds.",
        _ => "",
    }
}

/// Whole-number steps; the one nearest to what the file says is lit.
pub(super) fn pick_i(
    label: &'static str,
    key: &'static str,
    opts: &[(&'static str, i64)],
    cur: i64,
) -> Row {
    let i = (0..opts.len())
        .min_by_key(|&i| (opts[i].1 - cur).abs())
        .unwrap_or(0);
    Row::Pick(
        label,
        key,
        opts.iter().map(|(n, v)| (*n, Val::I(*v))).collect(),
        i,
        (opts[i].1 != cur).then(|| (format!("{cur}{}", unit(label_key(key))), Val::I(cur))),
    )
}

pub(super) fn pick_f(
    label: &'static str,
    key: &'static str,
    opts: &[(&'static str, f64)],
    cur: f64,
) -> Row {
    let d = |i: usize| (opts[i].1 - cur).abs();
    let i = (0..opts.len())
        .min_by(|&a, &b| d(a).total_cmp(&d(b)))
        .unwrap_or(0);
    Row::Pick(
        label,
        key,
        opts.iter().map(|(n, v)| (*n, Val::F(*v))).collect(),
        i,
        ((opts[i].1 - cur).abs() >= 1e-3)
            .then(|| (format!("{}", (cur * 100.0).round() / 100.0), Val::F(cur))),
    )
}

fn raw_table(c: &Config) -> Vec<Raw> {
    let (g, sh) = (&c.general, &c.shelf);
    let sw = Row::Switch;
    let mut table = vec![
        Raw {
            name: "Look and feel",
            rows: vec![
                pick_s(
                    "Color theme",
                    "general.theme",
                    &[("Dark", "dark"), ("Light", "light"), ("System", "auto")],
                    &g.theme,
                ),
                skin_row(&g.skin),
                pick_i(
                    "Wait before opening on hover",
                    "general.hover_delay_ms",
                    &[("Instant", 0), ("0.2s", 200), ("0.5s", 500), ("1s", 1000)],
                    g.hover_delay_ms as i64,
                ),
                pick_s(
                    "How the pill opens",
                    "general.open_on",
                    &[("Hover", "hover"), ("Click", "click")],
                    &g.open_on,
                ),
                pick_i(
                    "Wait before closing",
                    "general.collapse_delay_ms",
                    &[("0.1s", 100), ("0.3s", 300), ("0.6s", 600), ("1s", 1000)],
                    g.collapse_delay_ms as i64,
                ),
                Row::Opacity(g.pill_opacity),
                pick_f(
                    "Opacity when idle",
                    "general.idle_opacity",
                    &[("Same as open", 0.0), ("100%", 1.0), ("50%", 0.5)],
                    g.idle_opacity as f64,
                ),
                pick_f(
                    "Pill size",
                    "general.pill_scale",
                    &[
                        ("Small", 0.85),
                        ("Normal", 1.0),
                        ("Large", 1.2),
                        ("XL", 1.4),
                    ],
                    g.pill_scale as f64,
                ),
                pick_s(
                    "Animation speed",
                    "general.animation",
                    &[("Slow", "calm"), ("Normal", "normal"), ("Fast", "snappy")],
                    &g.animation,
                ),
                sw("Glow around the pill", "general.glow", g.glow),
                Row::Glow(g.glow_strength, g.glow),
                sw(
                    "Tint glow from album art",
                    "general.adaptive_glow",
                    g.adaptive_glow,
                ),
                sw(
                    "Show music with tasks and timers",
                    "general.compact_music_indicator",
                    g.compact_music_indicator,
                ),
                sw(
                    "Minimal collapsed pill",
                    "general.compact_minimal",
                    g.compact_minimal,
                ),
                pick_i(
                    "Idle pill width",
                    "general.idle_width",
                    &[("Narrow", 96), ("Normal", 120), ("Wide", 176)],
                    i64::from(g.idle_width),
                ),
            ],
        },
        Raw {
            name: "Home and focus",
            rows: vec![
                pick_s(
                    "Home profile",
                    "general.profile",
                    &[
                        ("Personal", "personal"),
                        ("Work", "work"),
                        ("Gaming", "gaming"),
                    ],
                    &g.profile,
                ),
                pick_s("Home left", g.layout()[0].0, HOME_CHOICES, g.layout()[0].1),
                pick_s(
                    "Home middle",
                    g.layout()[1].0,
                    HOME_CHOICES,
                    g.layout()[1].1,
                ),
                pick_s("Home right", g.layout()[2].0, HOME_CHOICES, g.layout()[2].1),
                pick_s(
                    "After focus",
                    "general.after_focus",
                    &[("No flow", ""), ("Take a break", "Take a break")],
                    &g.after_focus,
                ),
            ],
        },
        Raw {
            name: "Behaviour",
            rows: vec![
                sw("Start Hytte with Windows", "general.autostart", g.autostart),
                pick_s(
                    "Panel shown on launch",
                    "general.start_panel",
                    &[("Last used", "last"), ("Busiest", "auto"), ("Home", "home")],
                    &g.start_panel,
                ),
                sw(
                    "Remember last panel after restart",
                    "general.remember_panel",
                    g.remember_panel,
                ),
                sw(
                    "Show a pin button on the open pill",
                    "general.pin_button",
                    g.pin_button,
                ),
                pick_s_custom(
                    "Mute sounds during quiet hours",
                    "general.quiet_hours",
                    &[
                        ("Off", ""),
                        ("Night", "22:00-07:00"),
                        ("Late", "00:00-08:00"),
                        ("Work", "09:00-17:00"),
                    ],
                    &g.quiet_hours,
                    "general.quiet_hours",
                ),
                pick_s(
                    "When an app is fullscreen",
                    "general.fullscreen",
                    &[("Thin line", "line"), ("Hide", "hide"), ("Show", "off")],
                    &g.fullscreen,
                ),
                pick_s(
                    "Show the pill on screen",
                    "general.monitor",
                    &[
                        ("Main", "primary"),
                        ("With app", "active"),
                        ("Cursor", "cursor"),
                    ],
                    &g.monitor,
                ),
                pick_i(
                    "Open the pill when a task ends",
                    "general.finish_peek_secs",
                    &[("Off", 0), ("3 s", 3), ("5 s", 5), ("10 s", 10)],
                    g.finish_peek_secs as i64,
                ),
                sw(
                    "Hide pill from screenshots and recordings",
                    "general.hide_from_capture",
                    g.hide_from_capture,
                ),
                sw(
                    "Run hytte from any terminal (PATH)",
                    "general.add_to_path",
                    g.add_to_path,
                ),
                sw(
                    "Check for updates automatically",
                    "general.check_updates",
                    g.check_updates,
                ),
                sw(
                    "Install updates automatically",
                    "general.auto_install_updates",
                    g.auto_install_updates,
                ),
            ],
        },
        Raw {
            name: "Hotkeys",
            rows: vec![
                hotkey_row("Open the pill", "general.hotkey", &g.hotkey),
                hotkey_row(
                    "Move to the next screen",
                    "general.monitor_hotkey",
                    &g.monitor_hotkey,
                ),
                hotkey_row("Open Notes", "general.note_hotkey", &g.note_hotkey),
                hotkey_row("Search Hytte", "general.search_hotkey", &g.search_hotkey),
                hotkey_row("Quick capture", "general.capture_hotkey", &g.capture_hotkey),
                hotkey_row("Open Ask", "ai.hotkey", &c.ai.hotkey),
            ],
        },
        Raw {
            name: "Media",
            rows: vec![
                sw("Show lyrics", "media.lyrics", c.media.lyrics),
                sw(
                    "Follow the song live",
                    "media.lyrics_live",
                    c.media.lyrics_live,
                ),
            ],
        },
        Raw {
            name: "Inbox history",
            rows: vec![
                sw(
                    "Keep Inbox history for seven days",
                    "panes.inbox_history",
                    c.panes.inbox_history,
                ),
                sw(
                    "Save masked command errors in history",
                    "panes.inbox_keep_errors",
                    c.panes.inbox_keep_errors,
                ),
            ],
        },
        Raw {
            name: "Clipboard",
            rows: vec![
                sw(
                    "Keep a short clipboard history",
                    "clipboard.history",
                    c.clipboard.history,
                ),
                pick_i(
                    "Forget a clip after",
                    "clipboard.expire_secs",
                    &[
                        ("30 s", 30),
                        ("2 min", 120),
                        ("10 min", 600),
                        ("Lock or sleep", 0),
                    ],
                    c.clipboard.expire_secs as i64,
                ),
                sw(
                    "Forget them when the clipboard is emptied",
                    "clipboard.clear_when_emptied",
                    c.clipboard.clear_when_emptied,
                ),
            ],
        },
        Raw {
            name: "Ask (local AI)",
            rows: vec![
                sw(
                    "Ask a model on this PC (Ollama)",
                    "ai.enabled",
                    c.ai.enabled,
                ),
                pick_s_custom(
                    "Model",
                    "ai.model",
                    &[("qwen3 1.7B", "qwen3:1.7b"), ("qwen3 0.6B", "qwen3:0.6b")],
                    &c.ai.model,
                    "ai.model",
                ),
                pick_s(
                    "Keep it in memory",
                    "ai.keep_alive",
                    &[("1 min", "1m"), ("2 min", "2m"), ("10 min", "10m")],
                    &c.ai.keep_alive,
                ),
            ],
        },
        Raw {
            name: "Moments",
            rows: vec![
                sw(
                    "Bluetooth device connects",
                    "moments.bluetooth",
                    c.moments.bluetooth,
                ),
                sw(
                    "Camera or microphone starts",
                    "moments.privacy",
                    c.moments.privacy,
                ),
            ],
        },
        Raw {
            name: "Breaks",
            rows: vec![
                pick_i(
                    "Eye break (20-20-20)",
                    "breaks.eyes_min",
                    &[("Off", 0), ("20 min", 20), ("30 min", 30)],
                    c.breaks.eyes_min as i64,
                ),
                pick_i(
                    "Stretch reminder",
                    "breaks.stretch_min",
                    &[("Off", 0), ("30 min", 30), ("60 min", 60), ("90 min", 90)],
                    c.breaks.stretch_min as i64,
                ),
                pick_i(
                    "Water reminder",
                    "breaks.water_min",
                    &[("Off", 0), ("45 min", 45), ("60 min", 60), ("90 min", 90)],
                    c.breaks.water_min as i64,
                ),
            ],
        },
        Raw {
            name: "Panes",
            rows: crate::ui_state::Panel::arranged(&c.panes.order)
                .into_iter()
                // Only the script panes that exist: those of `config.toml` and approved packs.
                .filter(|p| match p {
                    crate::ui_state::Panel::Script(i) => {
                        (*i as usize) < script_names().len().max(c.script_panes().len())
                    }
                    _ => true,
                })
                .map(|p| pane_switch(p, &c.panes))
                .collect(),
        },
        Raw {
            name: "Timer",
            rows: vec![
                sw(
                    "Play a chime when the timer ends",
                    "timer.sound",
                    c.timer.sound,
                ),
                sw(
                    "Do Not Disturb during focus",
                    "timer.focus_dnd",
                    c.timer.focus_dnd,
                ),
                pick_i(
                    "Short break length",
                    "timer.break_min",
                    &[("3 min", 3), ("5 min", 5), ("10 min", 10)],
                    c.timer.break_min as i64,
                ),
                pick_i(
                    "Long break length",
                    "timer.long_break_min",
                    &[
                        ("10 min", 10),
                        ("15 min", 15),
                        ("20 min", 20),
                        ("30 min", 30),
                    ],
                    c.timer.long_break_min as i64,
                ),
                pick_i(
                    "Focus rounds before a long break",
                    "timer.rounds",
                    &[("2", 2), ("3", 3), ("4", 4), ("6", 6)],
                    c.timer.rounds as i64,
                ),
            ],
        },
        Raw {
            name: "AI agents",
            rows: vec![
                pick_i(
                    "Task rows shown before scrolling",
                    "general.task_rows",
                    &[("3", 3), ("4", 4), ("6", 6), ("8", 8)],
                    g.task_rows as i64,
                ),
                sw(
                    "Sound when an AI agent needs you",
                    "agent.sound",
                    c.agent.sound,
                ),
                pick_i(
                    "Say a working agent is quiet after",
                    "agent.quiet_after_secs",
                    &[
                        ("Never", 0),
                        ("2 min", 120),
                        ("5 min", 300),
                        ("10 min", 600),
                    ],
                    c.agent.quiet_after_secs as i64,
                ),
            ],
        },
        Raw {
            name: "Shelf",
            rows: vec![
                pick_s(
                    "Shelf stores files as",
                    "shelf.mode",
                    &[("Link", "reference"), ("Copy", "copy")],
                    &sh.mode,
                ),
                pick_i(
                    "Most items on the shelf",
                    "shelf.max_items",
                    &[("6", 6), ("12", 12), ("24", 24), ("48", 48)],
                    sh.max_items as i64,
                ),
                sw("Keep the shelf after restart", "shelf.persist", sh.persist),
                pick_i(
                    "Remove screenshots after",
                    "shelf.screenshot_secs",
                    &[("Never", 0), ("30 s", 30), ("1 min", 60), ("5 min", 300)],
                    sh.screenshot_secs as i64,
                ),
                sw(
                    "Remove an item after dragging it out",
                    "shelf.remove_after_drag",
                    sh.remove_after_drag,
                ),
                sw(
                    "Add new screenshots to the shelf",
                    "shelf.screenshots",
                    sh.screenshots,
                ),
                sw(
                    "Put files I copy with Ctrl+C on the shelf",
                    "shelf.shelve_copied",
                    sh.shelve_copied,
                ),
            ],
        },
        Raw {
            name: "Notifications",
            rows: {
                let options = [
                    ("Interrupt", "interrupt"),
                    ("Inbox", "inbox"),
                    ("Mute", "mute"),
                ];
                let n = &c.notifications;
                vec![
                    sw(
                        "Presentation mode",
                        "notifications.presentation",
                        n.presentation,
                    ),
                    pick_s(
                        "Successful tasks",
                        "notifications.completed",
                        &options,
                        n.completed.key(),
                    ),
                    pick_s(
                        "Failed tasks",
                        "notifications.failed",
                        &options,
                        n.failed.key(),
                    ),
                    pick_s(
                        "Finished downloads",
                        "notifications.downloads",
                        &options,
                        n.downloads.key(),
                    ),
                    pick_s(
                        "Resource warnings",
                        "notifications.resources",
                        &options,
                        n.resources.key(),
                    ),
                    pick_s(
                        "Meeting reminders",
                        "notifications.meetings",
                        &options,
                        n.meetings.key(),
                    ),
                    pick_s(
                        "To-do reminders",
                        "notifications.reminders",
                        &options,
                        n.reminders.key(),
                    ),
                ]
            },
        },
        Raw {
            name: "Alerts",
            rows: vec![
                sw(
                    "Notify when a download finishes",
                    "downloads.enabled",
                    c.downloads.enabled,
                ),
                sw(
                    "Warn before calendar events",
                    "calendar.enabled",
                    c.calendar.enabled,
                ),
                pick_i(
                    "Warn this long before an event",
                    "calendar.lead_min",
                    &[("2 min", 2), ("5 min", 5), ("10 min", 10), ("15 min", 15)],
                    c.calendar.lead_min as i64,
                ),
                sw("Alert on CPU or memory hogs", "hog.enabled", c.hog.enabled),
                pick_i(
                    "CPU level that counts as heavy",
                    "hog.cpu_pct",
                    &[("50%", 50), ("70%", 70), ("85%", 85), ("95%", 95)],
                    c.hog.cpu_pct as i64,
                ),
                pick_i(
                    "Memory level that counts as heavy",
                    "hog.mem_mb",
                    &[
                        ("0.5 GB", 512),
                        ("1 GB", 1024),
                        ("2 GB", 2048),
                        ("4 GB", 4096),
                    ],
                    c.hog.mem_mb as i64,
                ),
                pick_i(
                    "Only if it lasts at least",
                    "hog.secs",
                    &[("10 s", 10), ("30 s", 30), ("60 s", 60), ("2 min", 120)],
                    c.hog.secs as i64,
                ),
            ],
        },
        Raw {
            name: "Ports and terminal",
            rows: vec![
                sw(
                    "List every listening port",
                    "ports.show_all",
                    c.ports.show_all,
                ),
                pick_i(
                    "Refresh the ports list every",
                    "ports.poll_secs",
                    &[("2 s", 2), ("5 s", 5), ("10 s", 10), ("30 s", 30)],
                    c.ports.poll_secs as i64,
                ),
                pick_i(
                    "Show terminal commands slower than",
                    "shell.threshold_ms",
                    &[("1 s", 1000), ("3 s", 3000), ("5 s", 5000), ("10 s", 10000)],
                    c.shell.threshold_ms as i64,
                ),
            ],
        },
    ];
    // A skin of the user's own colour: its hue and vividness under the discs.
    if let Some(v) = crate::skin::parse_hex(&g.skin) {
        let (h, s) = crate::skin::hue_vivid(v);
        let look = &mut table[0].rows;
        let at = look
            .iter()
            .position(|r| r.key() == "general.skin")
            .map_or(0, |i| i + 1);
        look.splice(at..at, [Row::Hue(h, s), Row::Vivid(s, h)]);
    }
    table
}

fn hotkey_row(label: &'static str, key: &'static str, spec: &str) -> Row {
    let taken = !spec.trim().is_empty() && crate::config::hotkey_taken(key);
    Row::Hotkey(label, key, spec.trim().to_string(), taken, false)
}

/// The skin discs: the presets, then Custom (a colour of your own, `skin = "#rrggbb"`).
fn skin_row(cur: &str) -> Row {
    let mut row = pick_s(
        "Pill skin",
        "general.skin",
        &[
            ("Obsidian", "graphite"),
            ("Aurora", "aurora"),
            ("Ember", "ember"),
            ("Moss", "moss"),
            ("Dusk", "dusk"),
            ("Accent", "accent"),
            ("Custom", "custom"),
        ],
        cur,
    );
    if let Row::Pick(_, _, _, i, _) = &mut row {
        if crate::skin::Skin::from_name(cur) == crate::skin::Skin::Custom {
            *i = 6;
        }
    }
    row
}

/// The names of the panes in the script slots: `[[script_pane]]`s, then approved packs (what
/// `packs::effective` puts in the slots). The settings window sets it when it opens and after
/// each change, so building rows never scans the packs folder.
static SCRIPT_NAMES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn set_script_names(names: Vec<String>) {
    if let Ok(mut g) = SCRIPT_NAMES.lock() {
        *g = names;
    }
}

fn script_names() -> Vec<String> {
    SCRIPT_NAMES.lock().map(|g| g.clone()).unwrap_or_default()
}

/// A row's label is `&'static str`; a pane's name is kept for the life of the process, once per
/// distinct name (a dozen at most: twelve slots, names of at most 16 characters).
fn intern(s: &str) -> &'static str {
    static NAMES: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let Ok(mut g) = NAMES.lock() else {
        return "Script pane";
    };
    if let Some(n) = g.iter().find(|n| **n == s) {
        return n;
    }
    let n: &'static str = Box::leak(s.to_string().into_boxed_str());
    g.push(n);
    n
}

/// A pane's switch, labelled for the settings window (which adds the move arrows).
fn pane_switch(p: crate::ui_state::Panel, c: &crate::config::Panes) -> Row {
    use crate::ui_state::Panel::*;
    match p {
        Home => Row::Switch("Quick controls", "panes.home", true),
        Media => Row::Switch("Music", "panes.media", c.media),
        Shelf => Row::Switch("Shelf", "panes.shelf", c.shelf),
        Tasks => Row::Switch("Terminal tasks", "panes.tasks", c.tasks),
        Agents => Row::Switch("Coding agents", "panes.agents", c.agents),
        Timer => Row::Switch("Timer", "panes.timer", c.timer),
        Power => Row::Switch("Battery", "panes.power", c.power),
        Notes => Row::Switch("Notes", "panes.notes", c.notes),
        Todo => Row::Switch("To-do", "panes.todo", c.todo),
        Weather => Row::Switch("Weather", "panes.weather", c.weather),
        Ask => Row::Switch("Ask (local AI)", "panes.ask", c.ask),
        Inbox => Row::Switch("Inbox", "panes.inbox", c.inbox),
        Search | Projects => unreachable!("Opened from quick controls"),
        Script(i) => {
            let i = (i as usize).min(crate::ui_state::SCRIPT_SWITCH_KEYS.len() - 1);
            // A slot without a name (the settings window opened before the panes were read).
            let label = script_names().get(i).map_or("Custom pane", |n| intern(n));
            Row::Switch(
                label,
                crate::ui_state::SCRIPT_SWITCH_KEYS[i],
                c.script_on(i),
            )
        }
    }
}

#[cfg(test)]
mod pane_name_tests {
    use super::*;

    /// A pack's pane gets a row under its own name (the config has no `[[script_pane]]`).
    #[test]
    fn script_slots_are_listed_by_name_including_packs() {
        set_script_names(vec!["Disks".into(), "Bin".into()]);
        let t = settings_table(&Config::default());
        set_script_names(vec![]);
        let panes = t.iter().find(|s| s.name == "Panes").unwrap();
        let labels: Vec<&str> = panes
            .rows
            .iter()
            .filter_map(|r| match r {
                Row::Switch(l, k, _) if k.starts_with("panes.script") => Some(*l),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["Disks", "Bin"]);
    }
}

#[cfg(test)]
mod card_tests {
    use super::*;

    #[test]
    fn idle_opacity_tracks_open_only_when_linked() {
        let mut g = Config::default().general;
        assert_eq!(g.body_opacity(false), 0.95);
        assert_eq!(g.body_opacity(true), 0.95);
        g.pill_opacity = 0.62;
        assert_eq!(g.body_opacity(true), 0.62);
        g.pill_opacity = 0.9;
        assert_eq!(g.body_opacity(true), 0.9);
        for opacity in [1.0, 0.5, 0.75] {
            g.idle_opacity = opacity;
            assert_eq!(g.body_opacity(true), opacity);
            assert_eq!(g.body_opacity(false), 0.9);
        }
    }

    #[test]
    fn cards_hold_every_row_once() {
        let c = Config::default();
        let raw_rows: usize = raw_table(&c).iter().map(|r| r.rows.len()).sum();
        let cards = settings_table(&c);
        let names: Vec<&str> = cards.iter().map(|s| s.name).collect();
        assert_eq!(
            names,
            [
                "Look and feel",
                "Home and focus",
                "General",
                "Hotkeys",
                "Panes",
                "Alerts and reminders"
            ]
        );
        assert_eq!(cards.iter().map(|s| s.rows.len()).sum::<usize>(), raw_rows);
        for s in &cards {
            assert_eq!(s.rows.len(), s.groups.len(), "{}", s.name);
        }
        // Every run of the table is in some card (a renamed run would silently vanish).
        let used: Vec<&str> = CARDS
            .iter()
            .flat_map(|(_, p)| p.iter().map(|x| x.0))
            .collect();
        for r in raw_table(&c) {
            assert!(used.contains(&r.name), "{} is in no card", r.name);
        }
    }

    #[test]
    fn the_rare_list_names_real_rows_and_never_empties_a_card() {
        let c = Config::default();
        let cards = settings_table(&c);
        let keys: Vec<&str> = cards
            .iter()
            .flat_map(|s| s.rows.iter().map(|r| r.key()))
            .collect();
        for k in RARE {
            assert!(keys.contains(k), "{k} is not a setting");
        }
        for s in &cards {
            let rare = s.rows.iter().filter(|r| is_rare(r.key())).count();
            assert!(rare < s.rows.len(), "{} would show nothing", s.name);
        }
        let hidden = keys.iter().filter(|k| is_rare(k)).count();
        assert!(
            hidden * 4 >= keys.len(),
            "folding should hide a real share ({hidden}/{})",
            keys.len()
        );
    }

    #[test]
    fn the_hotkeys_and_pane_switches_are_never_folded() {
        let c = Config::default();
        for s in settings_table(&c) {
            for r in &s.rows {
                if matches!(r, Row::Hotkey(..)) || r.key().starts_with("panes.") {
                    assert!(!is_rare(r.key()), "{}", r.key());
                }
            }
        }
    }
}
