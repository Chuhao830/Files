//! The system side of the desktop that files draws itself. The rules and the data live in
//! `rf_core::desktop` and are tested there on plain data; this module reads what Windows holds and hands it over as that data.
//! EVERYTHING HERE IS READ-ONLY: nothing writes the registry, the wallpaper setting, the Desktop folders or Explorer's state.
//!
//! | file | what it is |
//! |---|---|
//! | `monitors` | the connected monitors: rectangles, work areas, scale, stable device path |
//! | `regnotify` | `RegNotifyChangeKeyValue` on a list of keys, one thread, stops on drop |
//! | `cover` | cover windows over Explorer's desktop (moves only our own windows) |
//! | `dirs` | the Desktop and Public Desktop known-folder paths |
//! | `shared_delete` | deleting items of the Public Desktop from an elevated copy |
//!
//! Every shell call that is not a plain file call goes through [`crate::sta::call`] (workers that call the shell themselves hang it:
//! see the comment there). Every function may block; none belongs on the UI thread.

pub mod cover;
pub mod dirs;
pub mod monitors;
pub mod regnotify;
pub mod shared_delete;

/// The longest the shell thread is waited for in this module.
pub(crate) const SHELL_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
