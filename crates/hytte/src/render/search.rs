//! The command palette maps labels to existing pill actions.

use super::*;

mod calc;
mod currency;
mod units;
pub(crate) use currency::{Conversion, CurrencyError, CurrencyLookup, CurrencyQuery};

pub(crate) const PAGE: usize = 4;
const LIST_TOP: f32 = 87.0;
const ROW_HEIGHT: f32 = 39.0;
const FILTERS: [(&str, &str, f32); 8] = [
    ("", "All", 34.0),
    ("actions", "Actions", 53.0),
    ("projects", "Projects", 57.0),
    ("notes", "Notes", 45.0),
    ("todos", "To-do", 45.0),
    ("shelf", "Shelf", 45.0),
    ("inbox", "Inbox", 46.0),
    ("settings", "Settings", 57.0),
];

pub(crate) fn split_filter(input: &str) -> (&str, &str) {
    if let Some((prefix, rest)) = input.trim().split_once(':') {
        if FILTERS[1..]
            .iter()
            .any(|(key, _, _)| key.eq_ignore_ascii_case(prefix))
        {
            return (prefix, rest.trim());
        }
    }
    ("", input.trim())
}

fn list_bottom(total: usize) -> f32 {
    LIST_TOP + PAGE.min(total.max(1)) as f32 * ROW_HEIGHT
}

pub(crate) fn height(model: &Model) -> f64 {
    let total = results(model).len();
    f64::from(list_bottom(total) + 37.0)
}

pub(crate) struct ResultRow {
    label: String,
    pub action: Action,
}

pub(crate) fn currency_query(model: &Model) -> Option<CurrencyQuery> {
    let (filter, input) = split_filter(model.search_edit.text());
    if model.search_reminder_target.is_some()
        || !(filter.is_empty() || filter.eq_ignore_ascii_case("actions"))
        || units::convert(input).is_some()
    {
        return None;
    }
    CurrencyQuery::parse(input)?.ok()
}

fn currency_result(model: &Model, query: Result<CurrencyQuery, CurrencyError>) -> ResultRow {
    let status = |label: String, detail| ResultRow {
        label,
        action: Action::SearchStatus(detail),
    };
    let error = match &query {
        Ok(query) => match model.currency_lookup.result(query) {
            Some(Ok((answer, source))) => {
                return ResultRow {
                    label: format!("= {answer}"),
                    action: Action::SearchCurrency(
                        answer.clone(),
                        format!("Copy result · {source}"),
                    ),
                };
            }
            Some(Err(error)) => error,
            None => return status("Fetching exchange rate…".into(), "Frankfurter"),
        },
        Err(error) => error,
    };
    match error {
        CurrencyError::InvalidCode(code) => status(
            format!("Invalid currency code · {code}"),
            "Use a currency code such as USD, EUR or INR",
        ),
        CurrencyError::Connection => status(
            "Connection unavailable".into(),
            "Check your internet connection",
        ),
        CurrencyError::Timeout => status(
            "Exchange rate request timed out".into(),
            "Check your internet connection",
        ),
        CurrencyError::Unavailable => status(
            "Exchange rate unavailable".into(),
            "Frankfurter could not provide a rate for this pair",
        ),
    }
}

fn category(action: &Action) -> (&'static str, &str) {
    match action {
        Action::Set("general.profile", _) => ("actions", "Switch Home layout"),
        Action::RunFlow(_) => ("actions", "Flow"),
        Action::Projects(_) => ("projects", "Project · Open"),
        Action::ProjectCreate => ("projects", "Project · Choose folder"),
        Action::CopyText(_) => ("notes", "Kept note · Copy text"),
        Action::SearchTodo(_) => ("todos", "To-do · Show in list"),
        Action::SearchCapture(..) => ("actions", "Quick capture · Save"),
        Action::SearchSchedule(..) => ("actions", "To-do reminder · Save"),
        Action::CountdownStart(Some(_)) => ("actions", "Start a named countdown"),
        Action::SearchCalculation(Some(_)) => ("actions", "Copy result"),
        Action::SearchCalculation(None) => ("actions", "Check the query"),
        Action::SearchExample("profile") => ("actions", "Personal, Work or Gaming"),
        Action::SearchExample("flow") => {
            ("actions", "Combine a layout, focus timer and Keep Awake")
        }
        Action::SearchExample(input) => ("actions", input),
        Action::SearchCurrency(_, detail) => ("actions", detail),
        Action::SearchStatus(detail) => ("actions", detail),
        Action::OpenTimer => ("actions", "Countdown, focus, and stopwatch"),
        Action::SearchShelf(_) => ("shelf", "Shelf item · Show in Shelf"),
        Action::SearchInbox(_) | Action::OpenInbox(_) => ("inbox", "Inbox · Open"),
        Action::InboxLiveTask(..) | Action::CopyInboxError(_) => ("inbox", "Error · Copy text"),
        Action::SearchSettings(_) | Action::SetupHealth => ("settings", "Settings · Open"),
        Action::SearchAgent(..) => ("actions", "Agent · Return to terminal"),
        Action::BrowsePane(_) | Action::SearchScript(..) => ("actions", "Pane · Open"),
        Action::SearchFocus(_) | Action::SearchFocusPreset(_) => ("actions", "Focus · Start timer"),
        Action::EditFocusPreset(..) => ("actions", "Focus preset · Edit"),
        Action::OpenLivePort(..) => ("actions", "Dev server · Open in browser"),
        _ => ("actions", "Action"),
    }
}

