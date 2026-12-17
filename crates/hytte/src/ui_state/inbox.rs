//! Session activity and references back to the live UI actions.

use super::*;
use std::collections::VecDeque;

pub const INBOX_PAGE: usize = 4;
const KEEP: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxTaskAction {
    Terminal,
    CopyError,
    Rerun,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutcomeKey {
    Task(String),
    Download(PathBuf),
    Approval(u64),
    ResourceWarning(String),
}

pub struct Outcome {
    pub key: OutcomeKey,
    pub text: String,
    pub status: &'static str,
    pub tone: Tone,
    pub at: Instant,
    pub terminal: Option<(String, Instant)>,
}

#[derive(Default)]
pub struct Inbox {
    outcomes: VecDeque<Outcome>,
    pub first: usize,
    pub focus_only: bool,
    pub focus_start: Option<Instant>,
    pub last_focus: Option<(Instant, Instant)>,
    pub unread: bool,
}

impl Inbox {
    pub fn record(&mut self, outcome: Outcome) {
        self.outcomes.retain(|old| old.key != outcome.key);
        self.outcomes.push_front(outcome);
        self.outcomes.truncate(KEEP);
        self.unread = true;
    }

    pub fn outcomes(&self) -> impl Iterator<Item = &Outcome> {
        let period = self.last_focus;
        self.outcomes.iter().filter(move |row| {
            !self.focus_only || period.is_some_and(|(from, to)| (from..=to).contains(&row.at))
        })
    }

    pub fn file_missing(&mut self, path: &std::path::Path) {
        if let Some(row) = self
            .outcomes
            .iter_mut()
            .find(|o| matches!(&o.key, OutcomeKey::Download(p) if p == path))
        {
            row.status = "File unavailable";
        }
    }
}

impl Model {
    pub fn waiting_agents(&self) -> impl Iterator<Item = &TaskView> {
        self.tasks
            .iter()
            .filter(|t| t.is_agent() && t.needs_input() && self.visible(t))
            .filter(|_| !self.inbox.focus_only)
    }

    pub fn inbox_count(&self) -> usize {
        self.waiting_agents().count() + self.inbox.outcomes().count()
    }

    pub fn inbox_page(&self) -> (usize, usize, bool) {
        let count = self.inbox_count();
        let first = self
            .inbox
            .first
            .min(count.saturating_sub(1) / INBOX_PAGE * INBOX_PAGE);
        let visible = (count - first).min(INBOX_PAGE);
        (first, visible, first + visible < count)
    }

    pub fn inbox_height(&self) -> f64 {
        let (first, visible, more) = self.inbox_page();
        55.0 + 42.0 * visible.max(1) as f64 + if first > 0 || more { 30.0 } else { 0.0 }
    }

    pub fn inbox_task(&self, id: &str) -> Option<&TaskView> {
        self.tasks.iter().find(|t| t.id == id && self.visible(t))
    }

    pub fn task_outcome(&mut self, id: &str, now: Instant) {
        let Some(task) = self.inbox_task(id) else {
            return;
        };
        let failed = task.failed();
        self.inbox.record(Outcome {
            key: OutcomeKey::Task(id.to_owned()),
            text: crate::secrets::mask(&task.label)
                .chars()
                .take(160)
                .collect(),
            status: if failed { "Failed" } else { "Finished" },
            tone: if failed { Tone::Error } else { Tone::Done },
            at: now,
            terminal: None,
        });
    }

    pub fn download_outcome(&mut self, name: &str, path: &std::path::Path, now: Instant) {
        self.inbox.record(Outcome {
            key: OutcomeKey::Download(path.to_owned()),
            text: name.chars().take(160).collect(),
            status: "Download ready",
            tone: Tone::Info,
            at: now,
            terminal: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_replaces_duplicates_and_is_bounded() {
        let now = Instant::now();
        let mut inbox = Inbox::default();
        for id in 0..120 {
            inbox.record(Outcome {
                key: OutcomeKey::Approval(id % 110),
                text: String::new(),
                status: "Expired",
                tone: Tone::Warn,
                at: now,
                terminal: None,
            });
        }
        assert_eq!(inbox.outcomes().count(), KEEP);
        assert_eq!(
            inbox.outcomes().next().unwrap().key,
            OutcomeKey::Approval(9)
        );
        assert_eq!(
            inbox
                .outcomes()
                .filter(|o| o.key == OutcomeKey::Approval(9))
                .count(),
            1
        );
    }
}
