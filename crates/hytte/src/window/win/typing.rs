//! Typing in the pill's text fields (notes, to-dos, the weather place).
//!
//! The pill never takes focus by itself. Clicking a field (or the note hotkey) takes it, the
//! same way keyboard mode does: the window that had focus is remembered, and Esc or clicking
//! elsewhere gives it back. Characters arrive as `WM_CHAR`, editing keys as `WM_KEYDOWN`; the
//! text itself lives in `textedit::TextEdit`.

use super::*;
use crate::ui_state::Field;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME,
    VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
};

/// Half a caret blink.
const CARET_MS: u32 = 530;

/// The pane a field lives in.
pub(super) fn field_panel(f: Field) -> Panel {
    match f {
        Field::Note => Panel::Notes,
        Field::Todo => Panel::Todo,
        Field::Place => Panel::Weather,
        Field::Ask => Panel::Ask,
        Field::Search => Panel::Search,
        Field::Preset => Panel::Timer,
        Field::ShelfCollection => Panel::Shelf,
    }
}

impl Ui {
    /// Give `f` keyboard focus: take it from the foreground window (remembered, to give back).
    pub(super) fn begin_typing(&mut self, hwnd: HWND, f: Field) {
        self.model.typing = Some(f);
        if self.kb.is_none() {
            unsafe {
                self.kb = Some(GetForegroundWindow());
                self.kb_focus = None;
                self.hover = true;
                // Allowed: the user just clicked the pill or pressed its hotkey.
                let _ = SetForegroundWindow(hwnd);
            }
        }
        self.reset_caret(hwnd);
    }

    /// Show the caret now and restart its blink.
    pub(super) fn reset_caret(&mut self, hwnd: HWND) {
        self.caret_on = true;
        unsafe {
            SetTimer(Some(hwnd), T_CARET, CARET_MS, None);
        }
        self.kick();
    }

    /// `T_CARET` fired: blink, or settle when nothing is being typed (so frames stop).
    pub(super) fn caret_tick(&mut self, hwnd: HWND) {
        if self.model.typing.is_some() {
            self.caret_on = !self.caret_on;
            unsafe {
                SetTimer(Some(hwnd), T_CARET, CARET_MS, None);
            }
            self.kick();
        } else if !self.caret_on {
            self.caret_on = true;
        }
    }

    /// A click on a field: focus it and put the caret where the pointer is.
    pub(super) fn click_field(&mut self, hwnd: HWND, f: Field) {
        self.begin_typing(hwnd, f);
        let Some(rect) = self
            .hits
            .iter()
            .find(|h| h.action == Action::Field(f))
            .map(|h| h.rect)
        else {
            return;
        };
        let Some((mx, _)) = self.mouse_logical() else {
            return;
        };
        let ed = self.model.edit_ref(f);
        let byte = self
            .rend
            .field_byte_at(ed.text(), ed.caret(), rect.2 - rect.0, mx - rect.0);
        self.model.edit_mut(f).set_caret(byte, false);
    }

    /// The hotkey: open Notes with the cursor ready (or close it again).
    pub(super) fn toggle_note(&mut self, hwnd: HWND) {
        if self.model.typing == Some(Field::Note) {
            self.end_keyboard(true);
            return;
        }
        if !self.model.panels().contains(&Panel::Notes) {
            return;
        }
        self.select_panel(Panel::Notes);
        self.hover = true;
        self.begin_typing(hwnd, Field::Note);
        self.after_model_change(hwnd);
    }

    pub(super) fn toggle_search(&mut self, hwnd: HWND) {
        if self.model.typing == Some(Field::Search) {
            self.end_keyboard(true);
            self.after_model_change(hwnd);
        } else {
            self.open_search(hwnd);
        }
    }

    pub(super) fn open_search(&mut self, hwnd: HWND) {
        self.open_search_with(hwnd, "", None);
    }

    pub(super) fn open_capture(&mut self, hwnd: HWND) {
        self.open_search_with(hwnd, "note: ", None);
    }

    pub(super) fn open_search_with(&mut self, hwnd: HWND, text: &str, target: Option<u64>) {
        if self.model.panel() != Panel::Search {
            self.search_return = self.model.selected.filter(|&p| p != Panel::Search);
        }
        self.select_panel(Panel::Search);
        self.model.search_reminder_target = target;
        self.model.search_edit = crate::textedit::TextEdit::new(96);
        self.model.search_edit.insert(text);
        self.model.search_selected = 0;
        self.hover = true;
        self.begin_typing(hwnd, Field::Search);
        self.after_model_change(hwnd);
    }

