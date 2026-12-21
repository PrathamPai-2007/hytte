use super::*;
use crate::ui_state::{Attachment, Project, PROJECT_PAGE};

struct Row<'a> {
    label: &'a str,
    detail: &'a str,
    button: &'static str,
    action: Option<Action>,
    detach: Option<Action>,
}

impl Renderer {
    pub(super) fn exp_projects(&self, fr: &Frame, w: f32) {
        let m = fr.model;
        let projects = m.projects();
        let selected = m
            .project_selected
            .as_deref()
            .and_then(|key| projects.get(key));
        let title = selected.map_or("Projects", Project::name);
        let title = if m.project_picking && selected.is_some() {
            "Attach to project"
        } else {
            title
        };
        let row_offset = if selected.is_some() && !m.project_picking {
            32.0
        } else {
            0.0
        };
        self.text(
            title,
            &self.f.title,
            16.0,
            11.0,
            w - if selected.is_some() { 90.0 } else { 202.0 },
            25.0,
            self.cc(self.fg(), 1.0),
        );
        let rows: Vec<_> = if let Some(p) = selected {
            let back = if m.project_picking {
                Action::ProjectPick(false)
            } else {
                Action::Projects(None)
            };
            self.button("Back", w - 65.0, 12.0, 49.0, 24.0, self.fg(), back);
            if !m.project_picking {
                if p.pin.is_some() {
                    self.button(
                        "Attach",
                        102.0,
                        44.0,
                        62.0,
                        24.0,
                        BLUE,
                        Action::ProjectPick(true),
                    );
                }
                let label = if p.pinned { "Unpin" } else { "Pin project" };
                self.button(
                    label,
                    16.0,
                    44.0,
                    78.0,
                    24.0,
                    self.fg(),
                    Action::ProjectPin(p.key.into()),
                );
            }
            if p.pin.is_some() && !m.project_picking {
                self.button(
                    "Remove…",
                    w - 88.0,
                    44.0,
                    72.0,
                    24.0,
                    self.fg(),
                    Action::ProjectRemove(p.key.into()),
                );
            }
            project_rows(m, p)
        } else {
            self.button("Back", w - 65.0, 12.0, 49.0, 24.0, self.fg(), Action::Back);
            self.button(
                "New project",
                w - 177.0,
                12.0,
                100.0,
                24.0,
                BLUE,
                Action::ProjectCreate,
            );
            let mut ordered: Vec<_> = projects.values().collect();
            ordered.sort_by(|a, b| {
                b.pinned
                    .cmp(&a.pinned)
                    .then_with(|| {
                        (b.tasks.len() + b.ports.len()).cmp(&(a.tasks.len() + a.ports.len()))
                    })
                    .then_with(|| a.name().cmp(b.name()))
                    .then_with(|| a.key.cmp(b.key))
            });
            ordered
                .into_iter()
                .map(|p| Row {
                    label: p.name(),
                    detail: p.key,
                    button: "Open",
                    action: Some(Action::Projects(Some(p.key.to_owned()))),
                    detach: None,
                })
                .collect()
        };
        let first = m
            .project_first
            .min(rows.len().saturating_sub(1) / PROJECT_PAGE * PROJECT_PAGE);
        if rows.is_empty() {
            if m.project_picking {
                self.text(
                    "Keep a note or add a file to the Shelf first",
                    &self.f.small_l,
                    16.0,
                    62.0,
                    w - 32.0,
                    24.0,
                    self.cc(self.fg(), 0.75),
                );
            } else if selected.is_some() {
                self.text(
                    "No live work or attachments yet",
                    &self.f.small_l,
                    16.0,
                    62.0 + row_offset,
                    w - 32.0,
                    22.0,
                    self.cc(self.fg(), 0.83),
                );
                self.text(
                    "Start work in this folder, or use Attach to add a kept note or Shelf file.",
                    &self.f.small_l,
                    16.0,
                    84.0 + row_offset,
                    w - 32.0,
                    42.0,
                    self.cc(self.fg(), 0.66),
                );
            } else {
                self.fill_rr(16.0, 52.0, w - 32.0, 151.0, 11.0, self.cc(self.fg(), 0.045));
                self.text(
                    "Your workspaces will show up here",
                    &self.f.small_l,
                    28.0,
                    65.0,
                    w - 56.0,
                    22.0,
                    self.cc(self.fg(), 0.97),
                );
                self.text(
                    "Start a command in its folder to see it here.",
                    &self.f.small_l,
                    28.0,
                    90.0,
                    w - 56.0,
                    34.0,
                    self.cc(self.fg(), 0.68),
                );
                self.fill_rr(28.0, 130.0, w - 56.0, 31.0, 7.0, self.cc(self.fg(), 0.07));
                self.text(
                    "hytte run -- <command>",
                    &self.f.mono,
                    39.0,
                    136.0,
                    w - 78.0,
                    20.0,
                    self.cc(BLUE, 0.96),
                );
                self.text(
                    "Coding-agent activity is grouped here too.",
                    &self.f.small_l,
                    28.0,
                    169.0,
                    w - 56.0,
                    20.0,
                    self.cc(self.fg(), 0.58),
                );
            }
        }
        for (i, row) in rows.iter().skip(first).take(PROJECT_PAGE).enumerate() {
            let y = 48.0 + row_offset + i as f32 * 42.0;
            self.fill_rr(16.0, y, w - 32.0, 38.0, 9.0, self.cc(self.fg(), 0.05));
            let width = w - if row.detach.is_some() { 200.0 } else { 125.0 };
            self.text(
                row.label,
                &self.f.small_l,
                25.0,
                y + 1.0,
                width,
                19.0,
                self.cc(self.fg(), 0.97),
            );
            self.text(
                row.detail,
                &self.f.small_l,
                25.0,
                y + 19.0,
                width,
                16.0,
                self.cc(self.fg(), 0.67),
            );
            if let Some(action) = &row.action {
                self.button(
                    row.button,
                    w - 96.0,
                    y + 7.0,
                    72.0,
                    24.0,
                    BLUE,
                    action.clone(),
                );
            }
            if let Some(action) = &row.detach {
                self.button(
                    "Detach",
                    w - 170.0,
                    y + 7.0,
                    67.0,
                    24.0,
                    self.fg(),
                    action.clone(),
                );
            }
        }
        if first > 0 {
            self.button(
                "Previous",
                16.0,
                225.0 + row_offset,
                80.0,
                24.0,
                self.fg(),
                Action::ProjectPage(-1),
            );
        }
        if first + PROJECT_PAGE < rows.len() {
            self.button(
                "Next",
                w - 75.0,
                225.0 + row_offset,
                59.0,
                24.0,
                self.fg(),
                Action::ProjectPage(1),
            );
        }
        if let Some(message) = m.project_problem {
            self.text(
                message,
                &self.f.small_c,
                98.0,
                225.0 + row_offset,
                w - 175.0,
                24.0,
                self.cc(AMBER, 0.96),
            );
        }
    }
}

