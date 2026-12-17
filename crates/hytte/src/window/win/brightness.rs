use super::*;
use crate::brightness::{Reading, Request, Worker};

#[derive(Default)]
pub(super) struct Control {
    worker: Option<Worker>,
    reading: Option<Reading>,
    seq: u64,
    pending: bool,
    refresh: bool,
}

impl Ui {
    pub(super) fn invalidate_brightness(&mut self) {
        let state = &mut self.brightness;
        state.seq = state.seq.wrapping_add(1);
        state.pending = false;
        state.refresh = true;
        state.reading = None;
        if let Some(worker) = &state.worker {
            worker.cancel_pending();
        }
        self.model.brightness = None;
        self.model.brightness_loading = false;
        if self.scrubbing(&Action::Brightness) {
            self.scrub = None;
        }
    }

    pub(super) fn refresh_brightness(&mut self, scene: Scene) {
        if scene == Scene::ExpHome
            && (self.anim.scene != scene || self.brightness.refresh)
            && !self.brightness.pending
            && !self.hidden()
        {
            self.request_brightness(None);
        }
    }

    fn request_brightness(&mut self, level: Option<u8>) {
        let state = &mut self.brightness;
        let set = match level {
            Some(level) => {
                let Some(reading) = &state.reading else {
                    return;
                };
                Some((reading.device.clone(), level))
            }
            None => None,
        };
        let worker = state.worker.get_or_insert_with(|| {
            let shared = self.shared.clone();
            Worker::start(move |seq, reading| {
                push_event(&shared, UiEvent::Brightness(seq, reading))
            })
        });
        state.seq = state.seq.wrapping_add(1);
        state.pending = true;
        state.refresh = false;
        self.model.brightness_loading = self.model.brightness.is_none();
        worker.request(Request {
            seq: state.seq,
            monitor: self.hmon,
            name: self.mon_name.clone(),
            set,
        });
    }

    pub(super) fn receive_brightness(&mut self, seq: u64, reading: Option<Reading>) {
        if seq != self.brightness.seq {
            return;
        }
        self.brightness.pending = false;
        self.brightness.reading = reading;
        self.model.brightness_loading = false;
        if !self.scrubbing(&Action::Brightness) {
            self.cancel_brightness_preview();
        }
    }

    pub(super) fn cancel_brightness_preview(&mut self) {
        self.model.brightness = self
            .brightness
            .reading
            .as_ref()
            .map(|reading| reading.level);
    }

    pub(super) fn commit_brightness(&mut self) {
        if let Some(level) = self.model.brightness {
            if self.brightness.pending
                || self
                    .brightness
                    .reading
                    .as_ref()
                    .is_some_and(|r| r.level != level)
            {
                self.request_brightness(Some(level));
            }
        }
    }

    pub(super) fn nudge_brightness(&mut self, steps: i32) {
        if let Some(level) = self.model.brightness {
            self.model.brightness = Some((i32::from(level) + 5 * steps).clamp(0, 100) as u8);
            self.commit_brightness();
        }
    }
}
