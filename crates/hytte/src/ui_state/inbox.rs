//! Session activity and references back to the live UI actions.

use super::*;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::Duration;

pub const INBOX_PAGE: usize = 3;
pub const INBOX_ROW_H: f32 = 38.0;
const KEEP: usize = 100;
const UNDO_TIME: Duration = Duration::from_secs(10);
const RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub enum InboxFilter {
    #[default]
    All,
    Attention,
    Failed,
    Downloads,
}

fn history_path() -> PathBuf {
    crate::config::data_dir().join("inbox.json")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxTaskAction {
    Terminal,
    CopyError,
    Rerun,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutcomeKey {
    Task(String),
    Download(PathBuf),
    Approval(u64),
    ResourceWarning(String),
    Meeting(i64),
    Reminder(u64),
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Outcome {
    pub key: OutcomeKey,
    pub text: String,
    pub status: String,
    pub tone: Tone,
    #[serde(skip, default = "Instant::now")]
    pub at: Instant,
    pub wall_ms: u64,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(skip)]
    pub terminal: Option<(String, Instant)>,
}

impl Outcome {
    pub fn new(key: OutcomeKey, text: String, status: &str, tone: Tone, at: Instant) -> Self {
        Self {
            key,
            text,
            status: status.into(),
            tone,
            at,
            wall_ms: crate::timer::now_ms(),
            error: None,
            terminal: None,
        }
    }
}

#[derive(Default)]
pub struct Inbox {
    outcomes: VecDeque<Outcome>,
    undo: Option<(Instant, Vec<Outcome>)>,
    pub dirty: bool,
    pub filter: InboxFilter,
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
        self.dirty = true;
    }

    pub fn outcomes(&self) -> impl Iterator<Item = &Outcome> {
        let period = self.last_focus;
        self.outcomes.iter().filter(move |row| {
            (!self.focus_only || period.is_some_and(|(from, to)| (from..=to).contains(&row.at)))
                && match self.filter {
                    InboxFilter::All => true,
                    InboxFilter::Attention => matches!(row.tone, Tone::Error | Tone::Warn),
                    InboxFilter::Failed => matches!(row.tone, Tone::Error),
                    InboxFilter::Downloads => matches!(row.key, OutcomeKey::Download(_)),
                }
        })
    }

    pub fn all_outcomes(&self) -> impl Iterator<Item = &Outcome> {
        self.outcomes.iter()
    }

    pub fn has_history(&self) -> bool {
        !self.outcomes.is_empty()
    }

    pub fn outcome(&self, key: &OutcomeKey) -> Option<&Outcome> {
        self.outcomes.iter().find(|row| &row.key == key)
    }

    pub fn clear(&mut self, key: Option<&OutcomeKey>, now: Instant) {
        let mut removed = Vec::new();
        self.outcomes.retain(|row| {
            if key.is_none_or(|key| &row.key == key) {
                removed.push(row.clone());
                false
            } else {
                true
            }
        });
        if !removed.is_empty() {
            self.undo = Some((now + UNDO_TIME, removed));
            self.unread &= !self.outcomes.is_empty();
            self.dirty = true;
        }
    }

    pub fn undo_deadline(&self) -> Option<Instant> {
        self.undo.as_ref().map(|(until, _)| *until)
    }

    pub fn undo(&mut self, now: Instant) {
        if let Some((until, rows)) = self.undo.take() {
            if now < until {
                for row in rows {
                    if self.outcome(&row.key).is_none() {
                        self.outcomes.push_back(row);
                    }
                }
                self.outcomes
                    .make_contiguous()
                    .sort_by_key(|row| std::cmp::Reverse(row.at));
                self.outcomes.truncate(KEEP);
                self.dirty = true;
            }
        }
    }

    pub fn expire(&mut self, now: Instant, wall_ms: u64) -> Option<Instant> {
        if self.undo_deadline().is_some_and(|until| now >= until) {
            self.undo = None;
        }
        let age = |row: &Outcome| Duration::from_millis(wall_ms.saturating_sub(row.wall_ms));
        let before = self.outcomes.len();
        self.outcomes.retain(|row| age(row) < RETENTION);
        self.dirty |= self.outcomes.len() != before;
        self.outcomes
            .back()
            .map(|row| now + RETENTION.saturating_sub(age(row)))
            .into_iter()
            .chain(self.undo_deadline())
            .min()
    }

    pub fn load_history(&mut self, keep_errors: bool, now: Instant, wall_ms: u64) {
        let Ok(data) = std::fs::read(history_path()) else {
            return;
        };
        let Ok(rows) = serde_json::from_slice::<VecDeque<Outcome>>(&data) else {
            return;
        };
        self.outcomes = rows
            .into_iter()
            .filter(|row| row.wall_ms <= wall_ms)
            .take(KEEP)
            .map(|mut row| {
                let age = Duration::from_millis(wall_ms.saturating_sub(row.wall_ms));
                row.at = now.checked_sub(age).unwrap_or(now);
                if !keep_errors {
                    self.dirty |= row.error.take().is_some();
                }
                row
            })
            .collect();
        self.expire(now, wall_ms);
    }

    pub fn save_history(&mut self, enabled: bool, keep_errors: bool) -> std::io::Result<()> {
        if enabled {
            let mut rows = self.outcomes.clone();
            if !keep_errors {
                for row in &mut rows {
                    row.error = None;
                }
            }
            crate::setup::write_file(&history_path(), &serde_json::to_vec(&rows)?)?;
        } else {
            match std::fs::remove_file(history_path()) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err),
            }
        }
        self.dirty = false;
        Ok(())
    }

    pub fn file_missing(&mut self, path: &std::path::Path) {
        if let Some(row) = self
            .outcomes
            .iter_mut()
            .find(|o| matches!(&o.key, OutcomeKey::Download(p) if p == path))
        {
            row.status = "File unavailable".into();
            self.dirty = true;
        }
    }
}

