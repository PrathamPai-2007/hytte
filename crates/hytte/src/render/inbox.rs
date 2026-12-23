use super::*;
use crate::ui_state::{InboxFilter, OutcomeKey, INBOX_ROW_H};

impl Renderer {
    pub(super) fn exp_inbox(&self, fr: &Frame, w: f32) {
        let m = fr.model;
        let (first, visible, more) = m.inbox_page();
        let title = if m.inbox.focus_only {
            "Focus recap"
        } else {
            "Inbox"
        };
        self.text(
            title,
            &self.f.title,
            70.0,
            12.0,
            if m.inbox.focus_only { 92.0 } else { 64.0 },
            25.0,
            self.cc(self.fg(), 1.0),
        );
        self.button("Back", 12.0, 12.0, 49.0, 24.0, self.fg(), Action::Back);
        if m.inbox.unread && !m.inbox.focus_only {
            self.button(
                "Mark as read",
                153.0,
                12.0,
                97.0,
                24.0,
                self.fg(),
                Action::MarkInboxRead,
            );
        }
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
        let clear_label = match (m.inbox.focus_only, m.inbox.filter) {
            (false, InboxFilter::All) => "Clear all",
            (false, InboxFilter::Failed) => "Clear failed",
            (false, InboxFilter::Downloads) => "Clear downloads",
            (false, InboxFilter::Snoozed) => "Clear snoozed",
            _ => "Clear shown",
        };
        let clear_right = if m.inbox.focus_only {
            w - 114.0
        } else {
            w - 16.0
        };
        if m.inbox.undo_deadline().is_some() {
            self.button(
                "Undo clear",
                clear_right - 84.0,
                12.0,
                84.0,
                24.0,
                self.accent.get(),
                Action::UndoInbox,
            );
        } else if m.inbox.outcomes().any(|row| !row.review.pinned) {
            self.button(
                clear_label,
                clear_right - 108.0,
                12.0,
                108.0,
                24.0,
                self.fg(),
                Action::ClearInbox(None),
            );
        }
        let mut left = 16.0;
        for (i, (label, filter, filter_width)) in [
            ("All", InboxFilter::All, 45.0),
            ("Attention", InboxFilter::Attention, 79.0),
            ("Failed", InboxFilter::Failed, 58.0),
            ("Downloads", InboxFilter::Downloads, 81.0),
            ("Snoozed", InboxFilter::Snoozed, 73.0),
        ]
        .into_iter()
        .enumerate()
        {
            let count = m.inbox_filter_count(filter);
            let label = if count == 0 {
                label.to_owned()
            } else {
                format!("{label} ({count})")
            };
            let selected = self.tw(
                tween::key("inbox-filter", i as u32),
                f32::from(u8::from(m.inbox.filter == filter)),
                motion::QUICK,
            );
            self.fill_rr(
                left,
                40.0,
                filter_width,
                22.0,
                8.0,
                self.cc(self.accent.get(), 0.19 * selected),
            );
            self.button(
                &label,
                left,
                40.0,
                filter_width,
                22.0,
                mix3(self.fg(), self.accent.get(), selected),
                Action::InboxFilter(filter),
            );
            left += filter_width + 6.0;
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
        let today = crate::timer::local_day(crate::timer::now_ms());
        let mut y = 69.0;
        for (heading, row) in m.inbox_page_rows(first, visible, today) {
            let (outcome, task) = (row.outcome, row.task);
            if let Some(label) = heading {
                self.text(
                    label,
                    &self.f.small_l,
                    20.0,
                    y,
                    w - 40.0,
                    17.0,
                    self.cc(self.fg(), 0.78),
                );
                y += 18.0;
            }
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
            self.fill_rr(
                16.0,
                y,
                w - 32.0,
                INBOX_ROW_H - 3.0,
                9.0,
                self.cc(self.fg(), 0.05),
            );
            let hovered = self.over(16.0, y, w - 32.0, INBOX_ROW_H - 3.0) || m.keyboard;
            let mut title_right = w - 24.0;
            if let Some(outcome) = outcome {
                let mut review = |label, width, action| {
                    title_right -= width;
                    self.button(label, title_right, y + 3.0, width, 19.0, self.fg(), action);
                    title_right -= 4.0;
                };
                if hovered {
                    review(
                        if outcome.review.pinned {
                            "Unpin"
                        } else {
                            "Pin"
                        },
                        48.0,
                        Action::InboxPin(outcome.key.clone()),
                    );
                }
                if outcome.can_snooze() && (hovered || outcome.review.snoozed_until.is_some()) {
                    review(
                        if outcome.review.snoozed_until.is_some() {
                            "Restore"
                        } else {
                            "Snooze"
                        },
                        60.0,
                        Action::InboxSnooze(outcome.key.clone()),
                    );
                }
                if row.repeats > 1 {
                    let label = if m.inbox.expanded.as_ref() == Some(&outcome.key) {
                        "Hide repeats".into()
                    } else {
                        format!("{} events", row.repeats)
                    };
                    review(&label, 84.0, Action::InboxGroup(outcome.key.clone()));
                }
            }
            self.text(
                text,
                &self.f.small_l,
                25.0,
                y + 5.0,
                title_right - 25.0,
                17.0,
                self.cc(self.fg(), 0.98),
            );
            let detail = outcome.map(|row| {
                let detail = if (task.is_none() && row.terminal.is_some())
                    || (row.terminal.is_none() && matches!(row.key, OutcomeKey::Task(_)))
                {
                    format!("{status} · Terminal unavailable")
                } else {
                    status.to_owned()
                };
                let day = crate::timer::local_day(row.wall_ms);
                let time = crate::timer::clock(row.wall_ms);
                if day == today {
                    format!("{detail} · {time}")
                } else {
                    format!("{detail} · {:02}-{:02} {time}", day / 100 % 100, day % 100)
                }
            });
            let mut right = w - 22.0;
            let show_clear = hovered;
            if let Some(row) = outcome {
                right -= 48.0;
                if show_clear {
                    self.button(
                        "Clear",
                        right,
                        y + 24.0,
                        48.0,
                        20.0,
                        self.fg(),
                        Action::ClearInbox(Some(row.key.clone())),
                    );
                }
                right -= 5.0;
            }
            let mut button = |label, width, color, action| {
                right -= width;
                self.button(label, right, y + 24.0, width, 20.0, color, action);
                right -= 5.0;
            };
            if let Some(t) = task {
                if t.failed() && t.rerunnable() {
                    button(
                        "Rerun",
                        54.0,
                        self.fg(),
                        Action::InboxLiveTask(t.id.clone(), t.started, InboxTaskAction::Rerun),
                    );
                } else if t.pid.is_some() && (!t.failed() || t.stderr.is_empty()) {
                    button(
                        "Terminal",
                        76.0,
                        self.fg(),
                        Action::InboxLiveTask(t.id.clone(), t.started, InboxTaskAction::Terminal),
                    );
                } else if outcome.is_none() {
                    button(
                        "View agent",
                        86.0,
                        accent,
                        Action::SearchAgent(t.id.clone(), t.started),
                    );
                }
                if t.failed() && !t.stderr.is_empty() {
                    button(
                        "Copy error",
                        80.0,
                        accent,
                        Action::InboxLiveTask(t.id.clone(), t.started, InboxTaskAction::CopyError),
                    );
                }
            } else if let Some(row) = outcome.filter(|row| row.error.is_some()) {
                button(
                    "Copy error",
                    76.0,
                    accent,
                    Action::CopyInboxError(row.key.clone()),
                );
            } else if let Some(OutcomeKey::Download(path)) = outcome
                .filter(|o| o.status != "File unavailable")
                .map(|o| &o.key)
            {
                button(
                    "Shelve",
                    61.0,
                    self.fg(),
                    Action::InboxFile(path.clone(), true),
                );
                button("Open", 54.0, accent, Action::InboxFile(path.clone(), false));
            }
            self.text(
                detail.as_deref().unwrap_or(status),
                &self.f.small_l,
                25.0,
                y + 25.0,
                right - 25.0,
                16.0,
                self.cc(accent, 0.95),
            );
            y += INBOX_ROW_H;
        }
        let nav_y = y + 5.0;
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
