//! The portable copy keeps its settings next to itself.
//!
//! WHY (issue 71: "The portable version should save the settings in the same folder as the executable and not inside the system's
//! AppData/Roaming folder"). The portable zip is a folder with the launcher `files.exe` at the root and the program in `current\`;
//! an update replaces `current\` and nothing else. The sibling launcher is what marks a copy as portable (an installed copy has
//! no launcher beside its program folder), so no blank `.portable` marker file is shipped for a cleanup tool to delete. The data
//! goes into `data\` beside `current\`: it moves with the folder (a USB stick, another PC) and survives updates.
//!
//! The portable copy reads and writes only its own `data\`. A fresh package starts from the defaults; it never copies the installed
//! copy's `%APPDATA%\files` settings, layouts or sessions, and never takes another version folder's data. If `data\` is absent it
//! is made empty. Nothing is moved or deleted in AppData.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The data folder of a portable copy started from `exe`: `<root>\data` when `exe` is in `<root>\current` and the launcher
/// `<root>\files.exe` sits beside `current\` (`is_file` says whether a path is a file). An installed copy runs from its own
/// program folder, with no sibling launcher, so there is no blank `.portable` marker to leave behind for a cleanup tool to delete.
pub fn data_dir_for(exe: &Path, is_file: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    let current = exe.parent()?;
    if !current.file_name()?.to_string_lossy().eq_ignore_ascii_case("current") {
        return None;
    }
    let root = current.parent()?;
    is_file(&root.join("files.exe")).then(|| root.join("data"))
}

/// This program's data folder when it runs as the portable copy (made when absent), else `None`.
pub fn data_dir() -> Option<PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().ok()?;
        let dir = data_dir_for(&exe, &|p| p.is_file())?;
        // The portable copy keeps its own data only. A fresh package starts from the defaults and never reads
        // the installed copy's AppData settings or another version's folder; the data dir is made if absent.
        let _ = std::fs::create_dir_all(&dir);
        Some(dir)
    })
    .clone()
}

/// The portable copy's own launcher, `<root>\files.exe`: Velopack's stub beside `current\`, which an update leaves where it is.
/// `None` for an installed copy, or a portable folder without one.
pub fn launcher() -> Option<PathBuf> {
    data_dir()?;
    let exe = std::env::current_exe().ok()?;
    let stub = exe.parent()?.parent()?.join(exe.file_name()?);
    stub.is_file().then_some(stub)
}

/// Gives a window of the portable copy what the taskbar pins: the launcher ([`launcher`]), not the running program.
///
/// WHY (issue 184: "with each update the pinning goes away", on the portable copy). A pinned window is pinned as its program,
/// `current\files.exe`; an update replaces `current\`, and Windows drops a pin whose file went away. The installed copy has
/// Velopack's Start menu shortcut, which the taskbar pins instead (same AppUserModelID); the portable copy has none. With the
/// window's relaunch command set to the launcher, the pin is a shortcut to the launcher, which every update keeps.
pub fn mark_window(hwnd: isize, app_id: &str) {
    let Some(stub) = launcher() else { return };
    let Ok(exe) = std::env::current_exe() else { return };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Storage::EnhancedStorage::{
        PKEY_AppUserModel_ID, PKEY_AppUserModel_RelaunchCommand, PKEY_AppUserModel_RelaunchDisplayNameResource,
        PKEY_AppUserModel_RelaunchIconResource,
    };
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    let command = format!("\"{}\"", stub.display());
    let icon = format!("{},0", exe.display());
    let set = || -> windows::core::Result<()> {
        let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(HWND(hwnd as *mut _))? };
        unsafe {
            store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(app_id))?;
            store.SetValue(&PKEY_AppUserModel_RelaunchCommand, &PROPVARIANT::from(command.as_str()))?;
            store.SetValue(&PKEY_AppUserModel_RelaunchDisplayNameResource, &PROPVARIANT::from("Files"))?;
            store.SetValue(&PKEY_AppUserModel_RelaunchIconResource, &PROPVARIANT::from(icon.as_str()))?;
            store.Commit()
        }
    };
    if let Err(e) = set() {
        log::warn!("portable: the window's relaunch command could not be set: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_copy_in_a_portable_folder_has_a_data_folder_of_its_own() {
        let launcher = |root: &'static str| move |p: &Path| p == Path::new(root).join("files.exe");
        let exe = Path::new(r"E:\Tools\files\current\files.exe");
        assert_eq!(data_dir_for(exe, &launcher(r"E:\Tools\files")), Some(PathBuf::from(r"E:\Tools\files\data")));
        assert_eq!(data_dir_for(exe, &|_| false), None, "an installed copy has no sibling launcher");
        assert_eq!(data_dir_for(Path::new(r"E:\build\files.exe"), &|_| true), None, "a build is not in current");
    }
}