fn project_rows<'a>(m: &'a Model, p: &Project<'a>) -> Vec<Row<'a>> {
    let pin = p.pin.unwrap_or_default();
    if m.project_picking {
        let notes = m
            .jot
            .items
            .iter()
            .filter(|n| n.kind == crate::jot::Kind::Note && n.expires_ms.is_none())
            .map(|n| (Attachment::Note(n.id), n.text.as_str(), "Kept note"));
        let files = m
            .shelf
            .iter()
            .map(|f| (Attachment::File(f.id), f.name.as_str(), "Shelf file"));
        return notes
            .chain(files)
            .map(|(item, label, detail)| Row {
                label,
                detail,
                button: if pin.contains(&item) {
                    "Detach"
                } else {
                    "Attach"
                },
                action: Some(Action::ProjectAttach(p.key.into(), item)),
                detach: None,
            })
            .collect();
    }
    let mut tasks = p.tasks.clone();
    tasks.sort_by_key(|t| {
        (
            !t.needs_input(),
            !t.failed(),
            !t.running(),
            std::cmp::Reverse(t.changed),
        )
    });
    let tasks = tasks.into_iter().map(|t| Row {
        label: &t.label,
        detail: if t.needs_input() {
            "Waiting for you"
        } else if t.failed() {
            "Failed"
        } else if t.running() {
            "Running"
        } else {
            "Finished"
        },
        button: "Terminal",
        action: t
            .pid
            .map(|_| Action::InboxTask(t.id.clone(), InboxTaskAction::Terminal)),
        detach: None,
    });
    let ports = p.ports.iter().map(|port| Row {
        label: &port.exe,
        detail: "Dev server",
        button: "Preview",
        action: Some(Action::OpenLivePort(port.port, port.pid)),
        detach: None,
    });
    let attachments = pin.iter().map(|&item| {
        let (label, detail, button) = match item {
            Attachment::Note(id) => (
                m.jot
                    .items
                    .iter()
                    .find(|n| n.id == id)
                    .map(|n| n.text.as_str()),
                "Kept note",
                "Copy",
            ),
            Attachment::File(id) => (
                m.shelf.iter().find(|f| f.id == id).map(|f| f.name.as_str()),
                "Shelf file",
                "Open",
            ),
        };
        Row {
            label: label.unwrap_or("Attachment unavailable"),
            detail,
            button,
            action: label.map(|_| Action::ProjectOpen(item)),
            detach: Some(Action::ProjectAttach(p.key.into(), item)),
        }
    });
    tasks.chain(ports).chain(attachments).collect()
}
