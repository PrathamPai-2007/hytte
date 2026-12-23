//! Drag and drop: the shelf as a drop target, dragging items out.

use super::*;
use windows::core::w;
use windows::Win32::System::Com::{STGMEDIUM, TYMED_ISTREAM};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::GlobalSize;
use windows::Win32::UI::Shell::FILEGROUPDESCRIPTORW;

const SAVE_FIRST: &str = "Could not import image. Save it in the browser first.";

struct DropMedium(STGMEDIUM);

impl Drop for DropMedium {
    fn drop(&mut self) {
        unsafe { ReleaseStgMedium(&mut self.0) }
    }
}

impl DropMedium {
    fn global<T>(&self, read: impl FnOnce(&[u8]) -> T) -> Option<T> {
        if self.0.tymed != TYMED_HGLOBAL.0 as u32 {
            return None;
        }
        unsafe {
            let handle = self.0.u.hGlobal;
            let size = GlobalSize(handle);
            let ptr = GlobalLock(handle).cast::<u8>();
            if ptr.is_null() || size > isize::MAX as usize {
                if !ptr.is_null() {
                    let _ = GlobalUnlock(handle);
                }
                return None;
            }
            let result = read(std::slice::from_raw_parts(ptr, size));
            let _ = GlobalUnlock(handle);
            Some(result)
        }
    }
}

fn image_formats(data: &IDataObject) -> (FORMATETC, FORMATETC) {
    let (descriptor, contents) = unsafe {
        (
            RegisterClipboardFormatW(w!("FileGroupDescriptorW")),
            RegisterClipboardFormatW(w!("FileContents")),
        )
    };
    let mut contents = query(data, contents as u16);
    contents.lindex = 0;
    contents.tymed |= TYMED_ISTREAM.0 as u32;
    (query(data, descriptor as u16), contents)
}

fn has_browser_image(data: &IDataObject) -> bool {
    let (descriptor, contents) = image_formats(data);
    unsafe {
        descriptor.cfFormat != 0
            && contents.cfFormat != 0
            && data.QueryGetData(&query(data, CF_HDROP)).is_err()
            && data.QueryGetData(&descriptor).is_ok()
            && data.QueryGetData(&contents).is_ok()
    }
}

fn browser_image(data: &IDataObject) -> Result<Option<(String, Vec<u8>)>, &'static str> {
    let (descriptor, contents) = image_formats(data);
    let medium = DropMedium(unsafe { data.GetData(&descriptor) }.map_err(|_| SAVE_FIRST)?);
    let name = medium
        .global(|bytes| {
            if bytes.len() < std::mem::size_of::<FILEGROUPDESCRIPTORW>() {
                return None;
            }
            let item = unsafe {
                bytes
                    .as_ptr()
                    .cast::<FILEGROUPDESCRIPTORW>()
                    .read_unaligned()
            };
            if item.cItems != 1 {
                return None;
            }
            let name = item.fgd[0].cFileName;
            let end = name.iter().position(|&unit| unit == 0)?;
            Some(String::from_utf16_lossy(&name[..end]))
        })
        .flatten()
        .ok_or(SAVE_FIRST)?;
    // Chromium advertises a virtual .url for ordinary links. Keep the existing text path.
    if name.to_ascii_lowercase().ends_with(".url") {
        return Ok(None);
    }
    let medium = DropMedium(unsafe { data.GetData(&contents) }.map_err(|_| SAVE_FIRST)?);
    let max = crate::shelf::BROWSER_IMAGE_LIMIT;
    let oversized = "Browser image exceeds 16 MB";
    let bytes = if medium.0.tymed == TYMED_ISTREAM.0 as u32 {
        let stream = unsafe { &*medium.0.u.pstm }.as_ref().ok_or(SAVE_FIRST)?;
        let mut buf = [0u8; 64 * 1024];
        let mut bytes = Vec::new();
        loop {
            let want = (max + 1 - bytes.len()).min(buf.len());
            let mut got = 0u32;
            unsafe { stream.Read(buf.as_mut_ptr().cast(), want as u32, Some(&mut got)) }
                .ok()
                .map_err(|_| SAVE_FIRST)?;
            if got == 0 {
                break;
            }
            if got as usize > want || bytes.len() + got as usize > max {
                return Err(oversized);
            }
            bytes.extend_from_slice(&buf[..got as usize]);
        }
        bytes
    } else {
        medium
            .global(|bytes| {
                if bytes.len() > max {
                    Err(oversized)
                } else {
                    Ok(bytes.to_vec())
                }
            })
            .ok_or(SAVE_FIRST)??
    };
    Ok(Some((name, bytes)))
}

// ------------------------------------------------------------ drop target

#[windows::core::implement(IDropTarget)]
pub(super) struct Target {
    shared: Arc<Shared>,
    payload: std::cell::RefCell<Option<(DropJob, crate::drop::DropKind)>>,
    hovered: std::cell::Cell<Option<crate::transforms::Conv>>,
}

