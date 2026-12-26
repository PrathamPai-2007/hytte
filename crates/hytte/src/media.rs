//! Media cockpit via GSMTC.
//! Event-driven: WinRT callbacks only poke a channel; one thread re-reads
//! state. A lightweight status check catches missed or early notifications. Album art is decoded once per track to 64x64 premultiplied BGRA.

use crate::ui_state::UiEvent;
use crossbeam_channel::Sender;

#[derive(Debug, Clone, Copy)]
pub enum Cmd {
    Prev,
    Toggle,
    /// Pause (never starts playback, unlike Toggle).
    Pause,
    Next,
    /// Jump to this position (ms) in the current track.
    Seek(u64),
}

pub fn spawn_watcher(ui_tx: Sender<UiEvent>) {
    std::thread::spawn(move || {
        #[cfg(windows)]
        crate::proc::eco_thread();
        #[cfg(windows)]
        imp::run(ui_tx);
        #[cfg(not(windows))]
        {
            let _ = ui_tx;
        }
    });
}

/// Fire-and-forget transport command (runs off the UI thread).
pub fn control(cmd: Cmd) {
    #[cfg(windows)]
    std::thread::spawn(move || imp::control(cmd));
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Resize + premultiply decoded cover art for Direct2D (BGRA).
pub fn art_from_bytes(bytes: &[u8]) -> Option<crate::ui_state::ArtBitmap> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img
        .resize_to_fill(64, 64, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let mut bgra = Vec::with_capacity(64 * 64 * 4);
    for p in img.pixels() {
        let a = p[3] as u32;
        let m = |c: u8| ((c as u32 * a + 127) / 255) as u8;
        bgra.extend_from_slice(&[m(p[2]), m(p[1]), m(p[0]), p[3]]);
    }
    Some(crate::ui_state::ArtBitmap { w: 64, h: 64, bgra })
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::ui_state::MediaInfo;
    use crate::winrt::block_on;
    use crossbeam_channel::bounded;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use windows::Foundation::TypedEventHandler;
    use windows::Media::Control::{
        CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        MediaPropertiesChangedEventArgs, PlaybackInfoChangedEventArgs, SessionsChangedEventArgs,
        TimelinePropertiesChangedEventArgs,
    };
    use windows::Storage::Streams::{DataReader, IInputStream};
    use windows_core::Interface;

    const T: Duration = Duration::from_secs(3);

    fn spotify_state(title: &str) -> Option<bool> {
        match title.trim() {
            "Spotify" | "Spotify Premium" | "Spotify Free" => Some(false),
            t if t
                .split_once(" - ")
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty()) =>
            {
                Some(true)
            }
            _ => None,
        }
    }

    #[derive(Default)]
    struct Spotify {
        window: Option<(windows::Win32::Foundation::HWND, u32)>,
        retry: Option<Instant>,
        previous: Option<bool>,
        until: Option<Instant>,
    }

    impl Spotify {
        fn sample(&mut self, now: Instant) -> Option<bool> {
            use windows::Win32::UI::WindowsAndMessaging::{
                GetWindowTextW, GetWindowThreadProcessId,
            };
            let mut pid = 0;
            // Keep the handle across polls, including when minimized to the tray.
            if self.window.is_none_or(|(h, owner)| {
                unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
                pid != owner
            }) {
                self.window = None;
                if self.retry.is_some_and(|t| now < t) {
                    return None;
                }
                self.retry = Some(now + Duration::from_secs(2));
                let h = crate::proc::app_window("spotify".into())?;
                unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
                self.window = Some((h, pid));
            }
            let mut buf = [0u16; 512];
            let len = unsafe { GetWindowTextW(self.window?.0, &mut buf) };
            spotify_state(&String::from_utf16_lossy(&buf[..len as usize]))
        }

        // Spotify can publish GSMTC changes ten seconds after its caption changes.
        // Only trust observed edges, and yield to GSMTC if the caption freezes.
        fn resolve(&mut self, now: Instant, hint: Option<bool>, reported: bool) -> bool {
            if let Some(value) = hint {
                if self.previous.replace(value).is_some_and(|old| old != value) {
                    self.until = Some(now + Duration::from_secs(16));
                }
                if self.until.is_some_and(|end| now < end) {
                    return value;
                }
            }
            reported
        }
    }

    #[test]
    fn spotify_edges_bridge_delayed_status() {
        let mut s = Spotify::default();
        let t = Instant::now();
        let idle = spotify_state("Spotify Premium");
        let active = spotify_state("Artist - Title");
        assert!(!s.resolve(t, idle, false));
        assert!(s.resolve(t, active, false));
        assert!(!s.resolve(t, idle, true));
        assert!(s.resolve(t, spotify_state("Unknown"), true));
        assert!(s.resolve(t + Duration::from_secs(17), idle, true));
    }

    fn manager() -> Option<Manager> {
        block_on(Manager::RequestAsync().ok()?, T)?.ok()
    }

    struct Sub {
        session: Session,
        tokens: [i64; 3],
    }

    impl Sub {
        fn new(session: Session, poke: &Sender<()>) -> Option<Self> {
            let p1 = poke.clone();
            let p2 = poke.clone();
            let p3 = poke.clone();
            let a = session
                .MediaPropertiesChanged(&TypedEventHandler::<
                    Session,
                    MediaPropertiesChangedEventArgs,
                >::new(move |_, _| {
                    let _ = p1.try_send(());
                    Ok(())
                }))
                .ok()?;
            let b = session
                .PlaybackInfoChanged(
                    &TypedEventHandler::<Session, PlaybackInfoChangedEventArgs>::new(
                        move |_, _| {
                            let _ = p2.try_send(());
                            Ok(())
                        },
                    ),
                )
                .ok()?;
            let c = session
                .TimelinePropertiesChanged(&TypedEventHandler::<
                    Session,
                    TimelinePropertiesChangedEventArgs,
                >::new(move |_, _| {
                    let _ = p3.try_send(());
                    Ok(())
                }))
                .ok()?;
            Some(Self {
                session,
                tokens: [a, b, c],
            })
        }
    }

    impl Drop for Sub {
        fn drop(&mut self) {
            let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
            let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
            let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
        }
    }

    pub fn run(ui_tx: Sender<UiEvent>) {
        let (poke, wake) = bounded::<()>(1);
        let mgr = loop {
            if let Some(m) = manager() {
                break m;
            }
            std::thread::sleep(Duration::from_secs(5));
        };
        let p = poke.clone();
        let _ = mgr.CurrentSessionChanged(&TypedEventHandler::<
            Manager,
            CurrentSessionChangedEventArgs,
        >::new(move |_, _| {
            let _ = p.try_send(());
            Ok(())
        }));
        let p = poke.clone();
        let _ = mgr.SessionsChanged(
            &TypedEventHandler::<Manager, SessionsChangedEventArgs>::new(move |_, _| {
                let _ = p.try_send(());
                Ok(())
            }),
        );
        // Keep cover I/O and decoding off the playback watcher. Replace queued
        // work on rapid skips, and validate the result again at the UI boundary.
        let (covers, jobs) = bounded::<(MediaInfo, Props)>(1);
        let pending = jobs.clone();
        let output = ui_tx.clone();
        std::thread::spawn(move || {
            crate::proc::eco_thread();
            while let Ok((track, props)) = jobs.recv() {
                if let Some(art) = thumbnail(&props).and_then(|b| art_from_bytes(&b)) {
                    let _ = output.send(UiEvent::MediaArt(track, Arc::new(art)));
                }
            }
        });
        let mut trigger = "startup";
        let mut refresh = Instant::now();
        let mut sub: Option<Sub> = None;
        let mut sub_id = String::new();
        let mut spotify = Spotify::default();
        let mut cover: Option<MediaInfo> = None;
        let mut last: Option<MediaInfo> = None;
        let mut perf = crate::perf::WorkerPerf::new("media");
        loop {
            let started = Instant::now();
            let mut interval = Duration::from_millis(350);
            match mgr.GetCurrentSession() {
                Ok(s) => {
                    interval = Duration::from_millis(250);
                    let changed = sub.as_ref().is_none_or(|old| old.session != s);
                    if changed {
                        sub = Sub::new(s.clone(), &poke);
                        sub_id = s
                            .SourceAppUserModelId()
                            .map(|h| h.to_string())
                            .unwrap_or_default();
                    }
                    let status = s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).ok();
                    let cached = last.as_ref().filter(|m| m.app == sub_id);
                    let reported = status.map_or_else(
                        || cached.is_some_and(|m| m.playing),
                        |v| v == Status::Playing,
                    );
                    let playing = if crate::proc::app_stem(&sub_id) == "spotify" {
                        interval = Duration::from_millis(150);
                        let hint = spotify.sample(started);
                        spotify.resolve(started, hint, reported)
                    } else {
                        spotify = Spotify::default();
                        reported
                    };
                    let trigger = if playing != reported {
                        "spotify"
                    } else {
                        trigger
                    };
                    let transition = cached.is_some_and(|m| m.playing != playing);
                    // Publish play/pause before any metadata I/O on a known session.
                    if let Some(track) = last.as_mut().filter(|_| transition && !changed) {
                        track.playing = playing;
                        let _ = ui_tx.send(UiEvent::Media(Some(track.clone()), started, trigger));
                    }
                    if changed || transition || trigger != "poll" || started >= refresh {
                        let cached = last.as_ref().filter(|m| m.app == sub_id);
                        let details = read(&s, playing, Duration::from_millis(90));
                        let incomplete = details
                            .as_ref()
                            .is_none_or(|(m, _)| m.title.is_empty() && m.artist.is_empty());
                        refresh = started
                            + if incomplete {
                                Duration::from_millis(500)
                            } else {
                                Duration::from_secs(30)
                            };
                        let (track, props) = match details {
                            Some((track, props)) => (Some(track), Some(props)),
                            None => {
                                let mut track = cached.cloned().or_else(|| {
                                    playing.then(|| MediaInfo {
                                        app: sub_id.clone(),
                                        playing,
                                        ..Default::default()
                                    })
                                });
                                if let Some(m) = &mut track {
                                    m.playing = playing;
                                }
                                (track, None)
                            }
                        };
                        if track.is_none() && last.take().is_some() {
                            cover = None;
                            let _ = ui_tx.send(UiEvent::Media(None, started, trigger));
                        }
                        if let Some(track) = track {
                            if cover.as_ref().is_some_and(|old| !old.same_track(&track)) {
                                cover = None;
                            }
                            if last.as_ref() != Some(&track) {
                                let _ = ui_tx.send(UiEvent::Media(
                                    Some(track.clone()),
                                    started,
                                    trigger,
                                ));
                                last = Some(track.clone());
                            }
                            if let Some(props) = props {
                                if cover.is_none() {
                                    let _ = pending.try_recv();
                                    cover = Some(track.clone());
                                    let _ = covers.try_send((track, props));
                                }
                            }
                        }
                    }
                }
                Err(_) => {
                    sub = None;
                    spotify = Spotify::default();
                    cover = None;
                    if last.take().is_some() {
                        let _ = ui_tx.send(UiEvent::Media(None, started, trigger));
                    }
                }
            }
            perf.wake();
            // Account for time spent reading the session. Notifications wake us immediately.
            let wait = interval
                .saturating_sub(started.elapsed())
                .max(Duration::from_millis(10));
            trigger = if wake.recv_timeout(wait).is_ok() {
                "event"
            } else {
                "poll"
            };
        }
    }

    type Props = windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties;

    fn read(s: &Session, playing: bool, timeout: Duration) -> Option<(MediaInfo, Props)> {
        let props = block_on(s.TryGetMediaPropertiesAsync().ok()?, timeout)?.ok()?;
        let title = props
            .Title()
            .ok()
            .map(|h| h.to_string())
            .unwrap_or_default();
        let artist = props
            .Artist()
            .ok()
            .map(|h| h.to_string())
            .unwrap_or_default();
        let album = props
            .AlbumTitle()
            .ok()
            .map(|h| h.to_string())
            .unwrap_or_default();
        let (mut pos_ms, mut dur_ms) = (0u64, 0u64);
        if let Ok(tl) = s.GetTimelineProperties() {
            let ms = |t: windows::Foundation::TimeSpan| (t.Duration.max(0) / 10_000) as u64;
            let start = tl.StartTime().map(ms).unwrap_or(0);
            dur_ms = tl.EndTime().map(ms).unwrap_or(0).saturating_sub(start);
            pos_ms = tl.Position().map(ms).unwrap_or(0).saturating_sub(start);
        }
        let app = s
            .SourceAppUserModelId()
            .map(|h| h.to_string())
            .unwrap_or_default();
        Some((
            MediaInfo {
                title,
                artist,
                album,
                playing,
                app,
                pos_ms,
                dur_ms,
            },
            props,
        ))
    }

    fn thumbnail(props: &Props) -> Option<Vec<u8>> {
        let r = props.Thumbnail().ok()?;
        let stream = block_on(r.OpenReadAsync().ok()?, T)?.ok()?;
        let size = stream.Size().ok()?;
        if size == 0 || size > 8 * 1024 * 1024 {
            return None;
        }
        let input: IInputStream = stream.cast().ok()?;
        let reader = DataReader::CreateDataReader(&input).ok()?;
        block_on(reader.LoadAsync(size as u32).ok()?, T)?.ok()?;
        let mut buf = vec![0u8; size as usize];
        reader.ReadBytes(&mut buf).ok()?;
        Some(buf)
    }

    pub fn control(cmd: Cmd) {
        let Some(mgr) = manager() else { return };
        let Ok(s) = mgr.GetCurrentSession() else {
            return;
        };
        match cmd {
            Cmd::Prev => {
                if let Ok(op) = s.TrySkipPreviousAsync() {
                    let _ = block_on(op, T);
                }
            }
            Cmd::Toggle => {
                if let Ok(op) = s.TryTogglePlayPauseAsync() {
                    let _ = block_on(op, T);
                }
            }
            Cmd::Pause => {
                if let Ok(op) = s.TryPauseAsync() {
                    let _ = block_on(op, T);
                }
            }
            Cmd::Next => {
                if let Ok(op) = s.TrySkipNextAsync() {
                    let _ = block_on(op, T);
                }
            }
            // The position is in 100 ns ticks.
            Cmd::Seek(ms) => {
                if let Ok(op) = s.TryChangePlaybackPositionAsync(ms as i64 * 10_000) {
                    let _ = block_on(op, T);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn art_decodes_and_premultiplies() {
        let mut png = vec![];
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            10,
            20,
            image::Rgba([200, 100, 50, 128]),
        ))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
        let a = super::art_from_bytes(&png).unwrap();
        assert_eq!((a.w, a.h, a.bgra.len()), (64, 64, 64 * 64 * 4));
        assert_eq!(a.bgra[3], 128);
        assert_eq!(a.bgra[0], 25); // 50 * 128/255
    }
}
