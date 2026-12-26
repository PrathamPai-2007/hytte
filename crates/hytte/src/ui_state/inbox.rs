//! Session activity and references back to the live UI actions.

use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::time::Duration;

pub const INBOX_PAGE: usize = 3;
pub const INBOX_ROW_H: f32 = 51.0;
const KEEP: usize = 100;
const UNDO_TIME: Duration = Duration::from_secs(10);
const RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const SNOOZE_MS: u64 = 15 * 60 * 1000;

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub enum InboxFilter {
    #[default]
    All,
    Attention,
    Failed,
    Downloads,
    Snoozed,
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

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct OutcomeReview {
    pub pinned: bool,
    pub snoozed_until: Option<u64>,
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
    #[serde(default)]
    pub review: OutcomeReview,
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
            review: OutcomeReview::default(),
        }
    }

    pub fn can_snooze(&self) -> bool {
        self.review.snoozed_until.is_some()
            || self.error.is_some()
            || self.terminal.is_some()
            || (matches!(self.key, OutcomeKey::Download(_)) && self.status != "File unavailable")
    }

    fn group_key(&self) -> impl std::hash::Hash + Eq + '_ {
        (
            std::mem::discriminant(&self.key),
            std::mem::discriminant(&self.tone),
            self.text.as_str(),
            self.status.as_str(),
            self.error.as_deref(),
        )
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
    pub expanded: Option<OutcomeKey>,
}

impl Inbox {
    pub fn record(&mut self, mut outcome: Outcome) {
        if let Some(previous) = self.outcome(&outcome.key) {
            outcome.review.pinned = previous.review.pinned;
        }
        self.outcomes.retain(|old| old.key != outcome.key);
        self.outcomes.push_front(outcome);
        self.keep_bounded();
        self.unread = true;
        self.dirty = true;
    }

    pub fn outcomes(&self) -> impl Iterator<Item = &Outcome> {
        self.outcomes_for(self.filter)
    }

    fn outcomes_for(&self, filter: InboxFilter) -> impl Iterator<Item = &Outcome> {
        self.outcomes
            .iter()
            .filter(|row| row.review.pinned)
            .chain(self.outcomes.iter().filter(|row| !row.review.pinned))
            .filter(move |row| Self::matches_view(row, filter, self.focus_only, self.last_focus))
    }

    fn matches_view(
        row: &Outcome,
        filter: InboxFilter,
        focus_only: bool,
        period: Option<(Instant, Instant)>,
    ) -> bool {
        (row.review.snoozed_until.is_some() == (filter == InboxFilter::Snoozed))
            && (!focus_only || period.is_some_and(|(from, to)| (from..=to).contains(&row.at)))
            && match filter {
                InboxFilter::All | InboxFilter::Snoozed => true,
                InboxFilter::Attention => matches!(row.tone, Tone::Error | Tone::Warn),
                InboxFilter::Failed => matches!(row.tone, Tone::Error),
                InboxFilter::Downloads => matches!(row.key, OutcomeKey::Download(_)),
            }
    }

    pub fn all_outcomes(&self) -> impl Iterator<Item = &Outcome> {
        self.outcomes.iter()
    }

    pub fn outcome(&self, key: &OutcomeKey) -> Option<&Outcome> {
        self.outcomes.iter().find(|row| &row.key == key)
    }

    pub fn toggle_pin(&mut self, key: &OutcomeKey) {
        if let Some(row) = self.outcomes.iter_mut().find(|row| &row.key == key) {
            row.review.pinned = !row.review.pinned;
            self.dirty = true;
        }
    }

    pub fn toggle_snooze(&mut self, key: &OutcomeKey, wall_ms: u64) {
        if let Some(row) = self
            .outcomes
            .iter_mut()
            .find(|row| &row.key == key && row.can_snooze())
        {
            row.review.snoozed_until = if row.review.snoozed_until.is_some() {
                self.unread = true;
                None
            } else {
                Some(wall_ms.saturating_add(SNOOZE_MS))
            };
            self.dirty = true;
        }
    }

    fn keep_bounded(&mut self) {
        while self.outcomes.len() > KEEP {
            let index = self
                .outcomes
                .iter()
                .rposition(|row| !row.review.pinned)
                .unwrap_or(KEEP);
            self.outcomes.remove(index);
        }
    }

