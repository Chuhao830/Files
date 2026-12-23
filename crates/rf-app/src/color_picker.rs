//! Native color selection for appearance settings.

use gpui_kit::{Hsla, Window};

#[derive(Debug)]
pub(crate) enum ColorPick {
    Picked(String),
    Canceled,
    Unavailable,
}

fn byte(value: f32) -> u8 {
    (value * 255.0).round().clamp(0.0, 255.0) as u8
}

pub(crate) fn format_rgba(r: u8, g: u8, b: u8, a: f32) -> String {
    let a = byte(a);
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}

pub(crate) fn pick(window: &Window, current: Hsla) -> ColorPick {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;

        let rgb = current.to_rgb();
        let owner = HWND(crate::win_hwnd::hwnd_of(window) as *mut _);
        match rf_win::color_picker::pick_color(owner, byte(rgb.r), byte(rgb.g), byte(rgb.b)) {
            Ok(Some((r, g, b))) => {
                ColorPick::Picked(format_rgba(r, g, b, current.a))
            }
            Ok(None) => ColorPick::Canceled,
            Err(_) => ColorPick::Unavailable,
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (window, current);
        ColorPick::Unavailable
    }
}
