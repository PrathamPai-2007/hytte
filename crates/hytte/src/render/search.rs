//! The command palette maps labels to existing pill actions.

use super::*;

pub(crate) const PAGE: usize = 5;

fn list_bottom(total: usize) -> f32 {
    55.0 + PAGE.min(total.max(1)) as f32 * 35.0
}

pub(crate) fn height(model: &Model) -> f64 {
    let total = results(model).len();
    let footer = if total > PAGE { 34.0 } else { 0.0 };
    let examples = if model.search_edit.is_empty() {
        20.0
    } else {
        0.0
    };
    f64::from(list_bottom(total) + footer + examples + 7.0)
}

pub(crate) struct ResultRow {
    label: String,
    pub action: Action,
}

fn shortcut(action: &Action) -> Option<crate::ui_state::Shortcut> {
    use crate::ui_state::Shortcut;
    match action {
        Action::ToggleMic | Action::SearchMic(_) => Some(Shortcut::Mic),
        Action::OpenTimer => Some(Shortcut::Timer),
        Action::OpenInbox(false) => Some(Shortcut::Inbox),
        Action::Projects(None) => Some(Shortcut::Projects),
        _ => None,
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
    let input = m.search_edit.text().trim();
    let query = input.to_lowercase();
    if let Some(rest) = query.strip_prefix("save focus ") {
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
    if let Some(name) = query.strip_prefix("remove focus ") {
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
    let mut rows: Vec<(u8, ResultRow)> = Vec::new();
    let mut push = |label: &str, aliases: &str, action| {
        if query.is_empty() {
            let pin = shortcut(&action).and_then(|key| {
                m.project_store
                    .shortcuts
                    .iter()
                    .position(|&item| item == key)
            });
            if let Some(index) = pin {
                rows.push((
                    index as u8,
                    ResultRow {
                        label: label.into(),
                        action,
                    },
                ));
            }
            return;
        }
        let title = label.to_lowercase();
        let score = if query.is_empty() || query == title || aliases == query {
            0
        } else if title.starts_with(&query) {
            1
        } else if title.contains(&query) || aliases.contains(&query) {
            2
        } else if query
            .split_whitespace()
            .all(|word| title.contains(word) || aliases.contains(word))
        {
            3
        } else {
            return;
        };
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
                Action::SearchFocus(*minutes),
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
            Action::InboxTask(t.id.clone(), InboxTaskAction::CopyError),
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
    if !query.is_empty() {
        for pane in m.available_panes() {
            push(m.panel_label(pane), pane.key(), Action::BrowsePane(pane));
        }
        for project in m.projects().into_values() {
            push(
                &format!("Project · {}", project.name()),
                &project.key.to_lowercase(),
                Action::Projects(Some(project.key.into())),
            );
        }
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
        let rows = results(fr.model);
        if rows.is_empty() {
            let message = if fr.model.search_edit.is_empty() {
                "Type to find and pin actions"
            } else {
                "No matching actions"
            };
            self.text(
                message,
                &self.f.small_l,
                20.0,
                62.0,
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
            let y = 55.0 + i as f32 * 35.0;
            let pin = shortcut(&row.action);
            let width = w - if pin.is_some() { 102.0 } else { 32.0 };
            let hover = self.hit(
                16.0,
                y,
                width,
                31.0,
                Action::SearchResult(Box::new(row.action)),
            );
            let active = selected == first + i;
            self.fill_rr(
                16.0,
                y,
                width,
                31.0,
                8.0,
                self.cc(
                    if active { self.accent.get() } else { self.fg() },
                    if active || hover { 0.19 } else { 0.05 },
                ),
            );
            self.text(
                &row.label,
                &self.f.small_l,
                25.0,
                y,
                width - 18.0,
                31.0,
                self.cc(self.fg(), 1.0),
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
                    y + 2.0,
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
        if fr.model.search_edit.is_empty() {
            self.text(
                "Try 25m focus, save focus 25 Writing, or last error",
                &self.f.small_l,
                20.0,
                bottom + if total > PAGE { 34.0 } else { 0.0 },
                w - 40.0,
                17.0,
                self.cc(self.fg(), 0.65),
            );
        }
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
        assert_eq!(results(&model)[0].action, Action::SearchFocus(45));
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
}