    pub(super) fn activate_search(&mut self, hwnd: HWND, action: Action) {
        if matches!(
            action,
            Action::SearchCalculation(None) | Action::SearchStatus(_)
        ) {
            return;
        }
        if !crate::render::search::results(&self.model)
            .iter()
            .any(|result| result.action == action)
        {
            return;
        }
        if let Action::SearchExample(input) = action {
            self.open_search_with(hwnd, input, None);
            return;
        }
        if matches!(
            action,
            Action::BrowsePane(_)
                | Action::SearchScript(..)
                | Action::SearchShelf(_)
                | Action::SearchTodo(_)
                | Action::SearchInbox(_)
                | Action::OpenInbox(_)
                | Action::OpenTimer
                | Action::Projects(_)
                | Action::ProjectCreate
        ) {
            self.model.end_typing();
            self.kb_focus = None;
            if matches!(action, Action::OpenTimer) {
                self.select_panel(Panel::Home);
            }
        } else {
            self.end_keyboard(true);
        }
        self.run_action(hwnd, action);
    }

    pub(super) fn activate_search_secondary(&mut self, hwnd: HWND, action: Action) {
        let valid = crate::render::search::results(&self.model)
            .iter()
            .any(|row| {
                crate::render::search::secondary(&self.model, &row.action)
                    .is_some_and(|(_, candidate)| candidate == action)
            });
        if valid {
            self.end_keyboard(true);
            self.run_action(hwnd, action);
        }
    }

    /// A character typed (UTF-16 unit: an emoji arrives as two).
    pub(super) fn type_char(&mut self, hwnd: HWND, unit: u16) {
        let c = match unit {
            0xD800..=0xDBFF => {
                self.high = Some(unit);
                return;
            }
            0xDC00..=0xDFFF => self
                .high
                .take()
                .and_then(|h| char::decode_utf16([h, unit]).next()?.ok()),
            u => {
                self.high = None;
                char::from_u32(u as u32)
            }
        };
        let Some(c) = c.filter(|c| !c.is_control()) else {
            return;
        };
        let Some(f) = self.model.typing else { return };
        self.model.edit_mut(f).insert(c.encode_utf8(&mut [0; 4]));
        self.edited(hwnd, f);
    }

    /// After the text changed: caret on, redraw, and let the field's owner react.
    fn edited(&mut self, hwnd: HWND, f: Field) {
        self.reset_caret(hwnd);
        if f == Field::Place {
            self.place_typed(hwnd);
        }
        if f == Field::Preset {
            self.model.preset_problem = None;
            self.model.preset_replace = None;
        }
        if f == Field::Search {
            self.model.search_selected = 0;
        }
        self.after_model_change(hwnd);
    }

