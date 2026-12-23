//! The shelf side of the window: staged items, screenshots, thumbnails.

use super::*;

impl Ui {
    pub(super) fn stage_shelf(&self, job: crate::drop::DropJob, reply: Option<Sender<String>>) {
        let cfg = self.cfg.shelf.clone();
        let existing = crate::shelf::paths(&self.model.shelf);
        let room = crate::shelf::room(&cfg, &self.model.shelf);
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let staged =
                crate::shelf::stage(&cfg, &job.paths, job.text.as_deref(), &existing, room);
            let event = match reply {
                Some(reply) => UiEvent::ShelfWriteStaged(staged, reply),
                None => UiEvent::ShelfStaged(staged),
            };
            push_event(&shared, event);
        });
    }

    pub(super) fn save_notes(&mut self) -> bool {
        self.model.jot_dirty = false;
        self.notes_save_failed = self
            .model
            .jot
            .save(&crate::jot::path())
            .map_err(|err| {
                crate::logging::line(&format!("could not save notes: {err}"));
            })
            .is_err();
        if self.notes_save_failed {
            self.save_warning(
                "Notes and to-dos could not be saved",
                ChipAction::RetryNotes,
            );
        }
        !self.notes_save_failed
    }

    pub(super) fn save_warning(&mut self, text: &str, retry: ChipAction) {
        let now = Instant::now();
        let mut chip = Chip::new(text, now);
        chip.tone = crate::ui_state::Tone::Warn;
        chip.extra = vec![("Retry".into(), retry)];
        self.model.interrupt(chip, now);
    }

    /// Put staged items on the shelf and open it to show them.
    pub(super) fn add_staged(
        &mut self,
        staged: Vec<crate::shelf::ShelfItem>,
        now: Instant,
    ) -> usize {
        let n = crate::shelf::insert(&self.cfg.shelf, &mut self.model.shelf, staged);
        if n > 0 {
            if self.model.shelf_preview.is_none()
                && self.model.shelf_batch.is_none()
                && self.model.shelf_collection_id.is_none()
                && self.model.shelf_filter != crate::ui_state::ShelfFilter::All
            {
                self.model
                    .choose_shelf_filter(crate::ui_state::ShelfFilter::All);
            }
            self.save_shelf();
            self.model.peek(Panel::Shelf, now + Duration::from_secs(5));
            self.model.force_until = Some(now + Duration::from_secs(5));
            self.anim.squash();
            if let Some((_, step)) = self.welcome.as_mut() {
                if *step == crate::welcome::SHELF {
                    *step = crate::welcome::SHORTCUT;
                    if self.model.chip.as_ref().is_some_and(|chip| {
                        chip.extra.iter().any(|(_, action)| {
                            *action == ChipAction::Welcome(crate::welcome::SHORTCUT)
                        })
                    }) {
                        self.model.dismiss_chip();
                    }
                }
            }
        }
        n
    }

    /// Screenshots expire on a timer that starts when they arrive.
    pub(super) fn track_shot(&mut self, hwnd: HWND, path: std::path::PathBuf, now: Instant) {
        self.shots.push((path.clone(), now));
        self.arm_shots(hwnd);
        let secs = self.cfg.shelf.screenshot_secs;
        if let Some(item) = self.model.shelf.iter().find(|item| item.path == path) {
            self.model.expiring_shots.insert(item.id, now);
        }
        if secs > 0 {
            let mut chip = Chip::new(format!("Screenshot kept for {secs}s"), now);
            chip.tone = crate::ui_state::Tone::Info;
            self.model.push_chip(chip, now);
        }
    }

    pub(super) fn keep_screenshot(&mut self, hwnd: HWND, id: u64) {
        if let Some(item) = self.model.shelf.iter().find(|item| item.id == id) {
            if self.model.expiring_shots.remove(&id).is_some() {
                self.shots.retain(|(path, _)| path != &item.path);
                self.arm_shots(hwnd);
                let now = Instant::now();
                self.model.interrupt(Chip::new("Screenshot kept", now), now);
            }
        } else if self.shelf_undo.iter().any(|(item, _)| item.id == id) {
            self.undo_shelf_remove(id);
        }
    }

    pub(super) fn arm_shots(&self, hwnd: HWND) {
        unsafe {
            if self.shots.is_empty() || self.cfg.shelf.screenshot_secs == 0 {
                let _ = KillTimer(Some(hwnd), T_SHOT);
            } else {
                SetTimer(Some(hwnd), T_SHOT, 1000, None);
            }
        }
    }

    pub(super) fn tick_shots(&mut self, hwnd: HWND) {
        let now = Instant::now();
        let life = Duration::from_secs(self.cfg.shelf.screenshot_secs);
        if !life.is_zero() {
            let expired: Vec<_> = self
                .shots
                .iter()
                .filter(|(path, at)| {
                    now.duration_since(*at) >= life
                        && !self
                            .model
                            .shelf_preview_item()
                            .is_some_and(|(preview, item)| preview.editing() && &item.path == path)
                })
                .map(|(path, _)| path.clone())
                .collect();
            for path in &expired {
                if let Some(id) = self
                    .model
                    .shelf
                    .iter()
                    .find(|item| item.owned && item.path == *path)
                    .map(|item| item.id)
                {
                    self.remove_shelf(id, true);
                }
                self.shots.retain(|(candidate, _)| candidate != path);
            }
            if !expired.is_empty() {
                self.after_model_change(hwnd);
            } else if self.anim.scene == Scene::ExpShelf
                && self.model.shelf_preview_item().map_or_else(
                    || self.model.selected_temporary_screenshot().is_some(),
                    |(preview, item)| {
                        !preview.editing() && self.model.temporary_screenshot(item.id).is_some()
                    },
                )
            {
                self.kick();
            }
        }
        self.arm_shots(hwnd);
    }

    /// Sounds are silent right now (`[general] quiet_hours`).
    pub(super) fn quiet(&self) -> bool {
        let spec = &self.cfg.general.quiet_hours;
        if spec.is_empty() {
            return false;
        }
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        crate::config::in_quiet_hours(spec, t.wHour as u32 * 60 + t.wMinute as u32)
    }

    pub(super) fn save_shelf(&mut self) {
        if self.shelf_load_failed && self.cfg.shelf.persist {
            match crate::shelf::load(false) {
                Ok(mut original) => {
                    original
                        .retain(|old| !self.model.shelf.iter().any(|item| item.path == old.path));
                    original.append(&mut self.model.shelf);
                    self.model.shelf = original;
                    self.shelf_load_failed = false;
                }
                Err(_) => {
                    self.shelf_save_failed = true;
                    self.save_warning(
                        "Shelf could not be opened. Check shelf.json",
                        ChipAction::RetryShelf,
                    );
                    return;
                }
            }
        }
        self.shelf_save_failed = self.cfg.shelf.persist
            && crate::shelf::save(&self.model.shelf)
                .map_err(|err| {
                    crate::logging::line(&format!("could not save Shelf: {err}"));
                })
                .is_err();
        if self.shelf_save_failed {
            self.save_warning("Shelf changes could not be saved", ChipAction::RetryShelf);
        }
    }

    pub(super) fn remove_shelf(&mut self, id: u64, expired: bool) {
        let Some(index) = self.model.shelf.iter().position(|item| item.id == id) else {
            return;
        };
        let item = self.model.shelf[index].clone();
        let recovered = match crate::shelf::recoverable_remove(&item) {
            Ok(path) => path,
            Err(err) => {
                crate::logging::line(&format!("could not remove Shelf item: {err}"));
                let mut chip = Chip::new("Could not move Shelf copy to recovery", Instant::now());
                chip.tone = crate::ui_state::Tone::Warn;
                self.model.interrupt(chip, Instant::now());
                return;
            }
        };
        let owned = item.owned;
        self.model.shelf.remove(index);
        if self
            .model
            .shelf_preview
            .as_ref()
            .is_some_and(|preview| preview.id == id)
        {
            self.model.shelf_preview = None;
            self.kb_focus = None;
        }
        if self.model.shelf_sel == Some(id) {
            self.model.shelf_sel = None;
        }
        if let Some(batch) = &mut self.model.shelf_batch {
            batch.retain(|selected| *selected != id);
        }
        self.shots.retain(|(path, _)| path != &item.path);
        self.model.expiring_shots.remove(&id);
        if self.shelf_undo.len() == 64 {
            self.shelf_undo.remove(0);
        }
        self.shelf_undo.push((item, recovered));
        self.save_shelf();
        let now = Instant::now();
        let mut chip = Chip::new(
            if expired {
                "Screenshot expired"
            } else {
                "Removed from Shelf"
            },
            now,
        );
        chip.extra = vec![("Undo".into(), ChipAction::UndoShelf(id))];
        if owned {
            chip.open = Some(crate::shelf::recovery_dir());
        }
        self.model.push_chip(chip, now);
    }

    pub(super) fn undo_shelf_remove(&mut self, id: u64) {
        let Some(index) = self.shelf_undo.iter().position(|(item, _)| item.id == id) else {
            return;
        };
        let (item, recovered) = &self.shelf_undo[index];
        if self
            .model
            .shelf
            .iter()
            .any(|current| current.path == item.path || current.id == item.id)
        {
            return;
        }
        let restore = item.owned.then(|| std::fs::rename(recovered, &item.path));
        if let Some(Err(err)) = restore {
            crate::logging::line(&format!("could not restore Shelf copy: {err}"));
            self.save_warning("Could not restore Shelf copy", ChipAction::UndoShelf(id));
            return;
        }
        self.model.shelf.push(item.clone());
        self.shelf_undo.remove(index);
        self.save_shelf();
    }

    pub(super) fn open_shelf_preview(&mut self, id: u64) {
        let Some(item) = self
            .model
            .shelf
            .iter()
            .find(|item| item.id == id && Model::can_preview_shelf(item))
        else {
            return;
        };
        let path = item.path.clone();
        let request = Instant::now();
        self.model.shelf_preview = Some(crate::ui_state::ShelfPreview {
            id,
            request,
            image: None,
            crop: None,
            turns: 0,
            exporting: false,
            view: Default::default(),
            redacting: false,
            redactions: Vec::new(),
        });
        self.kb_focus = None;
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let image = crate::convert::shelf_preview(&path).map(Arc::new);
            push_event(&shared, UiEvent::ShelfPreviewReady(request, image));
        });
    }

    pub(super) fn shelf_crop_mut(&mut self) -> Option<&mut crate::ui_state::ShelfCrop> {
        let preview = self.model.shelf_preview.as_mut().filter(|p| !p.exporting)?;
        preview.crop.as_mut()
    }

    pub(super) fn update_shelf_crop_drag(&mut self) -> bool {
        let mouse = self.mouse_logical();
        let Some(drag) = self.shelf_crop_mut().and_then(|crop| crop.drag.as_mut()) else {
            return false;
        };
        if let Some(mouse) = mouse {
            drag.update(mouse);
            self.kick();
        }
        true
    }

    pub(super) fn export_shelf_crop(&mut self, copy: bool) {
        let Some((preview, item)) = self.model.shelf_preview_item() else {
            return;
        };
        if preview.exporting || preview.redacting {
            return;
        }
        let Some(image) = preview
            .image
            .as_ref()
            .and_then(|result| result.as_ref().ok())
        else {
            return;
        };
        let region = match &preview.crop {
            Some(crop) if crop.drag.is_none() => crop.pixels(image.dimensions),
            None if preview.turns != 0 || !preview.redactions.is_empty() => {
                Some(crate::convert::CropPixels::full(image.dimensions))
            }
            _ => None,
        };
        let Some(region) = region else {
            return;
        };
        let (request, path) = (preview.request, item.path.clone());
        let (turns, redactions) = (preview.turns, preview.redactions.clone());
        let version = image.version;
        if let Some(preview) = &mut self.model.shelf_preview {
            preview.exporting = true;
        }
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let event = if copy {
                UiEvent::ShelfCropCopied(
                    request,
                    crate::convert::edited_clipboard_bitmap(
                        &path,
                        region,
                        turns,
                        &redactions,
                        version,
                    ),
                )
            } else {
                UiEvent::ShelfCropSaved(
                    request,
                    crate::convert::export_edited_image(&path, region, turns, &redactions, version),
                )
            };
            push_event(&shared, event);
        });
    }

    /// Ask a worker for thumbnails of visible shelf tiles we do not have yet.
    pub(super) fn request_thumbs(&mut self) {
        for id in self.rend.missing_thumbs(&self.model) {
            if !self.thumb_req.insert(id) {
                continue;
            }
            if let Some(it) = self.model.shelf.iter().find(|i| i.id == id) {
                let path = it.path.clone();
                let sh = self.shared.clone();
                std::thread::spawn(move || {
                    let b = crate::shelf::thumbnail(&path).map(Arc::new);
                    push_event(&sh, UiEvent::Thumb(id, b));
                });
            }
        }
    }

    /// Keep the pill on the virtual desktop the user is looking at.
    pub(super) fn follow_desktop(&self, hwnd: HWND) {
        let Some(vdm) = &self.vdm else { return };
        unsafe {
            if vdm
                .IsWindowOnCurrentVirtualDesktop(hwnd)
                .map(|b| b.as_bool())
                .unwrap_or(true)
            {
                return;
            }
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return;
            }
            if let Ok(id) = vdm.GetWindowDesktopId(fg) {
                let _ = vdm.MoveWindowToDesktop(hwnd, &id);
            }
        }
    }
}
