use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTimeEx,
    TzSpecificLocalTimeToSystemTimeEx,
};

const EPOCH_TICKS: u64 = 116_444_736_000_000_000;
const DAY_TICKS: u64 = 864_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Daily,
    Weekly,
}

impl Repeat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
        }
    }

    pub fn next_after(self, deadline: u64, now: u64) -> Option<u64> {
        let period = match self {
            Self::Daily => DAY_TICKS,
            Self::Weekly => 7 * DAY_TICKS,
        };
        let anchor = to_ticks(&to_local(deadline)?)?;
        let current = to_ticks(&to_local(now)?)?;
        // Jump past missed occurrences in local calendar time. A DST gap skips one
        // occurrence, preserving the original local time of day for the next one.
        let n = current.saturating_sub(anchor) / period;
        (n.max(1)..=n.max(1) + 2).find_map(|n| {
            let local = from_ticks(anchor.checked_add(n.checked_mul(period)?)?)?;
            from_local(&local).filter(|next| *next > now)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderTime {
    InMinutes(u32),
    At(u64),
    RepeatingAt(u64, Repeat),
}

impl ReminderTime {
    pub fn relative(duration: &str) -> Option<Self> {
        let (unit, digits) = duration.as_bytes().split_last()?;
        let factor = match unit.to_ascii_lowercase() {
            b'm' => 1,
            b'h' => 60,
            b'd' => 1440,
            _ => return None,
        };
        let minutes = std::str::from_utf8(digits)
            .ok()?
            .parse::<u32>()
            .ok()?
            .checked_mul(factor)?;
        (1..=43_200)
            .contains(&minutes)
            .then_some(Self::InMinutes(minutes))
    }

    pub fn local(date: &str, time: &str) -> Option<Self> {
        let (year, rest) = date.split_once('-')?;
        let (month, day) = rest.split_once('-')?;
        let (hour, minute) = time.split_once(':')?;
        let number = |text: &str, width| {
            (text.len() == width && text.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| text.parse::<u16>().ok())
                .flatten()
        };
        let local = SYSTEMTIME {
            wYear: number(year, 4)?,
            wMonth: number(month, 2)?,
            wDay: number(day, 2)?,
            wHour: number(hour, 2)?,
            wMinute: number(minute, 2)?,
            ..Default::default()
        };
        from_local(&local).map(Self::At)
    }

    pub fn repeat(self) -> Option<Repeat> {
        match self {
            Self::RepeatingAt(_, repeat) => Some(repeat),
            _ => None,
        }
    }

    pub fn deadline(self, now: u64) -> u64 {
        match self {
            Self::InMinutes(minutes) => now + u64::from(minutes) * 60_000,
            Self::At(deadline) | Self::RepeatingAt(deadline, _) => deadline,
        }
    }

    pub fn preview(self, now: u64) -> String {
        let deadline = self.deadline(now);
        let clock = crate::timer::clock(deadline);
        let date = crate::timer::local_day(deadline);
        let when = if date == crate::timer::local_day(now) {
            format!("Today at {clock}")
        } else {
            format!(
                "{:04}-{:02}-{:02} at {clock}",
                date / 10_000,
                date / 100 % 100,
                date % 100
            )
        };
        match self.repeat() {
            Some(repeat) => format!("{when} · {}", repeat.label()),
            None => when,
        }
    }

    pub fn edit_query(deadline: u64, repeat: Option<Repeat>) -> Option<String> {
        let local = to_local(deadline)?;
        let prefix = match repeat {
            Some(Repeat::Daily) => "remind daily at",
            Some(Repeat::Weekly) => "remind weekly at",
            None => "remind at",
        };
        Some(format!(
            "{prefix} {:04}-{:02}-{:02} {:02}:{:02}",
            local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute
        ))
    }
}

fn to_ticks(time: &SYSTEMTIME) -> Option<u64> {
    let mut filetime = FILETIME::default();
    unsafe { SystemTimeToFileTime(time, &mut filetime).ok()? };
    Some((u64::from(filetime.dwHighDateTime) << 32) | u64::from(filetime.dwLowDateTime))
}

fn from_ticks(ticks: u64) -> Option<SYSTEMTIME> {
    let filetime = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut time = SYSTEMTIME::default();
    unsafe { FileTimeToSystemTime(&filetime, &mut time).ok()? };
    Some(time)
}

fn to_local(ms: u64) -> Option<SYSTEMTIME> {
    let utc = from_ticks(ms.checked_mul(10_000)?.checked_add(EPOCH_TICKS)?)?;
    let mut local = SYSTEMTIME::default();
    unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut local).ok()? };
    Some(local)
}

fn from_local(local: &SYSTEMTIME) -> Option<u64> {
    let mut utc = SYSTEMTIME::default();
    // The round-trip rejects nonexistent wall times in the spring DST gap.
    unsafe { TzSpecificLocalTimeToSystemTimeEx(None, local, &mut utc).ok()? };
    let ms = to_ticks(&utc)?.checked_sub(EPOCH_TICKS)? / 10_000;
    let roundtrip = to_local(ms)?;
    if (
        local.wYear,
        local.wMonth,
        local.wDay,
        local.wHour,
        local.wMinute,
    ) != (
        roundtrip.wYear,
        roundtrip.wMonth,
        roundtrip.wDay,
        roundtrip.wHour,
        roundtrip.wMinute,
    ) {
        return None;
    }
    Some(ms)
}

#[cfg(test)]
mod tests {
    use super::ReminderTime;

    #[test]
    fn wall_time_validates_the_calendar_and_round_trips() {
        for (date, time) in [
            ("2032-02-30", "13:45"),
            ("2032-02-29", "24:00"),
            ("2032-2-29", "3:45"),
        ] {
            assert_eq!(ReminderTime::local(date, time), None);
        }
        let time = ReminderTime::local("2032-02-29", "13:45").unwrap();
        assert_eq!(crate::timer::local_day(time.deadline(0)), 20320229);
        assert!(time.preview(0).starts_with("2032-02-29 at "));
    }
}