#[derive(Clone, Copy)]
pub(super) struct DropHit {
    pub rect: (f32, f32, f32, f32),
    pub op: crate::transforms::Conv,
}

fn drop_action(
    targets: [Option<DropHit>; 2],
    kind: crate::drop::DropKind,
    pt: &POINTL,
) -> Option<crate::transforms::Conv> {
    let (x, y) = (pt.x as f32, pt.y as f32);
    targets.into_iter().flatten().find_map(|hit| {
        let (l, t, r, b) = hit.rect;
        (x >= l
            && x < r
            && y >= t
            && y < b
            && kind
                .actions()
                .into_iter()
                .flatten()
                .any(|(_, op)| op == hit.op))
        .then_some(hit.op)
    })
}

pub(super) fn query(data: &IDataObject, fmt: u16) -> FORMATETC {
    let _ = data;
    FORMATETC {
        cfFormat: fmt,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

pub(super) const CF_UNICODETEXT: u16 = 13;
pub(super) const CF_HDROP: u16 = 15;

pub(super) fn accepts(data: &IDataObject) -> bool {
    unsafe {
        data.QueryGetData(&query(data, CF_HDROP)).is_ok()
            || data.QueryGetData(&query(data, CF_UNICODETEXT)).is_ok()
    }
}

fn extract(data: &IDataObject, max_text_units: usize) -> DropJob {
    let mut job = DropJob {
        paths: vec![],
        text: None,
        op: None,
    };
    unsafe {
        if let Ok(mut stg) = data.GetData(&query(data, CF_HDROP)) {
            let h = windows::Win32::UI::Shell::HDROP(stg.u.hGlobal.0);
            let n = DragQueryFileW(h, 0xFFFF_FFFF, None);
            for i in 0..n.min(256) {
                let len = DragQueryFileW(h, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                let got = DragQueryFileW(h, i, Some(&mut buf)) as usize;
                job.paths.push(String::from_utf16_lossy(&buf[..got]).into());
            }
            ReleaseStgMedium(&mut stg);
        }
        if job.paths.is_empty() {
            if let Ok(mut stg) = data.GetData(&query(data, CF_UNICODETEXT)) {
                let h = stg.u.hGlobal;
                use windows::Win32::System::Memory::GlobalSize;
                let n = (GlobalSize(h) / 2).min(max_text_units);
                let p = GlobalLock(h) as *const u16;
                if !p.is_null() {
                    let units = std::slice::from_raw_parts(p, n);
                    if let Some(end) = units.iter().position(|&c| c == 0) {
                        job.text = Some(String::from_utf16_lossy(&units[..end]));
                    }
                    let _ = GlobalUnlock(h);
                }
                ReleaseStgMedium(&mut stg);
            }
        }
    }
    job
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: windows::core::Ref<IDataObject>,
        _k: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        *self.shared.drop_targets.lock().unwrap() = [None; 2];
        self.hovered.set(None);
        let virtual_file = data.as_ref().is_some_and(has_browser_image);
        let supported = data.as_ref().filter(|d| !virtual_file && accepts(d));
        let payload = supported
            .map(|d| extract(d, 2301))
            .filter(|job| !job.paths.is_empty() || job.text.is_some())
            .map(|job| {
                let kind = job.kind();
                (job, kind)
            });
        let ok = virtual_file || supported.is_some();
        unsafe {
            if !effect.is_null() {
                *effect = if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
            }
        }
        if ok {
            let kind = payload
                .as_ref()
                .map_or(crate::drop::DropKind::Keep, |(_, kind)| *kind);
            push_event(&self.shared, UiEvent::DragEnter(kind));
        }
        self.payload.replace(payload);
        Ok(())
    }
    fn DragOver(
        &self,
        _k: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        if let Some((_, kind)) = self.payload.borrow().as_ref() {
            let targets = *self.shared.drop_targets.lock().unwrap();
            let op = drop_action(targets, *kind, pt);
            if self.hovered.replace(op) != op {
                push_event(&self.shared, UiEvent::DragHover(op));
            }
        }
        unsafe {
            if !effect.is_null() && *effect != DROPEFFECT_NONE {
                *effect = DROPEFFECT_COPY;
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> {
        self.payload.take();
        *self.shared.drop_targets.lock().unwrap() = [None; 2];
        push_event(&self.shared, UiEvent::DragLeave);
        Ok(())
    }
    fn Drop(
        &self,
        data: windows::core::Ref<IDataObject>,
        _k: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        if let Some(data) = data.as_ref().filter(|d| has_browser_image(d)) {
            match browser_image(data) {
                Ok(Some((name, bytes))) => {
                    unsafe {
                        if !effect.is_null() {
                            *effect = DROPEFFECT_COPY;
                        }
                    }
                    self.DragLeave()?;
                    let shared = self.shared.clone();
                    std::thread::spawn(move || {
                        crate::proc::eco_thread();
                        let result = crate::shelf::stage_browser_image(&bytes, &name);
                        push_event(&shared, UiEvent::BrowserImage(result));
                    });
                    return Ok(());
                }
                Ok(None) => {} // A normal browser link can still be shelved as text.
                Err(error) => {
                    unsafe {
                        if !effect.is_null() {
                            *effect = DROPEFFECT_NONE;
                        }
                    }
                    self.DragLeave()?;
                    push_event(&self.shared, UiEvent::BrowserImage(Err(error.into())));
                    return Ok(());
                }
            }
        }
        let payload = self.payload.take().or_else(|| {
            let data = data.as_ref().filter(|d| accepts(d))?;
            let job = extract(data, 4 * 1024 * 1024);
            (!job.paths.is_empty() || job.text.is_some())
                .then_some((job, crate::drop::DropKind::Keep))
        });
        unsafe {
            if !effect.is_null() {
                *effect = if payload.is_some() {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
        push_event(&self.shared, UiEvent::DragLeave);
        let targets = std::mem::take(&mut *self.shared.drop_targets.lock().unwrap());
        if let Some((mut job, kind)) = payload {
            job.op = drop_action(targets, kind, pt);
            if job.op == Some(crate::transforms::Conv::SaveNote) {
                if let Some(text) = job.text {
                    push_event(&self.shared, UiEvent::DropNote(text));
                }
            } else if job.op.is_some() {
                let _ = self.shared.drop_tx.send(job);
            } else {
                push_event(&self.shared, UiEvent::ShelfAdd(job));
            }
        }
        Ok(())
    }
}

pub(super) fn register_drop_target(hwnd: HWND, shared: Arc<Shared>) {
    unsafe {
        let t: IDropTarget = Target {
            shared,
            payload: Default::default(),
            hovered: Default::default(),
        }
        .into();
        let _ = RegisterDragDrop(hwnd, &t);
    }
}

// --------------------------------------------------------------- drag out

#[windows::core::implement(IDropSource)]
pub(super) struct Source;

#[allow(non_snake_case)]
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(
        &self,
        escape: windows::core::BOOL,
        keys: MODIFIERKEYS_FLAGS,
    ) -> windows::core::HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if keys.0 & 1 == 0 {
            DRAGDROP_S_DROP
        } else {
            windows::core::HRESULT(0)
        }
    }
    fn GiveFeedback(&self, _effect: DROPEFFECT) -> windows::core::HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Drag a Shell data object containing all selected paths.
pub(super) fn shelf_drag(paths: &[std::path::PathBuf]) -> DROPEFFECT {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        BHID_DataObject, SHCreateShellItemArrayFromIDLists, SHParseDisplayName,
    };
    if paths.is_empty() {
        return DROPEFFECT_NONE;
    }
    unsafe {
        let mut pidls = Vec::with_capacity(paths.len());
        let array = (|| {
            for path in paths {
                let mut pidl = std::ptr::null_mut();
                SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut pidl, 0, None)
                    .ok()?;
                pidls.push(pidl.cast_const());
            }
            SHCreateShellItemArrayFromIDLists(&pidls).ok()
        })();
        for pidl in pidls {
            CoTaskMemFree(Some(pidl.cast()));
        }
        let Some(data) = array.and_then(|items| {
            items
                .BindToHandler::<_, IDataObject>(None, &BHID_DataObject)
                .ok()
        }) else {
            return DROPEFFECT_NONE;
        };
        let src: IDropSource = Source.into();
        let mut effect = DROPEFFECT_NONE;
        let _ = DoDragDrop(&data, &src, DROPEFFECT_COPY | DROPEFFECT_MOVE, &mut effect);
        effect
    }
}

// ----------------------------------------------------------------- wndproc

pub(super) fn lo(l: LPARAM) -> i32 {
    (l.0 & 0xFFFF) as i16 as i32
}
pub(super) fn hi(l: LPARAM) -> i32 {
    ((l.0 >> 16) & 0xFFFF) as i16 as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{drop::DropKind, transforms::Conv};

    #[test]
    fn screen_point_activates_only_the_visible_payload_action() {
        let hits = [
            Some(DropHit {
                rect: (-114.0, 46.0, -20.0, 95.0),
                op: Conv::Ocr,
            }),
            None,
        ];
        let target = POINTL { x: -75, y: 75 };
        assert_eq!(drop_action(hits, DropKind::Image, &target), Some(Conv::Ocr));
        assert_eq!(drop_action(hits, DropKind::Keep, &target), None);
        assert_eq!(
            drop_action(hits, DropKind::Image, &POINTL { x: -20, y: 75 }),
            None
        );
    }
}
