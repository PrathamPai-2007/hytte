//! The command palette maps labels to existing pill actions.

use super::*;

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
    let (length, mode) = query.split_once(' ')?;
    if mode.trim() != "focus" {
        return None;
    }
    let n = length.strip_suffix('m').unwrap_or(length).parse().ok()?;
    (1..=180).contains(&n).then_some(n)
}

pub(crate) fn results(m: &Model) -> Vec<ResultRow> {
    let query = m.search_edit.text().trim().to_lowercase();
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
        let score = if query == title || (!query.is_empty() && aliases == query) {
            0
        } else if title.starts_with(&query) {
            1
        } else if title.contains(&query) || aliases.contains(&query) {
            2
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
        for pane in m.panels().into_iter().filter(|&p| p != Panel::Search) {
            push(m.panel_label(pane), "pane", Action::SelectPanel(pane));
        }
    }
    rows.sort_by_key(|(score, _)| *score);
    rows.into_iter().take(4).map(|(_, row)| row).collect()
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
        for (i, row) in rows.into_iter().enumerate() {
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
            let active = selected == i;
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
    fn create_project_is_searchable_when_projects_are_empty() {
        let mut model = Model::default();
        model.search_edit = crate::textedit::TextEdit::with_text("create project", 96);
        let rows = results(&model);
        assert!(rows
            .iter()
            .any(|row| { row.label == "Create project" && row.action == Action::ProjectCreate }));
    }
}
