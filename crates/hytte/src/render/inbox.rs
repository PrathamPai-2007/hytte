use super::*;
use crate::ui_state::{OutcomeKey, INBOX_PAGE};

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
            w - 182.0,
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
        if visible == 0 {
            self.text(
                "You’re caught up",
                &self.f.small_l,
                16.0,
                48.0,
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
                    OutcomeKey::Task(id) => m.inbox_task(id),
                    _ => None,
                };
                (Some(o), task)
            }));
        for (i, (outcome, task)) in rows.skip(first).take(INBOX_PAGE).enumerate() {
            let y = 43.0 + i as f32 * 42.0;
            let (text, status, tone) = match (outcome, task) {
                (Some(o), _) => (o.text.as_str(), o.status, o.tone),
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
                w - 207.0,
                17.0,
                self.cc(self.fg(), 0.98),
            );
            self.text(
                status,
                &self.f.small_l,
                25.0,
                y + 19.0,
                w - 207.0,
                16.0,
                self.cc(accent, 0.95),
            );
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
        let nav_y = 48.0 + visible as f32 * 42.0;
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