pub(crate) fn shortcut(action: &Action) -> Option<crate::ui_state::Shortcut> {
    use crate::ui_state::Shortcut;
    match action {
        Action::ToggleMic | Action::SearchMic(_) => Some(Shortcut::Mic),
        Action::OpenTimer => Some(Shortcut::Timer),
        Action::OpenInbox(false) => Some(Shortcut::Inbox),
        Action::Projects(None) => Some(Shortcut::Projects),
        Action::Projects(Some(key)) => Some(Shortcut::Project(key.clone())),
        Action::BrowsePane(pane) => Some(Shortcut::Pane(pane.key().into())),
        Action::SearchScript(name, pack) => Some(Shortcut::Script(name.clone(), pack.clone())),
        Action::SearchFocusPreset(name) => Some(Shortcut::Focus(name.clone())),
        _ => None,
    }
}

pub(crate) fn secondary(model: &Model, action: &Action) -> Option<(&'static str, Action)> {
    match action {
        Action::SearchShelf(id) => {
            let item = model.shelf.iter().find(|item| item.id == *id)?;
            Some(("Open", Action::OpenPath(item.path.clone())))
        }
        Action::SearchTodo(id) => {
            let item = model.jot.get(*id)?;
            Some(("Copy text", Action::CopyText(item.text.clone())))
        }
        _ => None,
    }
}

fn highlight_ranges(title: &str, query: &str) -> Vec<DWRITE_TEXT_RANGE> {
    let mut folded = String::new();
    let mut offsets = Vec::new();
    let mut utf16 = 0;
    for ch in title.chars() {
        let begin = folded.len();
        folded.extend(ch.to_lowercase());
        let end = utf16 + ch.len_utf16() as u32;
        offsets.push((begin, folded.len(), utf16, end));
        utf16 = end;
    }
    let mut spans = Vec::new();
    for word in query
        .split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
    {
        for (start, value) in folded.match_indices(&word.to_lowercase()) {
            let end = start + value.len();
            let first = offsets.partition_point(|&(_, hi, _, _)| hi <= start);
            let last = offsets.partition_point(|&(lo, _, _, _)| lo < end) - 1;
            spans.push((offsets[first].2, offsets[last].3));
        }
    }
    spans.sort_unstable();
    let mut ranges: Vec<DWRITE_TEXT_RANGE> = Vec::new();
    for (start, end) in spans {
        if let Some(last) = ranges
            .last_mut()
            .filter(|last| last.startPosition + last.length >= start)
        {
            last.length = last.length.max(end - last.startPosition);
        } else {
            ranges.push(DWRITE_TEXT_RANGE {
                startPosition: start,
                length: end - start,
            });
        }
    }
    ranges
}

#[cfg(test)]
#[test]
fn matching_highlights_use_utf16_positions() {
    let ranges = highlight_ranges("📁 Café Cafe", "CAFÉ afe +");
    let spans: Vec<_> = ranges.iter().map(|r| (r.startPosition, r.length)).collect();
    assert_eq!(spans, [(3, 4), (9, 3)]);
}

