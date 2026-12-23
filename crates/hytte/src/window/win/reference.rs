//! An independent, always-on-top window for a Shelf image.

use super::*;
use crate::ui_state::{ShelfPreviewImage, ShelfPreviewView};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, ValidateRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_ADD, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_OEM_MINUS, VK_OEM_PLUS, VK_RIGHT,
    VK_SUBTRACT, VK_UP,
};

struct Reference {
    hwnd: HWND,
    image: Arc<ShelfPreviewImage>,
    redactions: Vec<crate::convert::CropPixels>,
    view: ShelfPreviewView,
    renderer: Renderer,
    size: (i32, i32, u32),
}

thread_local! {
    static REFERENCE: RefCell<Option<Reference>> = const { RefCell::new(None) };
}

fn window() -> Option<HWND> {
    REFERENCE.with(|slot| slot.borrow().as_ref().map(|state| state.hwnd))
}

pub(super) fn close() {
    if let Some(hwnd) = window() {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

pub(super) fn capture_hidden(hidden: bool) {
    if let Some(hwnd) = window() {
        set_capture_hidden(hwnd, hidden);
    }
}

pub(super) fn open(
    pill: HWND,
    name: &str,
    image: Arc<ShelfPreviewImage>,
    redactions: Vec<crate::convert::CropPixels>,
    hide_from_capture: bool,
) -> windows::core::Result<()> {
    let title: Vec<u16> = format!("{name} · Hytte reference")
        .encode_utf16()
        .chain([0])
        .collect();
    if let Some(hwnd) = window() {
        REFERENCE.with(|slot| {
            if let Some(state) = slot.borrow_mut().as_mut() {
                state.image = image;
                state.redactions = redactions;
                state.view = ShelfPreviewView::default();
            }
        });
        unsafe {
            SetWindowTextW(hwnd, windows::core::PCWSTR(title.as_ptr()))?;
        }
        redraw(hwnd);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(hwnd);
        }
        return Ok(());
    }
    unsafe {
        let module = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?;
        let class = windows::core::w!("HytteImageReference");
        let _ = RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: HINSTANCE(module.0),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        });
        let monitor = MonitorFromWindow(pill, MONITOR_DEFAULTTONEAREST);
        let mut work = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let dpi = GetDpiForWindow(pill).max(96);
        let (width, height) = (560 * dpi as i32 / 96, 380 * dpi as i32 / 96);
        let (x, y, width, height) = if GetMonitorInfoW(monitor, &mut work).as_bool() {
            let area = work.rcWork;
            let (ww, wh) = (area.right - area.left, area.bottom - area.top);
            let (width, height) = (width.min(ww), height.min(wh));
            (
                area.left + (ww - width) / 2,
                area.top + (wh - height) / 2,
                width,
                height,
            )
        } else {
            (CW_USEDEFAULT, CW_USEDEFAULT, width, height)
        };
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            class,
            windows::core::PCWSTR(title.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(HINSTANCE(module.0)),
            None,
        )?;
        set_capture_hidden(hwnd, hide_from_capture);
        let dark = 1i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const i32).cast(),
            4,
        );
        let (cw, ch, dpi) = client(hwnd);
        let mut renderer = match Renderer::new_for_window(hwnd, cw as u32, ch as u32) {
            Ok(renderer) => renderer,
            Err(err) => {
                let _ = DestroyWindow(hwnd);
                return Err(err);
            }
        };
        renderer.resize_window(cw, ch, dpi as f32 / 96.0);
        REFERENCE.with(|slot| {
            *slot.borrow_mut() = Some(Reference {
                hwnd,
                image,
                redactions,
                view: ShelfPreviewView::default(),
                renderer,
                size: (cw, ch, dpi),
            });
        });
        let _ = ShowWindow(hwnd, SW_SHOW);
        redraw(hwnd);
    }
    Ok(())
}

fn client(hwnd: HWND) -> (i32, i32, u32) {
    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
    }
    (
        rect.right.max(1),
        rect.bottom.max(1),
        unsafe { GetDpiForWindow(hwnd) }.max(96),
    )
}

fn redraw(hwnd: HWND) {
    REFERENCE.with(|slot| {
        let Ok(mut slot) = slot.try_borrow_mut() else {
            return;
        };
        let Some(state) = slot.as_mut().filter(|state| state.hwnd == hwnd) else {
            return;
        };
        let (w, h, dpi) = client(hwnd);
        if state.renderer.lost() {
            let Ok(renderer) = Renderer::new_for_window(hwnd, w as u32, h as u32) else {
                return;
            };
            state.renderer = renderer;
            state.size = (0, 0, 0);
        }
        if state.size != (w, h, dpi) {
            state.renderer.resize_window(w, h, dpi as f32 / 96.0);
            state.size = (w, h, dpi);
        }
        state
            .renderer
            .draw_reference(&state.image, &state.view, &state.redactions);
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT | WM_SIZE => {
            redraw(hwnd);
            if msg == WM_PAINT {
                unsafe {
                    let _ = ValidateRect(Some(hwnd), None);
                }
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_DPICHANGED if lp.0 != 0 => {
            let rect = unsafe { &*(lp.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            LRESULT(0)
        }
        WM_KEYDOWN if VIRTUAL_KEY(wp.0 as u16) == VK_ESCAPE => {
            close();
            LRESULT(0)
        }
        WM_KEYDOWN | WM_MOUSEWHEEL => {
            REFERENCE.with(|slot| {
                let mut slot = slot.borrow_mut();
                let Some(state) = slot.as_mut() else { return };
                if msg == WM_MOUSEWHEEL {
                    state.view.zoom(((wp.0 >> 16) as i16).signum() as i8);
                    return;
                }
                match VIRTUAL_KEY(wp.0 as u16) {
                    VK_ADD | VK_OEM_PLUS => state.view.zoom(1),
                    VK_SUBTRACT | VK_OEM_MINUS => state.view.zoom(-1),
                    VIRTUAL_KEY(0x46) | VIRTUAL_KEY(0x30) => state.view.zoom(0),
                    VK_LEFT => state.view.pan((-1, 0)),
                    VK_RIGHT => state.view.pan((1, 0)),
                    VK_UP => state.view.pan((0, -1)),
                    VK_DOWN => state.view.pan((0, 1)),
                    _ => {}
                }
            });
            redraw(hwnd);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            REFERENCE.with(|slot| {
                let mut slot = slot.borrow_mut();
                if slot.as_ref().is_some_and(|state| state.hwnd == hwnd) {
                    let _ = slot.take();
                }
            });
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