    fn grouped(&self) -> Vec<Vec<&Outcome>> {
        let mut positions = HashMap::new();
        let mut groups: Vec<Vec<&Outcome>> = Vec::new();
        for row in self.outcomes() {
            if row.review.pinned || row.review.snoozed_until.is_some() {
                groups.push(vec![row]);
            } else {
                let index = *positions.entry(row.group_key()).or_insert(groups.len());
                if let Some(group) = groups.get_mut(index) {
                    group.push(row);
                } else {
                    groups.push(vec![row]);
                }
            }
        }
        groups
    }

    pub fn reveal(&mut self, key: &OutcomeKey) {
        if self
            .outcome(key)
            .is_some_and(|row| row.review.snoozed_until.is_some())
        {
            self.filter = InboxFilter::Snoozed;
        }
        self.expanded = self.grouped().into_iter().find_map(|group| {
            (group.len() > 1 && group.iter().any(|row| &row.key == key))
                .then(|| group[0].key.clone())
        });
    }

    pub fn clear(&mut self, key: Option<&OutcomeKey>, now: Instant) {
        let mut removed = Vec::new();
        let (filter, focus_only, period) = (self.filter, self.focus_only, self.last_focus);
        self.outcomes.retain(|row| {
            if key.map_or_else(
                || !row.review.pinned && Self::matches_view(row, filter, focus_only, period),
                |key| &row.key == key,
            ) {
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
                self.keep_bounded();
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
        self.outcomes
            .retain(|row| row.review.pinned || age(row) < RETENTION);
        self.dirty |= self.outcomes.len() != before;
        let mut next = self.undo_deadline();
        for row in &mut self.outcomes {
            if row
                .review
                .snoozed_until
                .is_some_and(|until| wall_ms >= until)
            {
                row.review.snoozed_until = None;
                self.unread = true;
                self.dirty = true;
            }
            let retention = (!row.review.pinned).then(|| now + RETENTION.saturating_sub(age(row)));
            let snoozed = row
                .review
                .snoozed_until
                .map(|until| now + Duration::from_millis((until - wall_ms).min(SNOOZE_MS)));
            next = next.into_iter().chain(retention).chain(snoozed).min();
        }
        next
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
    pub repeats: usize,
}

impl Model {
    // Opening Inbox resets the view, so ignore the previous filter and focus period.
    pub fn has_inbox_items(&self) -> bool {
        !self.inbox.outcomes.is_empty() || self.pending_agents().next().is_some()
    }

    fn pending_agents(&self) -> impl Iterator<Item = &TaskView> {
        self.tasks
            .iter()
            .filter(|t| t.is_agent() && t.needs_input() && self.visible(t))
    }

    pub fn waiting_agents(&self) -> impl Iterator<Item = &TaskView> {
        self.waiting_agents_for(self.inbox.filter)
    }

    fn waiting_agents_for(&self, filter: InboxFilter) -> impl Iterator<Item = &TaskView> {
        self.pending_agents().filter(move |_| {
            !self.inbox.focus_only && matches!(filter, InboxFilter::All | InboxFilter::Attention)
        })
    }

    pub fn inbox_filter_count(&self, filter: InboxFilter) -> usize {
        self.waiting_agents_for(filter).count() + self.inbox.outcomes_for(filter).count()
    }

    pub fn inbox_rows(&self) -> impl Iterator<Item = InboxRow<'_>> {
        self.waiting_agents()
            .map(|task| InboxRow {
                outcome: None,
                task: Some(task),
                repeats: 1,
            })
            .chain(self.inbox.grouped().into_iter().flat_map(move |group| {
                let repeats = group.len();
                let expanded = self.inbox.expanded.as_ref() == Some(&group[0].key);
                group
                    .into_iter()
                    .take(if expanded { repeats } else { 1 })
                    .enumerate()
                    .map(move |(i, outcome)| {
                        let task = outcome.terminal.as_ref().and_then(|(id, started)| {
                            self.inbox_task(id).filter(|task| task.started == *started)
                        });
                        InboxRow {
                            outcome: Some(outcome),
                            task,
                            repeats: if i == 0 { repeats } else { 1 },
                        }
                    })
            }))
    }

    pub fn inbox_count(&self) -> usize {
        self.inbox_rows().count()
    }

    /// Each page starts with a heading, including when a group continues from the prior page.
    pub fn inbox_page_rows(
        &self,
        first: usize,
        visible: usize,
        today: u32,
    ) -> impl Iterator<Item = (Option<&'static str>, InboxRow<'_>)> {
        self.inbox_rows()
            .skip(first)
            .take(visible)
            .scan(None, move |previous, row| {
                let group = match row.outcome {
                    None => "Needs you",
                    Some(o) if o.review.snoozed_until.is_some() => "Snoozed",
                    Some(o) if o.review.pinned => "Pinned",
                    Some(o) if today != 0 && crate::timer::local_day(o.wall_ms) == today => "Today",
                    Some(_) => "Earlier",
                };
                let heading = (*previous != Some(group)).then_some(group);
                *previous = Some(group);
                Some((heading, row))
            })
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
        if visible == 0 {
            return 108.0;
        }
        let today = crate::timer::local_day(crate::timer::now_ms());
        let headings = self
            .inbox_page_rows(first, visible, today)
            .filter(|(heading, _)| heading.is_some())
            .count();
        81.0 + f64::from(INBOX_ROW_H) * visible as f64
            + 18.0 * headings as f64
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
            review: OutcomeReview::default(),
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
            review: OutcomeReview::default(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_filtered_history_is_undoable_and_preserves_hidden_activity() {
        let now = Instant::now();
        let mut model = Model::default();
        assert!(!model.has_inbox_items());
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
        assert!(model.has_inbox_items());
        assert_eq!(model.inbox_filter_count(InboxFilter::Downloads), 2);
        model.inbox.clear(None, now + Duration::from_secs(4));
        assert_eq!(model.inbox.all_outcomes().count(), 2);
        model.inbox.filter = InboxFilter::Downloads;
        model.inbox.focus_only = true;
        model.inbox.last_focus = Some((now, now));
        assert_eq!(model.inbox_filter_count(InboxFilter::Downloads), 1);
        model.inbox.clear(None, now + Duration::from_secs(4));
        assert_eq!(model.inbox.all_outcomes().count(), 1);
        assert!(model.inbox.outcome(&key).is_none());
        model.download_outcome(
            "new",
            std::path::Path::new("new.zip"),
            now + Duration::from_secs(5),
        );
        model.inbox.undo(now + Duration::from_secs(6));
        assert_eq!(model.inbox.all_outcomes().next().unwrap().text, "new");
        assert_eq!(model.inbox.all_outcomes().count(), 3);

        model.inbox.focus_only = false;
        model.inbox.filter = InboxFilter::All;
        model.inbox.clear(None, now + Duration::from_secs(7));
        model.inbox.undo(now + Duration::from_secs(18));
        assert!(model.inbox.all_outcomes().next().is_none());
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
                review: OutcomeReview::default(),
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

    #[test]
    fn groups_expand_and_pins_survive_bulk_clear() {
        let now = Instant::now();
        let mut model = Model::default();
        model.download_outcome("report.zip", std::path::Path::new("a/report.zip"), now);
        model.download_outcome("report.zip", std::path::Path::new("b/report.zip"), now);
        let first = OutcomeKey::Download("a/report.zip".into());
        assert_eq!(model.inbox_rows().next().unwrap().repeats, 2);
        assert_eq!(model.inbox_count(), 1);
        model.inbox.reveal(&first);
        assert_eq!(model.inbox_count(), 2);
        model.inbox.toggle_pin(&first);
        model.inbox.clear(None, now);
        assert_eq!(model.inbox_count(), 1);
        assert!(model.inbox.outcome(&first).unwrap().review.pinned);
        let stored = serde_json::to_vec(model.inbox.outcome(&first).unwrap()).unwrap();
        let decoded: Outcome = serde_json::from_slice(&stored).unwrap();
        assert!(decoded.review.pinned);
    }

    #[test]
    fn snoozed_download_returns_and_marks_inbox_unread() {
        let now = Instant::now();
        let wall = crate::timer::now_ms();
        let mut model = Model::default();
        model.download_outcome("report.zip", std::path::Path::new("report.zip"), now);
        let key = OutcomeKey::Download("report.zip".into());
        model.inbox.toggle_snooze(&key, wall);
        model.inbox.unread = false;
        assert_eq!(model.inbox_count(), 0);
        assert_eq!(model.inbox_filter_count(InboxFilter::Snoozed), 1);
        assert_eq!(
            model.inbox.expire(now, wall),
            Some(now + Duration::from_millis(SNOOZE_MS))
        );
        model
            .inbox
            .expire(now + Duration::from_millis(SNOOZE_MS), wall + SNOOZE_MS);
        assert_eq!(model.inbox_count(), 1);
        assert!(model.inbox.unread);
    }
}
