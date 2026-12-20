//! The on-disk Desktop folders, found by asking the system for the known folders (a OneDrive-redirected or renamed Desktop is whatever
//! Windows says; no path is ever built by hand).

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_PublicDesktop, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::GUID;

fn known_folder(id: &GUID) -> Option<PathBuf> {
    let id = *id;
    crate::sta::call(super::SHELL_LIMIT, move || unsafe {
        let p = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    })
    .flatten()
}

/// The user's Desktop folder, wherever Windows has put it (`FOLDERID_Desktop`: localised, possibly redirected to OneDrive).
pub fn user_desktop_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_Desktop)
}

/// The Public (all users) Desktop folder (`FOLDERID_PublicDesktop`).
pub fn public_desktop_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_PublicDesktop)
}
