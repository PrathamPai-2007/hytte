//! Native folder picker for adding a workspace to Projects.

use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use windows::core::{w, HRESULT, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};

const ERROR_CANCELLED: HRESULT = HRESULT(0x8007_04C7u32 as i32);

/// Let the user choose a real filesystem folder. The UI thread initialized OLE when its window
/// was created, which is the apartment model required by the common file dialog.
pub(super) fn pick_folder(owner: HWND) -> windows::core::Result<Option<PathBuf>> {
    pick_folder_with_title(owner, w!("Choose a project folder"))
}

pub(super) fn pick_folder_with_title(
    owner: HWND,
    title: PCWSTR,
) -> windows::core::Result<Option<PathBuf>> {
    pick_path(owner, title, true)
}

pub(crate) fn pick_path(
    owner: HWND,
    title: PCWSTR,
    folder: bool,
) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        use windows::Win32::UI::Shell::FOS_FILEMUSTEXIST;
        dialog.SetOptions(
            FOS_FORCEFILESYSTEM
                | if folder {
                    FOS_PICKFOLDERS
                } else {
                    FOS_FILEMUSTEXIST
                },
        )?;
        dialog.SetTitle(title)?;

        match dialog.Show(Some(owner)) {
            Ok(()) => {}
            Err(error) if error.code() == ERROR_CANCELLED => return Ok(None),
            Err(error) => return Err(error),
        }

        let item = dialog.GetResult()?;
        let display_name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(std::ffi::OsString::from_wide(
            PCWSTR(display_name.0).as_wide(),
        ));
        CoTaskMemFree(Some(display_name.0.cast()));
        Ok(Some(path))
    }
}
