//! First-run actions, replayable from Settings.
//! `%APPDATA%\Hytte\welcome` remembers that the tour was finished or skipped.

use std::sync::atomic::{AtomicBool, Ordering};

/// What the marker file holds.
const SEEN: &str = "seen";

/// No `config.toml` (or an empty one) when Hytte started: a fresh install.
static FRESH: AtomicBool = AtomicBool::new(false);

/// Note at start, before the config is first written, whether this is a fresh install.
pub fn note_start(config_text: Option<&str>) {
    FRESH.store(
        config_text.is_none_or(|t| t.trim().is_empty()),
        Ordering::Relaxed,
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tour {
    /// A fresh install: what Hytte does.
    Intro,
}

/// Which tour to show: only a fresh install that hasn't seen it (`seen` is the marker's text).
pub fn which(fresh: bool, seen: Option<&str>) -> Option<Tour> {
    (fresh && seen.is_none()).then_some(Tour::Intro)
}

fn marker() -> std::path::PathBuf {
    crate::config::data_dir().join("welcome")
}

/// The tour waiting to be shown at this start, if any.
pub fn pending() -> Option<Tour> {
    let seen = std::fs::read_to_string(marker()).ok();
    which(FRESH.load(Ordering::Relaxed), seen.as_deref())
}

/// The tour was finished or skipped: don't show it again.
pub fn finish() {
    let _ = std::fs::write(marker(), SEEN);
}

pub const STEPS: usize = 4;
pub const SHELF: usize = 2;
pub const SHORTCUT: usize = 3;

/// The sample uses an ordinary result chip without recording a task or Inbox outcome.
pub fn chip(
    _tour: Tour,
    step: usize,
    hotkey: &str,
    now: std::time::Instant,
) -> crate::ui_state::Chip {
    use crate::ui_state::{Chip, ChipAction, Tone};
    let (text, tone, extra): (&str, Tone, Vec<(&str, ChipAction)>) = match step {
        0 => (
            "Welcome to Hytte\nChoose something to try.",
            Tone::Info,
            vec![
                ("See demo", ChipAction::Welcome(1)),
                ("Try Shelf", ChipAction::Welcome(SHELF)),
                ("Start timer", ChipAction::WelcomeTimer),
                ("Skip", ChipAction::WelcomeSkip),
            ],
        ),
        1 => (
            "Sample result · Build finished\nReal task results can go straight to Inbox.",
            Tone::Done,
            vec![
                ("Continue", ChipAction::Welcome(SHORTCUT)),
                ("Skip", ChipAction::WelcomeSkip),
            ],
        ),
        SHELF => (
            "Try the Shelf\nDrag a file onto the pill to keep it nearby.",
            Tone::Info,
            vec![
                ("Continue", ChipAction::Welcome(SHORTCUT)),
                ("Skip", ChipAction::WelcomeSkip),
            ],
        ),
        _ => (
            if hotkey.is_empty() {
                "Open Search from anywhere\nSet a shortcut, or open Search from Home."
            } else {
                "Search is ready\nUse your shortcut, or open Search from Home."
            },
            Tone::Info,
            if hotkey.is_empty() {
                vec![
                    ("Shortcut settings", ChipAction::WelcomeHotkeys),
                    ("Done", ChipAction::WelcomeSkip),
                ]
            } else {
                vec![("Done", ChipAction::WelcomeSkip)]
            },
        ),
    };
    let mut chip = Chip::new(text, now);
    if step == SHORTCUT && !hotkey.is_empty() {
        chip.note = Some(hotkey.into());
    }
    chip.tone = tone;
    chip.hold = std::time::Duration::from_secs(120);
    chip.extra = extra
        .into_iter()
        .map(|(label, action)| (label.into(), action))
        .collect();
    chip
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_fresh_install_sees_the_tour_once() {
        assert_eq!(which(true, None), Some(Tour::Intro));
        assert_eq!(which(true, Some("seen")), None);
        assert_eq!(which(false, None), None, "an update shows nothing");
        assert_eq!(which(false, Some("1.7")), None);
    }

    #[test]
    fn a_fresh_install_is_one_without_settings() {
        note_start(None);
        assert!(FRESH.load(Ordering::Relaxed));
        note_start(Some("  \n"));
        assert!(FRESH.load(Ordering::Relaxed));
        note_start(Some("[general]\nskin = \"moss\"\n"));
        assert!(!FRESH.load(Ordering::Relaxed));
    }

    #[test]
    fn welcome_offers_an_action_and_only_suggests_an_unset_hotkey() {
        use crate::ui_state::ChipAction;
        let now = std::time::Instant::now();
        let first = chip(Tour::Intro, 0, "", now);
        assert!(first
            .extra
            .iter()
            .any(|(_, action)| *action == ChipAction::WelcomeTimer));
        let last = chip(Tour::Intro, SHORTCUT, "", now);
        assert_eq!(last.extra[0].1, ChipAction::WelcomeHotkeys);
        let configured = chip(Tour::Intro, SHORTCUT, "Ctrl+Alt+F9", now);
        assert_eq!(configured.extra.len(), 1);
    }
}