    /// An editing key while a field has focus.
    pub(super) fn typing_key(&mut self, hwnd: HWND, vk: u16) {
        let Some(f) = self.model.typing else { return };
        let (ctrl, shift) = unsafe {
            (
                GetKeyState(VK_CONTROL.0 as i32) < 0,
                GetKeyState(VK_SHIFT.0 as i32) < 0,
            )
        };
        let before = self.model.edit_ref(f).text().to_string();
        let mut changed = true;
        match VIRTUAL_KEY(vk) {
            VK_ESCAPE if f == Field::Preset => {
                self.run_action(hwnd, Action::CancelPreset);
                return;
            }
            VK_ESCAPE if f == Field::ShelfCollection => {
                self.run_action(hwnd, Action::CancelShelfCollection);
                return;
            }
            VK_ESCAPE => {
                self.end_keyboard(true);
                self.after_model_change(hwnd);
                return;
            }
            VK_RETURN if ctrl && f == Field::Search => {
                if let Some(action) = self.selected_search_result() {
                    if let Some((_, extra)) = crate::render::search::secondary(&self.model, &action)
                    {
                        self.activate_search_secondary(hwnd, extra);
                    }
                }
                return;
            }
            VK_RETURN => {
                self.enter_field(hwnd, f);
                return;
            }
            VK_UP | VK_DOWN if f == Field::Place => {
                self.model
                    .place_move(if VIRTUAL_KEY(vk) == VK_DOWN { 1 } else { -1 });
            }
            VK_TAB if matches!(f, Field::Search | Field::Preset) => {
                if f == Field::Search {
                    self.model.typing = None;
                } else {
                    self.model.end_typing();
                }
                self.kb_focus = None;
                self.after_model_change(hwnd);
                return;
            }
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT if f == Field::Search => {
                let len = crate::render::search::results(&self.model).len();
                let step = match VIRTUAL_KEY(vk) {
                    VK_NEXT => crate::render::search::PAGE as isize,
                    VK_PRIOR => -(crate::render::search::PAGE as isize),
                    VK_DOWN => 1,
                    _ => -1,
                };
                let last = len.saturating_sub(1);
                self.model.search_selected = self
                    .model
                    .search_selected
                    .min(last)
                    .saturating_add_signed(step)
                    .min(last);
            }
            VIRTUAL_KEY(0x50) if ctrl && f == Field::Search => {
                if self.model.search_edit.text().trim().is_empty() {
                    return;
                }
                if let Some(action) = self.selected_search_result() {
                    if let Some(key) = crate::render::search::shortcut(&action) {
                        self.run_action(hwnd, Action::SearchPin(key));
                    }
                }
                return;
            }
            VK_LEFT => self.model.edit_mut(f).left(shift, ctrl),
            VK_RIGHT => self.model.edit_mut(f).right(shift, ctrl),
            VK_HOME => self.model.edit_mut(f).home(shift),
            VK_END => self.model.edit_mut(f).end(shift),
            VK_BACK => self.model.edit_mut(f).backspace(ctrl),
            VK_DELETE => self.model.edit_mut(f).delete(ctrl),
            VIRTUAL_KEY(0x41) if ctrl => self.model.edit_mut(f).select_all(),
            VIRTUAL_KEY(0x43) if ctrl => {
                let s = self.model.edit_ref(f).selected().to_string();
                if !s.is_empty() {
                    set_clipboard(hwnd, &s);
                }
            }
            VIRTUAL_KEY(0x58) if ctrl => {
                let s = self.model.edit_mut(f).cut();
                if !s.is_empty() {
                    set_clipboard(hwnd, &s);
                }
            }
            VIRTUAL_KEY(0x56) if ctrl => {
                if let Some(text) = clipboard_text(hwnd) {
                    self.model.edit_mut(f).insert(&text);
                }
            }
            _ => changed = false,
        }
        if !changed {
            return;
        }
        if self.model.edit_ref(f).text() == before {
            // Caret or highlight moved, text didn't: don't restart the place search.
            self.reset_caret(hwnd);
            self.after_model_change(hwnd);
        } else {
            self.edited(hwnd, f);
        }
    }

    /// Enter in a field.
    fn enter_field(&mut self, hwnd: HWND, f: Field) {
        match f {
            Field::Note | Field::Todo => {
                self.model.submit_jot(f);
            }
            Field::Place => self.place_enter(hwnd),
            Field::Ask => self.ask_send(),
            Field::Preset => {
                self.run_action(hwnd, Action::SavePreset);
                return;
            }
            Field::ShelfCollection => {
                self.run_action(hwnd, Action::SaveShelfCollection);
                return;
            }
            Field::Search => {
                if let Some(action) = self.selected_search_result() {
                    self.activate_search(hwnd, action);
                }
                return;
            }
        }
        self.reset_caret(hwnd);
        self.after_model_change(hwnd);
    }

    fn selected_search_result(&mut self) -> Option<Action> {
        let rows = crate::render::search::results(&self.model);
        let index = self.model.search_selected.min(rows.len().saturating_sub(1));
        let action = rows.into_iter().nth(index)?.action;
        let rendered = self
            .hits
            .iter()
            .filter_map(|hit| match &hit.action {
                Action::SearchResult(action) => Some(action.as_ref()),
                _ => None,
            })
            .nth(index % crate::render::search::PAGE);
        if rendered == Some(&action) {
            Some(action)
        } else {
            self.kick();
            None
        }
    }
}

/// Text on the clipboard, if any.
pub(super) fn clipboard_text(hwnd: HWND) -> Option<String> {
    let bytes = unsafe { clipboard_bytes(hwnd, 13) }?;
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .take_while(|&u| u != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}