fn one_typo(query: &str, word: &str) -> bool {
    let query_len = query.chars().count();
    let word_len = word.chars().count();
    if query_len < 4 || query_len.abs_diff(word_len) > 1 {
        return false;
    }
    let first = query
        .chars()
        .zip(word.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let (mut a, mut b) = (query.chars().skip(first), word.chars().skip(first));
    match query_len.cmp(&word_len) {
        std::cmp::Ordering::Less => a.eq(b.skip(1)),
        std::cmp::Ordering::Greater => a.skip(1).eq(b),
        std::cmp::Ordering::Equal => {
            let (first_a, first_b) = (a.next(), b.next());
            a.clone().eq(b.clone()) || (a.next() == first_b && b.next() == first_a && a.eq(b))
        }
    }
}

fn rank(query: &str, words: &[&str], title: &str, aliases: &str) -> Option<usize> {
    if query == title || aliases == query {
        Some(0)
    } else if title.starts_with(query) {
        Some(1)
    } else if title.contains(query) || aliases.contains(query) {
        Some(2)
    } else if words
        .iter()
        .all(|word| title.contains(word) || aliases.contains(word))
    {
        Some(3)
    } else if words.iter().all(|word| {
        title.contains(word)
            || aliases.contains(word)
            || (word.chars().all(char::is_alphabetic)
                && title
                    .split(|c: char| !c.is_alphabetic())
                    .any(|part| one_typo(word, part)))
    }) {
        Some(4)
    } else {
        None
    }
}

fn focus_minutes(query: &str) -> Option<u32> {
    let (first, second) = query.split_once(' ')?;
    let second = second.trim();
    let length = if second == "focus" {
        first
    } else if first == "focus" {
        second
    } else {
        return None;
    };
    let n = length.strip_suffix('m').unwrap_or(length).parse().ok()?;
    (1..=180).contains(&n).then_some(n)
}

fn split_word(input: &str) -> Option<(&str, &str)> {
    let input = input.trim_start();
    (!input.is_empty()).then(|| input.split_once(char::is_whitespace).unwrap_or((input, "")))
}

pub(crate) fn results(m: &Model) -> Vec<ResultRow> {
    let (filter, raw) = split_filter(m.search_edit.text());
    let input = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let query = input.to_lowercase();
    if filter.is_empty() && m.search_reminder_target.is_none() && query == "tools" {
        let mut rows = vec![
            ResultRow {
                label: "Switch profile".into(),
                action: Action::SearchExample("profile"),
            },
            ResultRow {
                label: "Run a flow".into(),
                action: Action::SearchExample("flow"),
            },
        ];
        for p in m
            .available_panes()
            .filter(|p| !matches!(p, Panel::Home | Panel::Inbox | Panel::Shelf | Panel::Search))
        {
            rows.push(ResultRow {
                label: m.panel_label(p).to_owned(),
                action: Action::BrowsePane(p),
            });
        }
        rows.push(ResultRow {
            label: "Projects".into(),
            action: Action::Projects(None),
        });
        rows.push(ResultRow {
            label: "Settings".into(),
            action: Action::OpenConfig,
        });
        return rows;
    }
    let words: Vec<_> = query.split_whitespace().collect();
    let actions_allowed = filter.is_empty() || filter.eq_ignore_ascii_case("actions");
    if actions_allowed {
        if m.search_reminder_target.is_none()
            && m.panes.timer
            && m.countdowns.len() < 6
            && query.starts_with("timer ")
        {
            if let Some((duration, label)) = input[6..].split_once(' ') {
                let minutes = duration
                    .strip_suffix(['m', 'M'])
                    .unwrap_or(duration)
                    .parse::<u32>()
                    .ok();
                if let Some(minutes) = minutes.filter(|minutes| (1..=180).contains(minutes)) {
                    let label: String = label.chars().take(40).collect();
                    return vec![ResultRow {
                        label: format!("Start {minutes} min · {label}"),
                        action: Action::CountdownStart(Some((minutes, label))),
                    }];
                }
            }
        }
        use crate::jot::{Kind, ReminderTime, Repeat};
        let reminder_prefix = ["remind in", "remind at", "remind daily", "remind weekly"]
            .iter()
            .any(|prefix| {
                query
                    .strip_prefix(prefix)
                    .is_some_and(|tail| tail.is_empty() || tail.starts_with(' '))
            });
        let now = crate::timer::now_ms();
        let capture = if query.starts_with("note:") {
            Some((Kind::Note, raw.trim_start()[5..].trim(), None))
        } else if query.starts_with("todo:") {
            Some((Kind::Todo, raw.trim_start()[5..].trim(), None))
        } else if reminder_prefix {
            let rest = raw.trim_start()[6..].trim_start();
            split_word(rest).and_then(|(mode, body)| {
                let (first, remainder) = split_word(body)?;
                let (time, text) = if mode.eq_ignore_ascii_case("in") {
                    (ReminderTime::relative(first)?, remainder)
                } else {
                    let repeat = match mode.to_ascii_lowercase().as_str() {
                        "at" => None,
                        "daily" => Some(Repeat::Daily),
                        "weekly" => Some(Repeat::Weekly),
                        _ => return None,
                    };
                    let (date, remainder) = if repeat.is_some() {
                        if !first.eq_ignore_ascii_case("at") {
                            return None;
                        }
                        split_word(remainder)?
                    } else {
                        (first, remainder)
                    };
                    let (clock, text) = split_word(remainder)?;
                    let time = ReminderTime::local(date, clock)?;
                    (
                        repeat.map_or(time, |repeat| {
                            ReminderTime::RepeatingAt(time.deadline(now), repeat)
                        }),
                        text,
                    )
                };
                (time.deadline(now) > now).then_some((Kind::Todo, text.trim(), Some(time)))
            })
        } else {
            None
        };
        if let Some((kind, text, reminder)) = capture {
            if let Some(id) = m.search_reminder_target {
                return match (reminder, m.jot.get(id)) {
                    (Some(time), Some(item)) => vec![ResultRow {
                        label: format!("{} · {}", time.preview(now), item.text),
                        action: Action::SearchSchedule(id, time),
                    }],
                    _ => vec![ResultRow {
                        label: "Enter a future reminder time for this to-do".into(),
                        action: Action::SearchCalculation(None),
                    }],
                };
            }
            if text.is_empty() {
                return Vec::new();
            }
            let label = match (kind, reminder) {
                (_, Some(time)) => format!("{} · {text}", time.preview(now)),
                (Kind::Note, None) => format!("Save note · {text}"),
                (Kind::Todo, None) => format!("Add to-do · {text}"),
            };
            return vec![ResultRow {
                label,
                action: Action::SearchCapture(kind, text.to_owned(), reminder),
            }];
        }
        if reminder_prefix {
            return vec![ResultRow {
                label: if query.starts_with("remind in ") {
                    "Enter a delay such as 30m, 2h or 1d, then the task".into()
                } else if ["remind at", "remind daily", "remind weekly"]
                    .iter()
                    .any(|prefix| query.starts_with(prefix))
                {
                    "Use a future date and time: YYYY-MM-DD HH:MM, then the task".into()
                } else {
                    "Use remind in, remind at, remind daily at or remind weekly at".into()
                },
                action: Action::SearchCalculation(None),
            }];
        }
    }
    if m.search_reminder_target.is_some() {
        return vec![ResultRow {
            label: "Use remind in, remind at, remind daily at or remind weekly at".into(),
            action: Action::SearchCalculation(None),
        }];
    }
    if query.is_empty() && filter.is_empty() {
        let mut suggestions = vec![
            ("Calculator", Action::SearchExample("1280 * 0.75")),
            ("Convert units", Action::SearchExample("5 mi to km")),
            ("Convert currency", Action::SearchExample("20 USD to EUR")),
            ("Open Timer", Action::OpenTimer),
            ("Save a note", Action::SearchExample("note: ")),
            ("Add a reminder", Action::SearchExample("remind in 30m ")),
        ];
        if m.panes.inbox && m.has_inbox_items() {
            suggestions.push(("Open Inbox", Action::OpenInbox(false)));
        }
        return suggestions
            .into_iter()
            .map(|(label, action)| ResultRow {
                label: label.into(),
                action,
            })
            .collect();
    }
    let calculation = actions_allowed
        .then(|| calc::detect(&input).or_else(|| units::convert(&input)))
        .flatten();
    if let Some(result) = calculation {
        let (label, value) = match result {
            Ok(value) => (format!("= {value}"), Some(value)),
            Err(error) => (error.to_owned(), None),
        };
        return vec![ResultRow {
            label,
            action: Action::SearchCalculation(value),
        }];
    }
    if let Some(query) = actions_allowed
        .then(|| CurrencyQuery::parse(&input))
        .flatten()
    {
        return vec![currency_result(m, query)];
    }
    if let Some(rest) = query
        .strip_prefix("save focus ")
        .filter(|_| actions_allowed)
    {
        if let Some((minutes, name)) = rest.split_once(' ') {
            let name = input.splitn(4, ' ').nth(3).unwrap_or(name).trim();
            if let (Some(minutes), true) = (
                focus_minutes(&format!("{minutes} focus")),
                !name.is_empty() && name.chars().count() <= 40,
            ) {
                return vec![ResultRow {
                    label: format!("Save {name} · {minutes} min focus"),
                    action: Action::EditFocusPreset(name.into(), Some(minutes)),
                }];
            }
        }
    }
    if let Some(name) = query
        .strip_prefix("remove focus ")
        .filter(|_| actions_allowed)
    {
        if let Some(existing) = m
            .focus_presets
            .keys()
            .find(|key| key.to_lowercase() == name.trim())
        {
            return vec![ResultRow {
                label: format!("Remove focus preset {existing}"),
                action: Action::EditFocusPreset(existing.clone(), None),
            }];
        }
    }
    let projects = m.projects();
    let recent: Vec<_> = m
        .project_store
        .recent
        .iter()
        .filter(|key| projects.contains_key(key.as_str()))
        .filter(|key| {
            !m.project_store
                .shortcuts
                .contains(&crate::ui_state::Shortcut::Project((*key).clone()))
        })
        .take(3)
        .collect();
    let mut rows: Vec<(usize, ResultRow)> = Vec::new();
    let mut push = |label: &str, aliases: &str, action| {
        if !filter.is_empty() && !filter.eq_ignore_ascii_case(category(&action).0) {
            return;
        }
        if query.is_empty() {
            let order = shortcut(&action).and_then(|key| {
                m.project_store
                    .shortcuts
                    .iter()
                    .position(|item| item == &key)
                    .or_else(|| match &key {
                        crate::ui_state::Shortcut::Project(root) => recent
                            .iter()
                            .position(|item| *item == root)
                            .map(|index| index + m.project_store.shortcuts.len()),
                        _ => None,
                    })
            });
            rows.push((
                order.unwrap_or(usize::MAX),
                ResultRow {
                    label: label.into(),
                    action,
                },
            ));
            return;
        }
        let title = label.to_lowercase();
        let score = match category(&action).0 {
            "projects" | "notes" | "shelf" | "inbox" | "settings" => title
                .split_once(" · ")
                .and_then(|(_, name)| rank(&query, &words, name, aliases))
                .or_else(|| rank(&query, &words, &title, aliases)),
            _ => rank(&query, &words, &title, aliases),
        };
        let Some(score) = score else { return };
        rows.push((
            score,
            ResultRow {
                label: label.into(),
                action,
            },
        ));
    };
    for (name, key) in [
        ("Personal", "personal"),
        ("Work", "work"),
        ("Gaming", "gaming"),
    ] {
        let suffix = if m.profile == key { " (active)" } else { "" };
        push(
            &format!("Profile: {name}{suffix}"),
            "switch layout profile",
            Action::Set("general.profile", crate::config::Val::S(key)),
        );
    }
    for (name, flow) in &m.flows {
        let mut detail = Vec::new();
        if !flow.profile.is_empty() {
            detail.push(flow.profile.clone());
        }
        if flow.focus_minutes > 0 {
            detail.push(format!("{} min focus", flow.focus_minutes));
        }
        if let Some(on) = flow.awake {
            detail.push(if on {
                "awake on".to_owned()
            } else {
                "awake off".to_owned()
            });
        }
        let blocked = flow.focus_minutes > 0 && m.timer.is_some();
        let action = if blocked {
            Action::SearchStatus("Finish the active timer first")
        } else {
            Action::RunFlow(name.clone())
        };
        push(
            &format!("Flow: {name} - {}", detail.join(", ")),
            "run flow",
            action,
        );
    }
    if m.timer.is_none() {
        for (name, minutes) in m
            .focus_presets
            .iter()
            .filter(|(_, minutes)| (1..=180).contains(*minutes))
        {
            push(
                &format!("{name} · {minutes} min focus"),
                &format!("focus preset {}", name.to_lowercase()),
                Action::SearchFocusPreset(name.clone()),
            );
        }
        if let Some(n) = focus_minutes(&query) {
            push(
                &format!("Start {n} min focus"),
                &query,
                Action::SearchFocus(n),
            );
        }
    }
    let mic = if m.mic_muted {
        "Unmute microphone"
    } else {
        "Mute microphone"
    };
    match query.as_str() {
        "mute mic" | "mute microphone" => push("Mute microphone", &query, Action::SearchMic(true)),
        "unmute mic" | "unmute microphone" => {
            push("Unmute microphone", &query, Action::SearchMic(false))
        }
        _ => push(mic, "microphone", Action::ToggleMic),
    }
    let presentation = m
        .notifications
        .as_ref()
        .is_some_and(|rules| rules.presentation);
    push(
        if presentation {
            "Turn Presentation mode off"
        } else {
            "Turn Presentation mode on"
        },
        "presentation mode",
        Action::Presentation(!presentation),
    );
    push("Open timer", "timer focus countdown", Action::OpenTimer);
    push(
        "Open settings",
        "preferences options",
        Action::SearchSettings(String::new()),
    );
    if m.panes.inbox && m.has_inbox_items() {
        push("Open inbox", "activity alerts", Action::OpenInbox(false));
    }
    push("Open projects", "workspace resume", Action::Projects(None));
    push(
        "Create project",
        "new folder workspace",
        Action::ProjectCreate,
    );
    if let Some(t) = m
        .tasks
        .iter()
        .filter(|t| t.failed() && !t.stderr.is_empty() && m.visible(t))
        .max_by_key(|t| t.changed)
    {
        push(
            &format!("Copy error · {}", t.label),
            "last error",
            Action::InboxLiveTask(t.id.clone(), t.started, InboxTaskAction::CopyError),
        );
    }
    if m.panes.inbox
        && !m
            .tasks
            .iter()
            .any(|t| t.failed() && !t.stderr.is_empty() && m.visible(t))
    {
        if let Some(row) = m.inbox.all_outcomes().find(|row| row.error.is_some()) {
            push(
                &format!("Copy error · {}", row.text),
                "last error",
                Action::CopyInboxError(row.key.clone()),
            );
        }
    }
    if m.panes.tasks {
        for p in &m.ports {
            let target = m
                .task_for_port(p)
                .and_then(|t| t.cwd.as_deref())
                .and_then(|cwd| cwd.rsplit(['\\', '/']).next());
            let label = match target {
                Some(name) => format!("Open localhost:{} · {name}", p.port),
                None => format!("Open localhost:{}", p.port),
            };
            push(
                &label,
                &format!("open {}", p.port),
                Action::OpenLivePort(p.port, p.pid),
            );
        }
    }
    {
        for pane in m.available_panes() {
            let action = match pane {
                Panel::Script(slot) => {
                    let Some(script) = m.scripts.get(slot as usize) else {
                        continue;
                    };
                    Action::SearchScript(script.name.clone(), script.pack.clone())
                }
                _ => Action::BrowsePane(pane),
            };
            push(m.panel_label(pane), pane.key(), action);
        }
        for project in projects.values() {
            push(
                &format!("Project · {}", project.name()),
                &project.key.to_lowercase(),
                Action::Projects(Some(project.key.into())),
            );
        }
    }
    push(
        "Setup health",
        "diagnostics terminal hooks doctor",
        Action::SetupHealth,
    );
    if !query.is_empty() || !filter.is_empty() {
        if m.panes.notes {
            for note in m
                .jot
                .items
                .iter()
                .filter(|item| item.kind == crate::jot::Kind::Note && item.expires_ms.is_none())
            {
                let label: String = note.text.chars().take(90).collect();
                push(
                    &format!("Note · {label}"),
                    &note.text.to_lowercase(),
                    Action::CopyText(note.text.clone()),
                );
            }
        }
        if m.panes.todo {
            for item in m.jot.todos() {
                let label: String = item.text.chars().take(90).collect();
                push(
                    &format!("To-do · {label}"),
                    &item.text.to_lowercase(),
                    Action::SearchTodo(item.id),
                );
            }
        }
        if m.panes.shelf {
            for file in &m.shelf {
                push(
                    &format!("Shelf · {}", file.name),
                    &file.path.to_string_lossy().to_lowercase(),
                    Action::SearchShelf(file.id),
                );
            }
        }
        if m.panes.inbox {
            for outcome in m.inbox.all_outcomes() {
                let aliases = format!("inbox {}", outcome.status.to_lowercase());
                push(
                    &format!("Inbox · {}", outcome.text),
                    &aliases,
                    Action::SearchInbox(outcome.key.clone()),
                );
            }
        }
        static SETTINGS: std::sync::OnceLock<Vec<(&str, &str)>> = std::sync::OnceLock::new();
        for (label, key) in SETTINGS.get_or_init(|| {
            settings_table(&crate::config::Config::default())
                .into_iter()
                .flat_map(|section| section.rows)
                .map(|row| (row.label(), row.key()))
                .collect()
        }) {
            push(
                &format!("Setting · {label}"),
                key,
                Action::SearchSettings((*label).into()),
            );
        }
    }
    let waiting = m
        .tasks
        .iter()
        .filter(|task| task.is_agent() && task.needs_input() && m.visible(task));
    for task in waiting {
        push(
            &format!("Waiting · {}", task.label),
            "agent awaiting input approval",
            Action::SearchAgent(task.id.clone(), task.started),
        );
    }
    if filter.is_empty() && query == "flow" && !m.flows.is_empty() {
        rows.retain(|(_, row)| matches!(row.action, Action::RunFlow(_) | Action::SearchStatus(_)));
    }
    rows.sort_by_key(|(score, _)| *score);
    rows.into_iter().map(|(_, row)| row).collect()
}

impl Renderer {
    pub(super) fn exp_search(&self, fr: &Frame, w: f32) {
        self.text_field(
            fr,
            Field::Search,
            (76.0, 12.0, w - 92.0, 35.0),
            "Search Hytte",
            0.0,
        );
        self.button("Back", 16.0, 17.0, 49.0, 24.0, self.fg(), Action::Back);
        let (filter, raw) = split_filter(fr.model.search_edit.text());
        let mut x = 16.0;
        for (index, (key, label, width)) in FILTERS.into_iter().enumerate() {
            let active = key.eq_ignore_ascii_case(filter);
            let selected = self.tw(
                tween::key("search-filter", index as u32),
                active as u8 as f32,
                motion::QUICK,
            );
            self.fill_rr(
                x,
                53.0,
                width,
                24.0,
                8.0,
                self.cc(self.accent.get(), 0.20 * selected),
            );
            self.button(
                label,
                x,
                53.0,
                width,
                24.0,
                if active { self.accent.get() } else { self.fg() },
                Action::SearchFilter(key),
            );
            x += width + 5.0;
        }
        let rows = results(fr.model);
        if rows.is_empty() {
            let message = if raw.eq_ignore_ascii_case("note:") {
                "Type a note, then press Enter to save it."
            } else if raw.eq_ignore_ascii_case("todo:") {
                "Type a to-do, then press Enter to add it."
            } else if filter.is_empty() {
                "No matches. Try a shorter search."
            } else {
                "No matches here. Try All or a shorter search."
            };
            self.text(
                message,
                &self.f.small_l,
                20.0,
                LIST_TOP + 3.0,
                w - 40.0,
                24.0,
                self.cc(self.fg(), 0.65),
            );
        }
        let selected = fr.model.search_selected.min(rows.len().saturating_sub(1));
        let first = selected / PAGE * PAGE;
        let total = rows.len();
        let bottom = list_bottom(total);
        let selected_secondary = rows
            .get(selected)
            .and_then(|row| secondary(fr.model, &row.action))
            .map(|(label, _)| label);
        let show_pins = !filter.is_empty() || !raw.is_empty();
        let selected_pin = show_pins
            && rows
                .get(selected)
                .is_some_and(|row| shortcut(&row.action).is_some());
        for (i, row) in rows.into_iter().skip(first).take(PAGE).enumerate() {
            let y = LIST_TOP + i as f32 * ROW_HEIGHT;
            let pin = show_pins.then(|| shortcut(&row.action)).flatten();
            let extra = secondary(fr.model, &row.action);
            let (kind, detail) = category(&row.action);
            let display_title = match kind {
                "projects" | "notes" | "shelf" | "settings" if row.label.contains(" · ") => row
                    .label
                    .split_once(" · ")
                    .map_or(row.label.as_str(), |(_, name)| name),
                "inbox" => row.label.strip_prefix("Inbox · ").unwrap_or(&row.label),
                _ => &row.label,
            };
            let width = w - if extra.is_some() {
                116.0
            } else if pin.is_some() {
                102.0
            } else {
                32.0
            };
            let hover = self.hit(
                16.0,
                y,
                width,
                35.0,
                Action::SearchResult(Box::new(row.action.clone())),
            );
            let active = selected == first + i;
            let selection = self.tw(
                tween::key("search-row-selected", i),
                active as u8 as f32,
                motion::QUICK,
            );
            let hover = self.tw(
                tween::key("search-row-hover", i),
                hover as u8 as f32,
                motion::QUICK,
            );
            self.surface(
                16.0,
                y,
                width,
                35.0,
                self.accent.get(),
                selection.max(hover * 0.55),
            );
            self.search_title(display_title, raw, y + 1.0, width - 18.0);
            self.text(
                detail,
                &self.f.small_l,
                25.0,
                y + 18.0,
                width - 18.0,
                15.0,
                self.cc(self.fg(), 0.67),
            );
            if let Some(key) = pin {
                let label = if fr.model.project_store.shortcuts.contains(&key) {
                    "Unpin"
                } else {
                    "Pin"
                };
                self.button(
                    label,
                    w - 79.0,
                    y + 4.0,
                    63.0,
                    26.0,
                    self.fg(),
                    Action::SearchPin(key),
                );
            }
            if let Some((label, action)) = extra {
                self.button(
                    label,
                    w - 94.0,
                    y + 4.0,
                    78.0,
                    26.0,
                    self.fg(),
                    Action::SearchSecondary(Box::new(action)),
                );
            }
        }
        if first > 0 {
            self.button(
                "Previous",
                16.0,
                bottom + 2.0,
                76.0,
                25.0,
                self.fg(),
                Action::SearchPage(-1),
            );
        }
        if first + PAGE < total {
            self.button(
                "Next",
                w - 71.0,
                bottom + 2.0,
                55.0,
                25.0,
                self.fg(),
                Action::SearchPage(1),
            );
        }
        let footer = if ["note:", "todo:"]
            .iter()
            .any(|p| raw.eq_ignore_ascii_case(p))
        {
            "Esc Back".into()
        } else if let Some(label) = selected_secondary {
            format!("Enter Select   ·   Ctrl+Enter {label}   ·   Esc Back")
        } else if selected_pin {
            "Enter Select   ·   Ctrl+P Pin or unpin   ·   Esc Back".into()
        } else if total > PAGE {
            format!("{}–{} of {total}", first + 1, (first + PAGE).min(total))
        } else if total == 0 {
            "Try 25m focus, mute mic, or last error".into()
        } else {
            "↑ ↓ Select   ·   Enter Run   ·   Esc Back".into()
        };
        self.text(
            &footer,
            &self.f.small_c,
            95.0,
            bottom + 5.0,
            w - 190.0,
            22.0,
            self.cc(self.fg(), 0.65),
        );
    }

    fn search_title(&self, title: &str, query: &str, y: f32, width: f32) {
        let fg = self.cc(self.fg(), 1.0);
        let ranges = if query.is_empty() {
            Vec::new()
        } else {
            highlight_ranges(title, query)
        };
        if ranges.is_empty() {
            self.text(title, &self.f.small_l, 25.0, y, width, 18.0, fg);
            return;
        }
        let wide: Vec<_> = title.encode_utf16().collect();
        unsafe {
            if let Ok(layout) = self
                .dw
                .CreateTextLayout(&wide, &self.f.small_l, width, 18.0)
            {
                for range in ranges {
                    let _ = layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range);
                    let _ = layout.SetUnderline(true, range);
                }
                self.rt.DrawTextLayout(
                    v(25.0, y),
                    &layout,
                    self.solid(fg),
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn currency_results_and_errors_stay_in_search() {
        let mut model = Model::default();
        let now = std::time::Instant::now();
        model.search_edit = crate::textedit::TextEdit::with_text("1 usd to inr", 96);
        assert_eq!(results(&model)[0].label, "Fetching exchange rate…");
        model.currency_lookup.update(currency_query(&model), now);
        assert!(model.currency_lookup.start(now).is_none());
        let due = now + std::time::Duration::from_millis(300);
        let (generation, _) = model.currency_lookup.start(due).unwrap();
        model.search_edit = crate::textedit::TextEdit::with_text("2 usd to inr", 96);
        model.currency_lookup.update(currency_query(&model), due);
        model
            .currency_lookup
            .finish(generation, Ok(("92.39 INR".into(), "Frankfurter".into())));
        assert_eq!(results(&model)[0].label, "Fetching exchange rate…");
        let now = due + std::time::Duration::from_millis(300);
        let (generation, _) = model.currency_lookup.start(now).unwrap();
        model
            .currency_lookup
            .finish(generation, Ok(("184.78 INR".into(), "Frankfurter".into())));
        assert_eq!(results(&model)[0].label, "= 184.78 INR");
        assert!(matches!(
            results(&model)[0].action,
            Action::SearchCurrency(..)
        ));
        model.end_typing();
        assert_eq!(results(&model)[0].label, "Fetching exchange rate…");
        model.currency_lookup.update(currency_query(&model), now);
        let (generation, _) = model
            .currency_lookup
            .start(now + std::time::Duration::from_millis(300))
            .unwrap();
        model
            .currency_lookup
            .finish(generation, Err(CurrencyError::Connection));
        assert_eq!(results(&model)[0].label, "Connection unavailable");

        model.search_edit = crate::textedit::TextEdit::with_text("1 USD to IN2", 96);
        assert_eq!(results(&model)[0].label, "Invalid currency code · IN2");
        assert!(currency_query(&model).is_none());
        for text in ["1 km to m", "notes: 1 usd to inr", "1+1"] {
            model.search_edit = crate::textedit::TextEdit::with_text(text, 96);
            assert!(currency_query(&model).is_none());
        }
    }

    #[test]
    fn empty_search_suggests_everyday_tools() {
        let mut model = Model::default();
        let rows = results(&model);
        assert_eq!(rows[0].action, Action::SearchExample("1280 * 0.75"));
        assert!(rows.iter().all(|row| category(&row.action).0 != "projects"));
        model.search_edit = crate::textedit::TextEdit::with_text("projects:", 96);
        assert!(results(&model)
            .iter()
            .any(|row| row.action == Action::Projects(None)));
    }

    #[test]
    fn calculator_units_and_todos_use_search_results() {
        let mut model = Model::default();
        for (query, answer) in [
            ("= 3 * 4", "12"),
            ("3*4", "12"),
            ("(10 − 2) × 4 ÷ 2", "16"),
            ("calc 3 + 4", "7"),
            ("1 km to m", "1000 m"),
        ] {
            model.search_edit = crate::textedit::TextEdit::with_text(query, 96);
            assert_eq!(
                results(&model)[0].action,
                Action::SearchCalculation(Some(answer.into()))
            );
        }
        for query in ["2026-12-22", "reports/2026", "12", "1.13.0"] {
            model.search_edit = crate::textedit::TextEdit::with_text(query, 96);
            assert!(!results(&model)
                .iter()
                .any(|row| matches!(row.action, Action::SearchCalculation(_))));
        }
        model.jot.add(
            crate::jot::Kind::Todo,
            "Review travel plans",
            false,
            crate::timer::now_ms(),
        );
        model.search_edit = crate::textedit::TextEdit::with_text("todos: travel", 96);
        assert!(results(&model).is_empty());
        model.panes.todo = true;
        assert!(matches!(results(&model)[0].action, Action::SearchTodo(_)));
        model.search_edit = crate::textedit::TextEdit::with_text("remind in 2h Call Alex", 96);
        assert_eq!(
            results(&model)[0].action,
            Action::SearchCapture(
                crate::jot::Kind::Todo,
                "Call Alex".into(),
                Some(crate::jot::ReminderTime::InMinutes(120))
            )
        );
        model.search_edit = crate::textedit::TextEdit::with_text("remind in ø Call Alex", 96);
        assert_eq!(results(&model)[0].action, Action::SearchCalculation(None));
        model.search_edit =
            crate::textedit::TextEdit::with_text("remind at 2096-02-29 13:45 Check  calendar", 96);
        let rows = results(&model);
        assert!(rows[0].label.starts_with("2096-02-29 at "));
        assert!(matches!(&rows[0].action,
            Action::SearchCapture(crate::jot::Kind::Todo, label, Some(crate::jot::ReminderTime::At(_)))
                if label == "Check  calendar"
        ));
        model.search_reminder_target = Some(model.jot.items[0].id);
        model.search_edit =
            crate::textedit::TextEdit::with_text("remind weekly at 2096-02-29 13:45", 96);
        assert!(matches!(
            results(&model)[0].action,
            Action::SearchSchedule(
                _,
                crate::jot::ReminderTime::RepeatingAt(_, crate::jot::Repeat::Weekly)
            )
        ));
    }

    #[test]
    fn typed_focus_query_has_one_bounded_duration() {
        assert_eq!(focus_minutes("25m focus"), Some(25));
        assert_eq!(focus_minutes("0m focus"), None);
        assert_eq!(focus_minutes("500m focus"), None);
        assert_eq!(focus_minutes("25m focus now"), None);
    }

    #[test]
    fn capture_and_named_timer_preserve_user_labels() {
        let mut model = Model::default();
        model.search_edit = crate::textedit::TextEdit::with_text("note:", 96);
        assert!(results(&model).is_empty());
        model.search_edit = crate::textedit::TextEdit::with_text("note: Review  Q4", 96);
        assert_eq!(
            results(&model)[0].action,
            Action::SearchCapture(crate::jot::Kind::Note, "Review  Q4".into(), None)
        );

        model.panes.timer = true;
        model.search_edit = crate::textedit::TextEdit::with_text("timer 8m Green tea", 96);
        assert_eq!(
            results(&model)[0].action,
            Action::CountdownStart(Some((8, "Green tea".into())))
        );
        for query in ["timer 0m Tea", "timer 8mm Tea", "timer 181m Tea"] {
            model.search_edit = crate::textedit::TextEdit::with_text(query, 96);
            assert!(!results(&model)
                .iter()
                .any(|row| matches!(row.action, Action::CountdownStart(_))));
        }
    }

    #[test]
    fn search_creates_and_finds_named_focus_presets() {
        let mut model = Model::default();
        model.search_edit = crate::textedit::TextEdit::with_text("save focus 45 Deep work", 96);
        assert_eq!(
            results(&model)[0].action,
            Action::EditFocusPreset("Deep work".into(), Some(45))
        );
        model.focus_presets.insert("Deep work".into(), 45);
        model.search_edit = crate::textedit::TextEdit::with_text("deep work", 96);
        assert_eq!(
            results(&model)[0].action,
            Action::SearchFocusPreset("Deep work".into())
        );
        model.search_edit = crate::textedit::TextEdit::with_text("remove focus Deep work", 96);
        assert_eq!(
            results(&model)[0].action,
            Action::EditFocusPreset("Deep work".into(), None)
        );
    }

    #[test]
    fn search_can_find_kept_notes_by_words_in_either_order() {
        let mut model = Model::default();
        model.panes.notes = true;
        model
            .jot
            .add(crate::jot::Kind::Note, "Quarterly audit report", true, 1);
        model
            .jot
            .add(crate::jot::Kind::Note, "Quarterly private draft", false, 1);
        model.search_edit = crate::textedit::TextEdit::with_text("report quarterly", 96);
        assert!(results(&model)
            .iter()
            .any(|row| row.action == Action::CopyText("Quarterly audit report".into())));
        assert_eq!(focus_minutes("focus 25m"), Some(25));
    }

    #[test]
    fn pane_names_are_searchable_even_when_empty() {
        let mut model = Model::default();
        model.search_edit = crate::textedit::TextEdit::with_text("shelf", 96);
        assert!(results(&model)
            .iter()
            .any(|row| row.action == Action::BrowsePane(Panel::Shelf)));
        model.panes.shelf = false;
        assert!(!results(&model)
            .iter()
            .any(|row| row.action == Action::BrowsePane(Panel::Shelf)));
    }

    #[test]
    fn create_project_is_searchable_when_projects_are_empty() {
        let mut model = Model::default();
        model.search_edit = crate::textedit::TextEdit::with_text("create project", 96);
        let rows = results(&model);
        assert!(rows
            .iter()
            .any(|row| { row.label == "Create project" && row.action == Action::ProjectCreate }));
    }

    #[test]
    fn search_has_quick_actions_and_can_scope_or_recover_a_typo() {
        let mut model = Model::default();
        assert!(results(&model)
            .iter()
            .any(|row| row.action == Action::OpenTimer));
        model.project_store.create_project(r"C:\work\Atlas");
        model.panes.notes = true;
        model.jot.add(crate::jot::Kind::Note, "Atlas", true, 1);
        model.search_edit = crate::textedit::TextEdit::with_text("projects:  atals", 96);
        let rows = results(&model);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].action,
            Action::Projects(Some(r"C:\work\Atlas".into()))
        );
        model.search_edit = crate::textedit::TextEdit::with_text("NOTES:", 96);
        let rows = results(&model);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].action, Action::CopyText("Atlas".into()));
        assert_eq!(split_filter("localhost:3000"), ("", "localhost:3000"));
    }

    #[test]
    fn exact_and_prefix_titles_rank_above_approximate_matches() {
        assert_eq!(rank("focus", &["focus"], "focus", ""), Some(0));
        assert_eq!(rank("focus", &["focus"], "focus timer", ""), Some(1));
        assert_eq!(rank("foucs", &["foucs"], "focus timer", ""), Some(4));
        assert_eq!(rank("3001", &["3001"], "open localhost:3000", ""), None);
    }
}

#[test]
fn tools_exposes_profiles_flows_and_panes() {
    let mut m = Model::default();
    m.flows = crate::config::Flow::choices(&crate::config::Config::default());
    for query in ["tools", "profile", "flow"] {
        m.search_edit = crate::textedit::TextEdit::new(96);
        m.search_edit.insert(query);
        let rows = results(&m);
        if query == "flow" {
            assert_eq!(rows.len(), 3);
            m.timer = Some(crate::timer::Timer::start(
                crate::timer::TimerKind::Focus,
                10,
                crate::timer::now_ms(),
            ));
            assert_eq!(
                results(&m)
                    .iter()
                    .filter(|r| matches!(r.action, Action::RunFlow(_)))
                    .count(),
                1
            );
        }
        assert!(
            rows.iter().any(|r| match query {
                "tools" => matches!(r.action, Action::SearchExample("profile")),
                "profile" => matches!(r.action, Action::Set("general.profile", _)),
                _ => matches!(r.action, Action::RunFlow(_)),
            }),
            "{query}"
        );
    }
}
