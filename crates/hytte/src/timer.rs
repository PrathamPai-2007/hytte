//! One glanceable timer (plain / focus / break). Wall-clock based so sleep and
//! restarts stay correct; the UI redraws it at 1 Hz only while it is active.

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimerKind {
    Plain,
    Focus,
    Break,
}

impl TimerKind {
    pub fn name(self) -> &'static str {
        match self {
            TimerKind::Plain => "Timer",
            TimerKind::Focus => "Focus",
            TimerKind::Break => "Break",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Timer {
    pub kind: TimerKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub total_ms: u64,
    /// Unix epoch ms.
    pub ends_ms: u64,
    /// Remaining ms while paused.
    #[serde(default)]
    pub paused_ms: Option<u64>,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl Timer {
    pub fn start(kind: TimerKind, minutes: u32, now: u64) -> Self {
        let total_ms = minutes.max(1) as u64 * 60_000;
        Self {
            kind,
            label: None,
            total_ms,
            ends_ms: now + total_ms,
            paused_ms: None,
        }
    }
    pub fn remaining_ms(&self, now: u64) -> u64 {
        self.paused_ms
            .unwrap_or_else(|| self.ends_ms.saturating_sub(now))
    }
    pub fn toggle_pause(&mut self, now: u64) {
        match self.paused_ms.take() {
            Some(left) => self.ends_ms = now + left,
            None => self.paused_ms = Some(self.remaining_ms(now)),
        }
    }
    /// Fraction left, 0..1.
    pub fn frac(&self, now: u64) -> f32 {
        (self.remaining_ms(now) as f32 / self.total_ms.max(1) as f32).clamp(0.0, 1.0)
    }
    pub fn add_minutes(&mut self, m: u64) {
        self.ends_ms += m * 60_000;
        self.total_ms += m * 60_000;
        if let Some(p) = &mut self.paused_ms {
            *p += m * 60_000;
        }
    }
}

/// "m:ss", or "h:mm:ss" past an hour. Rounds up so 0:00 only shows at the end.
#[derive(Default)]
pub struct Stopwatch {
    started: Option<std::time::Instant>,
    elapsed: std::time::Duration,
    pub laps: Vec<std::time::Duration>,
}

impl Stopwatch {
    pub fn running(&self) -> bool {
        self.started.is_some()
    }

    pub fn elapsed(&self, now: std::time::Instant) -> std::time::Duration {
        self.elapsed
            + self.started.map_or(std::time::Duration::ZERO, |start| {
                now.saturating_duration_since(start)
            })
    }

    pub fn toggle(&mut self, now: std::time::Instant) {
        if self.running() {
            self.elapsed = self.elapsed(now);
            self.started = None;
        } else {
            self.started = Some(now);
        }
    }

    pub fn lap(&mut self, now: std::time::Instant) {
        if self.running() && self.laps.len() < 100 {
            self.laps.push(self.elapsed(now));
        }
    }
}

#[cfg(test)]
#[test]
fn stopwatch_laps_exclude_paused_time() {
    use std::time::{Duration, Instant};
    let now = Instant::now();
    let at = |seconds| now + Duration::from_secs(seconds);
    let mut stopwatch = Stopwatch::default();
    stopwatch.toggle(now);
    stopwatch.lap(at(2));
    stopwatch.toggle(at(3));
    stopwatch.lap(at(9));
    stopwatch.toggle(at(10));
    stopwatch.lap(at(12));
    assert_eq!(
        stopwatch.laps,
        [Duration::from_secs(2), Duration::from_secs(5)]
    );
    assert_eq!(stopwatch.elapsed(at(13)), Duration::from_secs(6));
}

pub fn stopwatch_time(elapsed: std::time::Duration) -> String {
    format!(
        "{}.{:02}",
        fmt(elapsed.as_secs() * 1000),
        elapsed.subsec_millis() / 10
    )
}

pub fn fmt(ms: u64) -> String {
    let s = ms.div_ceil(1000);
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Minutes of the break that follows focus session number `done` (1-based).
pub fn break_minutes(done: u32, rounds: u32, short: u32, long: u32) -> u32 {
    if rounds > 0 && done.is_multiple_of(rounds) {
        long
    } else {
        short
    }
}

/// The round dots of a focus cycle: (filled, total). `done` focus sessions are finished and
/// `running` says one is in progress; after the last round of a cycle all dots stay filled
/// through the long break.
pub fn round_dots(done: u32, rounds: u32, running: bool) -> (u32, u32) {
    let total = rounds.max(1);
    let in_cycle = done % total;
    if done > 0 && in_cycle == 0 && !running {
        return (total, total);
    }
    ((in_cycle + running as u32).min(total), total)
}

/// Wheel notches -> minutes: 1-minute steps under 10, 5-minute steps above.
/// Typing the minutes on the setup card: a digit soon after the last one (`fresh` false)
/// extends the number ("2", "5" is 25), otherwise it starts a new one. 1 to 180.
pub fn typed(m: u32, digit: u32, fresh: bool) -> u32 {
    let n = if fresh { digit } else { m * 10 + digit };
    match n {
        // Too long: start over from this digit. A 0 can't start a number.
        n if n > 180 || n == 0 => match digit {
            0 => m,
            d => d,
        },
        n => n,
    }
}

pub fn nudge(m: u32, steps: i32) -> u32 {
    let mut m = m as i32;
    for _ in 0..steps.abs() {
        m += match (steps > 0, m) {
            (true, 0..=9) => 1,
            (true, _) => 5,
            (false, 0..=10) => -1,
            (false, _) => -5,
        };
    }
    m.clamp(1, 180) as u32
}

fn path() -> std::path::PathBuf {
    crate::config::data_dir().join("timer.json")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Countdown {
    pub id: u64,
    pub timer: Timer,
}

#[derive(Serialize, Deserialize)]
struct TimerFile {
    version: u8,
    primary: Option<Timer>,
    countdowns: Vec<Countdown>,
}

pub fn save(primary: Option<&Timer>, countdowns: &[Countdown]) {
    let file = TimerFile {
        version: 1,
        primary: primary.cloned(),
        countdowns: countdowns.to_vec(),
    };
    if let Err(err) = serde_json::to_vec(&file)
        .map_err(std::io::Error::other)
        .and_then(|bytes| crate::setup::write_file(&path(), &bytes))
    {
        crate::logging::line(&format!("Could not save timers: {err}"));
    }
}

fn decode_timers(bytes: &[u8]) -> Option<(Option<Timer>, Vec<Countdown>)> {
    if let Ok(file) = serde_json::from_slice::<TimerFile>(bytes) {
        return (file.version == 1).then_some((file.primary, file.countdowns));
    }
    let legacy = serde_json::from_slice::<Timer>(bytes).ok()?;
    Some((Some(legacy), Vec::new()))
}

#[cfg(test)]
#[test]
fn timer_file_migrates_a_paused_focus_and_round_trips_concurrent_countdowns() {
    let legacy = br#"{"kind":"Focus","total_ms":1500000,"ends_ms":1700000,"paused_ms":500000}"#;
    let (primary, countdowns) = decode_timers(legacy).unwrap();
    assert!(countdowns.is_empty());
    assert_eq!(primary.as_ref().unwrap().paused_ms, Some(500000));
    assert_eq!(primary.as_ref().unwrap().label, None);
    let mut timer = Timer::start(TimerKind::Plain, 5, 1000);
    timer.label = Some("Tea".into());
    let file = TimerFile {
        version: 1,
        primary,
        countdowns: vec![Countdown { id: 7, timer }],
    };
    let (primary, countdowns) = decode_timers(&serde_json::to_vec(&file).unwrap()).unwrap();
    assert_eq!(primary.unwrap().kind, TimerKind::Focus);
    assert_eq!(countdowns[0].id, 7);
    assert_eq!(countdowns[0].timer.label.as_deref(), Some("Tea"));
    assert_eq!(countdowns[0].timer.remaining_ms(1000), 300_000);
}

pub fn load() -> (Option<Timer>, Vec<Countdown>) {
    std::fs::read(path())
        .ok()
        .and_then(|bytes| decode_timers(&bytes))
        .unwrap_or_default()
}

/// One alarm phrase: a soft rising chord of three bell notes (C5, E5, G5, a quiet octave
/// overtone each, a gentle attack and a slow decay) and a long pause, 22.05 kHz mono 16-bit
/// WAV. Looped while a finished timer rings. Quiet and unhurried on purpose: it should be
/// noticed, not startle.
pub fn chime_wav() -> Vec<u8> {
    const SR: u32 = 22_050;
    let mut pcm: Vec<i16> = vec![];
    for (hz, secs) in [
        (523.25f32, 0.42f32),
        (659.25, 0.42),
        (783.99, 1.2),
        (0.0, 1.6),
    ] {
        let n = (SR as f32 * secs) as usize;
        for i in 0..n {
            let t = i as f32 / SR as f32;
            // A 30 ms swell in, a slow decay, and a short release so a note never ends on a click.
            let release = ((n - i) as f32 / (SR as f32 * 0.025)).min(1.0);
            let env = (t / 0.03).min(1.0) * (-3.2 * t).exp() * release;
            let ph = t * hz * std::f32::consts::TAU;
            let v = (ph.sin() + 0.08 * (2.0 * ph).sin()) * env * 0.24;
            pcm.push((v * i16::MAX as f32) as i16);
        }
    }
    let data = (pcm.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend(b"RIFF");
    w.extend((36 + data).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes()); // PCM
    w.extend(1u16.to_le_bytes()); // mono
    w.extend(SR.to_le_bytes());
    w.extend((SR * 2).to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend(data.to_le_bytes());
    for s in pcm {
        w.extend(s.to_le_bytes());
    }
    w
}

/// Start (looping) or stop the alarm.
#[cfg(windows)]
pub fn play_wav(path: &str, looped: bool) -> bool {
    use windows::Win32::Media::Audio::{
        PlaySoundW, SND_ASYNC, SND_FILENAME, SND_LOOP, SND_NODEFAULT, SND_NOSTOP,
    };
    let path = std::path::Path::new(path);
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
    {
        return false;
    }
    let flags =
        SND_ASYNC | SND_FILENAME | SND_NODEFAULT | if looped { SND_LOOP } else { SND_NOSTOP };
    let path = windows::core::HSTRING::from(path.as_os_str());
    unsafe { PlaySoundW(&path, None, flags).as_bool() }
}

#[cfg(windows)]
pub fn play_chime(looped: bool) {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_LOOP, SND_MEMORY, SND_NOSTOP};
    static WAV: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let wav = WAV.get_or_init(chime_wav);
    unsafe {
        let _ = PlaySoundW(
            windows::core::PCWSTR(wav.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | if looped { SND_LOOP } else { SND_NOSTOP },
        );
    }
}

pub fn ring(on: bool, sound_file: &str) {
    #[cfg(windows)]
    {
        if on {
            if !play_wav(sound_file, true) {
                play_chime(true);
            }
        } else {
            unsafe {
                let _ = windows::Win32::Media::Audio::PlaySoundW(
                    windows::core::PCWSTR::null(),
                    None,
                    Default::default(),
                );
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (on, sound_file);
    }
}

/// The local calendar date of a moment (Unix ms) as yyyymmdd, 0 when it can't be told.
pub fn local_day(unix_ms: u64) -> u32 {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
        let ft = unix_ms * 10_000 + 116_444_736_000_000_000;
        let ft = FILETIME {
            dwLowDateTime: ft as u32,
            dwHighDateTime: (ft >> 32) as u32,
        };
        let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        unsafe {
            if FileTimeToSystemTime(&ft, &mut utc).is_err()
                || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
            {
                return 0;
            }
        }
        local.wYear as u32 * 10_000 + local.wMonth as u32 * 100 + local.wDay as u32
    }
    #[cfg(not(windows))]
    {
        // ponytail: the UTC date off Windows, where the pill does not run anyway.
        (unix_ms / 86_400_000) as u32
    }
}

/// A wall-clock moment (Unix ms) as the user's local short time, "14:35" or "2:35 PM".
pub fn clock(unix_ms: u64) -> String {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
        use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
        // 100 ns ticks since 1601.
        let ft = unix_ms * 10_000 + 116_444_736_000_000_000;
        let ft = FILETIME {
            dwLowDateTime: ft as u32,
            dwHighDateTime: (ft >> 32) as u32,
        };
        let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        let mut buf = [0u16; 32];
        unsafe {
            if FileTimeToSystemTime(&ft, &mut utc).is_err()
                || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
            {
                return String::new();
            }
            let n = GetTimeFormatEx(None, TIME_NOSECONDS, Some(&local), None, Some(&mut buf));
            String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)])
        }
    }
    #[cfg(not(windows))]
    {
        let _ = unix_ms;
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_survives_a_sleep_gap() {
        let t = Timer::start(TimerKind::Focus, 25, 1_000);
        assert_eq!(t.remaining_ms(1_000), 25 * 60_000);
        assert_eq!(t.remaining_ms(1_000 + 10 * 60_000), 15 * 60_000);
        assert_eq!(t.remaining_ms(u64::MAX), 0, "past the end clamps to zero");
        assert!((t.frac(1_000 + 5 * 60_000) - 0.8).abs() < 1e-4);
    }

    #[test]
    fn pause_freezes_and_resume_continues() {
        let mut t = Timer::start(TimerKind::Plain, 10, 0);
        t.toggle_pause(60_000);
        assert_eq!(t.remaining_ms(999_999), 9 * 60_000);
        t.add_minutes(1);
        t.toggle_pause(100_000);
        assert_eq!(t.remaining_ms(100_000 + 60_000), 9 * 60_000);
    }

    #[test]
    fn extend_and_format() {
        let mut t = Timer::start(TimerKind::Plain, 1, 0);
        t.add_minutes(5);
        assert_eq!(t.remaining_ms(0), 6 * 60_000);
        assert_eq!(fmt(61_000), "1:01");
        assert_eq!(fmt(1), "0:01");
        assert_eq!(fmt(3_600_000), "1:00:00");
    }

    #[test]
    fn long_break_every_fourth_focus() {
        let b: Vec<u32> = (1..=8).map(|n| break_minutes(n, 4, 5, 15)).collect();
        assert_eq!(b, [5, 5, 5, 15, 5, 5, 5, 15]);
    }

    #[test]
    fn wheel_steps_by_one_then_five() {
        assert_eq!(typed(25, 4, true), 4);
        assert_eq!(typed(4, 5, false), 45);
        assert_eq!(typed(12, 0, false), 120);
        assert_eq!(
            typed(45, 0, false),
            45,
            "450 is too long and 0 can't start over"
        );
        assert_eq!(typed(18, 5, false), 5, "185 is too long: starts over");
        assert_eq!(typed(25, 0, true), 25, "a leading 0 is ignored");
        assert_eq!(nudge(25, 2), 35);
        assert_eq!(nudge(25, -3), 10);
        assert_eq!(nudge(10, -1), 9);
        assert_eq!(nudge(1, -9), 1);
        assert_eq!(nudge(178, 5), 180);
    }

    #[test]
    fn persistence_round_trips() {
        let t = Timer::start(TimerKind::Break, 5, 42);
        let back: Timer = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!((back.kind, back.ends_ms), (TimerKind::Break, t.ends_ms));
    }

    #[test]
    fn chime_is_a_valid_wav() {
        let w = chime_wav();
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(
            u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize,
            w.len() - 8
        );
        // One looped phrase, a few seconds of 16-bit mono.
        assert!(w.len() < 200_000);
        // Soft: well under full scale.
        let peak = w[44..]
            .chunks(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
            .max()
            .unwrap();
        assert!(peak < (i16::MAX as f32 * 0.3) as u16, "peak {peak}");
    }

    #[test]
    fn round_dots_follow_the_cycle() {
        // Four rounds: nothing yet, one running, two done and a third running.
        assert_eq!(round_dots(0, 4, false), (0, 4));
        assert_eq!(round_dots(0, 4, true), (1, 4));
        assert_eq!(round_dots(2, 4, true), (3, 4));
        // The last round of a cycle finishes: all filled during the long break, then a fresh cycle.
        assert_eq!(round_dots(4, 4, false), (4, 4));
        assert_eq!(round_dots(4, 4, true), (1, 4));
        assert_eq!(round_dots(5, 4, false), (1, 4));
        // A zero setting can't divide by zero.
        assert_eq!(round_dots(3, 0, true), (1, 1));
    }
}
