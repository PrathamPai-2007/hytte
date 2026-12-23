//! Port watcher worker: polls the listening-socket table and emits a
//! `UiEvent::Ports` only when the watched set changes.
//!
//! Active port and resource watches share one timed wait. When both are off,
//! or while game mode is active, the worker waits for an explicit wake.

use crate::config::{Hog, Ports};
use crate::ui_state::UiEvent;
use crossbeam_channel::Sender;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

static WAKE: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();

fn wake() -> &'static (Mutex<bool>, Condvar) {
    WAKE.get_or_init(|| (Mutex::new(false), Condvar::new()))
}

static NEXT: Mutex<Option<Ports>> = Mutex::new(None);
static NEXT_HOG: Mutex<Option<Hog>> = Mutex::new(None);

/// New `[hog]` settings from a config reload.
pub fn reconfigure_hog(cfg: Hog) {
    *NEXT_HOG.lock().unwrap() = Some(cfg);
    request_refresh();
}

/// New `[ports]` settings from a config reload: used from the next scan, which starts now.
pub fn reconfigure(cfg: Ports) {
    *NEXT.lock().unwrap() = Some(cfg);
    request_refresh();
}

/// Re-scan immediately (panel opened, a process was killed).
pub fn request_refresh() {
    let (m, c) = wake();
    *m.lock().unwrap() = true;
    c.notify_one();
}

pub fn spawn_watcher(mut cfg: Ports, mut hog_cfg: Hog, ui_tx: Sender<UiEvent>) {
    std::thread::spawn(move || {
        #[cfg(windows)]
        crate::proc::eco_thread();
        let mut last: Option<Vec<hytte_proto::ports::PortInfo>> = None;
        // The resource-hog check shares this tick instead of waking the process on its own.
        #[cfg(windows)]
        let mut sampler = crate::hog::Sampler::new();
        let mut tracker = crate::hog::Tracker::default();
        let mut perf = crate::perf::WorkerPerf::new("ports-resources");
        loop {
            if let Some(next) = NEXT.lock().unwrap().take() {
                cfg = next;
            }
            if let Some(next) = NEXT_HOG.lock().unwrap().take() {
                hog_cfg = next;
            }
            // A game is in front: no snapshots or scans (and the game is no "hog").
            let gaming = crate::fullscreen::GAMING.load(std::sync::atomic::Ordering::Relaxed);
            let watching_ports = cfg.show_all || !cfg.watch.is_empty();
            #[cfg(windows)]
            if hog_cfg.enabled && !gaming {
                let now = std::time::Instant::now();
                let samples = sampler.sample(now);
                for a in tracker.update(now, &samples, &hog_cfg) {
                    let _ = ui_tx.send(UiEvent::Hog(a));
                }
            }
            if !gaming {
                let now = if watching_ports {
                    hytte_proto::ports::current(&cfg.watch, cfg.show_all)
                } else {
                    Vec::new()
                };
                if last.as_ref() != Some(&now) {
                    last = Some(now.clone());
                    // Who started each server: lets the pane tie it to its terminal task.
                    let pids: Vec<u32> = now.iter().map(|p| p.pid).collect();
                    let chains = if pids.is_empty() {
                        Default::default()
                    } else {
                        hytte_proto::sys::ancestors(&pids, 8)
                    };
                    let _ = ui_tx.send(UiEvent::Ports(now, chains));
                }
            }
            perf.wake();
            let (m, c) = wake();
            let flag = m.lock().unwrap();
            let mut flag = if !gaming && (watching_ports || hog_cfg.enabled) {
                let poll = Duration::from_secs(cfg.poll_secs.max(1));
                c.wait_timeout_while(flag, poll, |pending| !*pending)
                    .unwrap()
                    .0
            } else {
                c.wait_while(flag, |pending| !*pending).unwrap()
            };
            *flag = false;
        }
    });
}
