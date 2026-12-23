//! The Timer pane and the calendar heads-up.

use super::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TimerView {
    #[default]
    Countdowns,
    Focus,
    Stopwatch,
}

impl Model {
    pub fn glance_timer(&self, wall: u64) -> Option<&crate::timer::Timer> {
        self.timer
            .iter()
            .chain(self.countdowns.iter().map(|entry| &entry.timer))
            .min_by_key(|timer| (timer.paused_ms.is_some(), timer.remaining_ms(wall)))
    }

    /// Move a due timer to the finished card. Returns its kind when it just fired.
    pub fn finish_timer(&mut self, wall_ms: u64, now: Instant) -> Option<crate::timer::TimerKind> {
        if !self
            .timer
            .as_ref()
            .is_some_and(|t| t.remaining_ms(wall_ms) == 0)
        {
            return None;
        }
        let t = self.timer.take()?;
        if t.kind == crate::timer::TimerKind::Focus {
            self.focus_done += 1;
        }
        let kind = t.kind;
        self.pending_alarms.push_back((None, t));
        self.show_next_timer_alarm(now);
        Some(kind)
    }

    pub fn finish_countdowns(&mut self, wall: u64, now: Instant) -> bool {
        let mut finished = Vec::new();
        self.countdowns.retain(|entry| {
            if entry.timer.paused_ms.is_none() && entry.timer.remaining_ms(wall) == 0 {
                finished.push((Some(entry.id), entry.timer.clone()));
                false
            } else {
                true
            }
        });
        finished.sort_by_key(|(_, timer)| timer.ends_ms);
        let changed = !finished.is_empty();
        self.pending_alarms.extend(finished);
        self.show_next_timer_alarm(now);
        changed
    }

    pub fn show_next_timer_alarm(&mut self, now: Instant) {
        if self.timer_done.is_none() {
            if let Some((id, timer)) = self.pending_alarms.pop_front() {
                self.countdown_alarm = id;
                self.timer_done = Some((timer.kind, now));
                self.timer_last = Some(timer);
            }
        }
    }

    pub fn save_timers(&self) {
        crate::timer::save(self.timer.as_ref(), &self.countdowns);
    }

    /// A new "next event". The heads-up is due `lead` before it starts, or at once if that
    /// moment has passed; an event whose heads-up was already shown isn't armed again.
    pub fn set_calendar(
        &mut self,
        ev: Option<crate::calendar::NextEvent>,
        wall_ms: i64,
        lead_ms: i64,
        now: Instant,
    ) {
        self.calendar = match ev {
            Some(e) if self.calendar_seen.as_ref() != Some(&(e.subject.clone(), e.start_ms)) => {
                let wait = (e.start_ms - lead_ms - wall_ms).max(0) as u64;
                Some((e, now + Duration::from_millis(wait)))
            }
            _ => None,
        };
    }

    /// The event whose heads-up is due now, once; it is then remembered as seen.
    pub fn calendar_due(&mut self, now: Instant) -> Option<crate::calendar::NextEvent> {
        let due = self.calendar.as_ref().is_some_and(|(_, at)| now >= *at);
        if !due {
            return None;
        }
        let (e, _) = self.calendar.take()?;
        self.calendar_seen = Some((e.subject.clone(), e.start_ms));
        Some(e)
    }
}
