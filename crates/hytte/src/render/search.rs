//! The command palette maps labels to existing pill actions.

use super::*;

pub(crate) const PAGE: usize = 4;
const LIST_TOP: f32 = 87.0;
const ROW_HEIGHT: f32 = 39.0;
const FILTERS: [(&str, &str, f32); 7] = [
    ("", "All", 34.0),
    ("actions", "Actions", 53.0),
    ("projects", "Projects", 57.0),
    ("notes", "Notes", 45.0),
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

fn category(action: &Action) -> (&'static str, &'static str) {
    match action {
        Action::Projects(_) => ("projects", "Project · Open"),
        Action::ProjectCreate => ("projects", "Project · Choose folder"),
        Action::CopyText(_) => ("notes", "Kept note · Copy text"),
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

pub(crate) fn results(m: &Model) -> Vec<ResultRow> {
    let (filter, raw) = split_filter(m.search_edit.text());
    let input = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let query = input.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    let actions_allowed = filter.is_empty() || filter.eq_ignore_ascii_case("actions");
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
            let quick = match action {
                Action::OpenTimer => Some(0),
                Action::OpenInbox(false) => Some(1),
                Action::SetupHealth => Some(2),
                Action::SearchSettings(ref name) if name.is_empty() => Some(3),
                _ => None,
            };
            if let Some(index) = order.or_else(|| {
                if filter.is_empty() {
                    quick.map(|index| index + m.project_store.shortcuts.len() + recent.len())
                } else {
                    Some(usize::MAX)
                }
            }) {
                rows.push((
                    index,
                    ResultRow {
                        label: label.into(),
                        action,
                    },
                ));
            }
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
    if m.panes.inbox {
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
    let waiting_first = waiting
        .clone()
        .filter(|_| query.is_empty() && actions_allowed)
        .map(|task| ResultRow {
            label: format!("Waiting · {}", task.label),
            action: Action::SearchAgent(task.id.clone(), task.started),
        });
    if !query.is_empty() {
        for task in waiting {
            push(
                &format!("Waiting · {}", task.label),
                "agent awaiting input approval",
                Action::SearchAgent(task.id.clone(), task.started),
            );
        }
    }
    rows.sort_by_key(|(score, _)| *score);
    waiting_first
        .chain(rows.into_iter().map(|(_, row)| row))
        .collect()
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
        let (filter, _) = split_filter(fr.model.search_edit.text());
        let mut x = 16.0;
        for (key, label, width) in FILTERS {
            let active = key.eq_ignore_ascii_case(filter);
            if active {
                self.fill_rr(x, 53.0, width, 24.0, 8.0, self.cc(self.accent.get(), 0.20));
            }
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
            let message = if filter.is_empty() {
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
        for (i, row) in rows.into_iter().skip(first).take(PAGE).enumerate() {
            let y = LIST_TOP + i as f32 * ROW_HEIGHT;
            let pin = shortcut(&row.action);
            let (kind, detail) = category(&row.action);
            let display_title = match kind {
                "projects" | "notes" | "shelf" | "settings" if row.label.contains(" · ") => row
                    .label
                    .split_once(" · ")
                    .map_or(row.label.as_str(), |(_, name)| name),
                "inbox" => row.label.strip_prefix("Inbox · ").unwrap_or(&row.label),
                _ => &row.label,
            };
            let width = w - if pin.is_some() { 102.0 } else { 32.0 };
            let hover = self.hit(
                16.0,
                y,
                width,
                35.0,
                Action::SearchResult(Box::new(row.action.clone())),
            );
            let active = selected == first + i;
            self.fill_rr(
                16.0,
                y,
                width,
                35.0,
                8.0,
                self.cc(
                    if active { self.accent.get() } else { self.fg() },
                    if active || hover { 0.19 } else { 0.05 },
                ),
            );
            self.text(
                display_title,
                &self.f.small_l,
                25.0,
                y + 1.0,
                width - 18.0,
                18.0,
                self.cc(self.fg(), 1.0),
            );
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
        let footer = if total > PAGE {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_focus_query_has_one_bounded_duration() {
        assert_eq!(focus_minutes("25m focus"), Some(25));
        assert_eq!(focus_minutes("0m focus"), None);
        assert_eq!(focus_minutes("500m focus"), None);
        assert_eq!(focus_minutes("25m focus now"), None);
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