pub struct InboxRow<'a> {
    pub outcome: Option<&'a Outcome>,
    pub task: Option<&'a TaskView>,
}

impl Model {
    pub fn waiting_agents(&self) -> impl Iterator<Item = &TaskView> {
        self.tasks
            .iter()
            .filter(|t| t.is_agent() && t.needs_input() && self.visible(t))
            .filter(|_| {
                !self.inbox.focus_only
                    && matches!(self.inbox.filter, InboxFilter::All | InboxFilter::Attention)
            })
    }

    pub fn inbox_rows(&self) -> impl Iterator<Item = InboxRow<'_>> {
        self.waiting_agents()
            .map(|task| InboxRow {
                outcome: None,
                task: Some(task),
            })
            .chain(self.inbox.outcomes().map(|outcome| {
                let task = outcome.terminal.as_ref().and_then(|(id, started)| {
                    self.inbox_task(id).filter(|task| task.started == *started)
                });
                InboxRow {
                    outcome: Some(outcome),
                    task,
                }
            }))
    }

    pub fn inbox_count(&self) -> usize {
        self.waiting_agents().count() + self.inbox.outcomes().count()
    }

    pub fn inbox_headers(&self, first: usize, visible: usize) -> (bool, bool) {
        let waiting = self.waiting_agents().count();
        (first < waiting, waiting > 0 && first + visible > waiting)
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
        let (needs_you, activity) = self.inbox_headers(first, visible);
        81.0 + f64::from(INBOX_ROW_H) * visible.max(1) as f64
            + 18.0 * (u8::from(needs_you) + u8::from(activity)) as f64
            + if first > 0 || more { 30.0 } else { 0.0 }
    }

    pub fn inbox_task(&self, id: &str) -> Option<&TaskView> {
        self.tasks.iter().find(|t| t.id == id && self.visible(t))
    }

    pub fn task_outcome(&mut self, id: &str, now: Instant) {
        let Some(task) = self.inbox_task(id) else {
            return;
        };
        let failed = task.failed();
        let terminal = Some((task.id.clone(), task.started));
        let error = (failed && !task.stderr.is_empty()).then(|| {
            crate::secrets::mask(&task.stderr.join("\n"))
                .chars()
                .take(4096)
                .collect()
        });
        self.inbox.record(Outcome {
            key: OutcomeKey::Task(id.to_owned()),
            text: crate::secrets::mask(&task.label)
                .chars()
                .take(160)
                .collect(),
            status: if failed { "Failed" } else { "Finished" }.into(),
            tone: if failed { Tone::Error } else { Tone::Done },
            at: now,
            wall_ms: crate::timer::now_ms(),
            error,
            terminal,
        });
    }

    pub fn download_outcome(&mut self, name: &str, path: &std::path::Path, now: Instant) {
        self.inbox.record(Outcome {
            key: OutcomeKey::Download(path.to_owned()),
            text: name.chars().take(160).collect(),
            status: "Download ready".into(),
            tone: Tone::Info,
            at: now,
            wall_ms: crate::timer::now_ms(),
            error: None,
            terminal: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_filtered_history_is_undoable_and_preserves_live_activity() {
        let now = Instant::now();
        let mut model = Model::default();
        model.download_outcome("first", std::path::Path::new("first.zip"), now);
        model.download_outcome(
            "second",
            std::path::Path::new("second.zip"),
            now + Duration::from_secs(1),
        );
        let key = OutcomeKey::Download("first.zip".into());
        model.inbox.clear(Some(&key), now + Duration::from_secs(2));
        assert!(model.inbox.outcome(&key).is_none());
        model.inbox.undo(now + Duration::from_secs(3));
        assert_eq!(model.inbox.all_outcomes().count(), 2);

        model.inbox.filter = InboxFilter::Failed;
        assert_eq!(model.inbox_count(), 0);
        model.inbox.clear(None, now + Duration::from_secs(4));
        model.download_outcome(
            "new",
            std::path::Path::new("new.zip"),
            now + Duration::from_secs(5),
        );
        model.inbox.undo(now + Duration::from_secs(6));
        assert_eq!(model.inbox.all_outcomes().next().unwrap().text, "new");
        assert_eq!(model.inbox.all_outcomes().count(), 3);

        model.inbox.clear(None, now + Duration::from_secs(7));
        model.inbox.undo(now + Duration::from_secs(18));
        assert!(!model.inbox.has_history());
    }

    #[test]
    fn history_replaces_duplicates_and_is_bounded() {
        let now = Instant::now();
        let mut inbox = Inbox::default();
        for id in 0..120 {
            inbox.record(Outcome {
                key: OutcomeKey::Approval(id % 110),
                text: String::new(),
                status: "Expired".into(),
                tone: Tone::Warn,
                at: now,
                wall_ms: crate::timer::now_ms(),
                error: None,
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
