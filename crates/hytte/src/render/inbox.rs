use super::*;
use crate::ui_state::{InboxFilter, OutcomeKey, INBOX_PAGE};

impl Renderer {
    pub(super) fn exp_inbox(&self, fr: &Frame, w: f32) {
        let m = fr.model;
        let (first, visible, more) = m.inbox_page();
        let title = if m.inbox.focus_only {
            "During focus"
        } else {
            "Inbox"
        };
        self.text(
            title,
            &self.f.title,
            76.0,
            12.0,
            w - 240.0,
            25.0,
            self.cc(self.fg(), 1.0),
        );
        self.button("Back", 16.0, 12.0, 49.0, 24.0, self.fg(), Action::Back);
        if m.inbox.focus_only {
            self.button(
                "All activity",
                w - 106.0,
                12.0,
                90.0,
                24.0,
                self.fg(),
                Action::OpenInbox(false),
            );
        }
        if !m.inbox.focus_only && m.inbox.has_history() {
            self.button(
                "Clear all",
                w - 90.0,
                12.0,
                74.0,
                24.0,
                self.fg(),
                Action::ClearInbox(None),
            );
        }
        if m.inbox.undo_deadline().is_some() {
            self.button(
                "Undo",
                w - 174.0,
                12.0,
                58.0,
                24.0,
                self.fg(),
                Action::UndoInbox,
            );
        }
        for (i, (label, filter)) in [
            ("All", InboxFilter::All),
            ("Attention", InboxFilter::Attention),
            ("Failed", InboxFilter::Failed),
            ("Downloads", InboxFilter::Downloads),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(
                label,
                16.0 + i as f32 * 106.0,
                40.0,
                100.0,
                22.0,
                if m.inbox.filter == filter {
                    self.accent.get()
                } else {
                    self.fg()
                },
                Action::InboxFilter(filter),
            );
        }
        if visible == 0 {
            self.text(
                "You’re caught up",
                &self.f.small_l,
                16.0,
                74.0,
                w - 32.0,
                28.0,
                self.cc(self.fg(), 0.65),
            );
            return;
        }
        let rows = m
            .waiting_agents()
            .map(|t| (None, Some(t)))
            .chain(m.inbox.outcomes().map(|o| {
                let task = match &o.key {
                    OutcomeKey::Task(id) => m.inbox_task(id).filter(|task| {
                        o.terminal
                            .as_ref()
                            .is_some_and(|(_, started)| task.started == *started)
                    }),
                    _ => None,
                };
                (Some(o), task)
            }));
        let today = crate::timer::local_day(crate::timer::now_ms());
        for (i, (outcome, task)) in rows.skip(first).take(INBOX_PAGE).enumerate() {
            let y = 69.0 + i as f32 * 42.0;
            let (text, status, tone) = match (outcome, task) {
                (Some(o), _) => (o.text.as_str(), o.status.as_str(), o.tone),
                (None, Some(t)) => (t.label.as_str(), "Waiting for you", Tone::Warn),
                _ => continue,
            };
            let accent = match tone {
                Tone::Error => RED,
                Tone::Warn => AMBER,
                Tone::Done => GREEN,
                Tone::Info => BLUE,
            };
            self.fill_rr(16.0, y, w - 32.0, 38.0, 9.0, self.cc(self.fg(), 0.05));
            self.text(
                text,
                &self.f.small_l,
                25.0,
                y + 2.0,
                w - 254.0,
                17.0,
                self.cc(self.fg(), 0.98),
            );
            let detail = outcome.map(|row| {
                let day = crate::timer::local_day(row.wall_ms);
                let time = crate::timer::clock(row.wall_ms);
                if day == today {
                    format!("{status} · {time}")
                } else {
                    format!("{status} · {:02}-{:02} {time}", day / 100 % 100, day % 100)
                }
            });
            self.text(
                detail.as_deref().unwrap_or(status),
                &self.f.small_l,
                25.0,
                y + 19.0,
                w - 254.0,
                16.0,
                self.cc(accent, 0.95),
            );
            if let Some(row) = outcome {
                let hovered = self.over(16.0, y, w - 32.0, 38.0);
                if hovered || fr.model.keyboard {
                    self.button(
                        "Clear",
                        w - 70.0,
                        y + 7.0,
                        48.0,
                        24.0,
                        self.fg(),
                        Action::ClearInbox(Some(row.key.clone())),
                    );
                }
            }
            let w = if outcome.is_some() { w - 48.0 } else { w };
            if let Some(t) = task {
                if t.failed() && !t.stderr.is_empty() {
                    self.button(
                        "Copy error",
                        w - 179.0,
                        y + 7.0,
                        86.0,
                        24.0,
                        accent,
                        Action::InboxTask(t.id.clone(), InboxTaskAction::CopyError),
                    );
                }
                if t.failed() && t.rerunnable() {
                    self.button(
                        "Rerun",
                        w - 86.0,
                        y + 7.0,
                        62.0,
                        24.0,
                        self.fg(),
                        Action::InboxTask(t.id.clone(), InboxTaskAction::Rerun),
                    );
                } else if t.pid.is_some() && (!t.failed() || t.stderr.is_empty()) {
                    self.button(
                        "Terminal",
                        w - 100.0,
                        y + 7.0,
                        76.0,
                        24.0,
                        self.fg(),
                        Action::InboxTask(t.id.clone(), InboxTaskAction::Terminal),
                    );
                }
            } else if let Some(row) = outcome.filter(|row| row.error.is_some()) {
                self.button(
                    "Copy error",
                    w - 100.0,
                    y + 7.0,
                    76.0,
                    24.0,
                    accent,
                    Action::CopyInboxError(row.key.clone()),
                );
            } else if let Some((id, started)) =
                outcome
                    .and_then(|o| o.terminal.as_ref())
                    .filter(|(id, started)| {
                        m.inbox_task(id)
                            .is_some_and(|task| task.started == *started && task.pid.is_some())
                    })
            {
                self.button(
                    "Terminal",
                    w - 100.0,
                    y + 7.0,
                    76.0,
                    24.0,
                    self.fg(),
                    Action::InboxTerminal(id.clone(), *started),
                );
            } else if let Some(OutcomeKey::Download(path)) = outcome
                .filter(|o| o.status != "File unavailable")
                .map(|o| &o.key)
            {
                self.button(
                    "Open",
                    w - 144.0,
                    y + 7.0,
                    54.0,
                    24.0,
                    accent,
                    Action::InboxFile(path.clone(), false),
                );
                self.button(
                    "Shelve",
                    w - 85.0,
                    y + 7.0,
                    61.0,
                    24.0,
                    self.fg(),
                    Action::InboxFile(path.clone(), true),
                );
            }
        }
        let nav_y = 74.0 + visible as f32 * 42.0;
        if first > 0 {
            self.button(
                "Previous",
                16.0,
                nav_y,
                80.0,
                24.0,
                self.fg(),
                Action::InboxPage(-1),
            );
        }
        if more {
            self.button(
                "Next",
                w - 75.0,
                nav_y,
                59.0,
                24.0,
                self.fg(),
                Action::InboxPage(1),
            );
        }
    }
}
