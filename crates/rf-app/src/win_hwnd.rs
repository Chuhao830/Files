//! Win32 window handle helpers shared by the main app.
//!
//! Extracted from the old DirectLook module (`look/window.rs`); this only reads the Win32 HWND out of a
//! GPUI window, it has nothing to do with the removed preview program.

/// The Win32 HWND behind a GPUI window, or `0` when it is not a Win32 window.
pub(crate) fn hwnd_of(window: &gpui_kit::Window) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}
