//! Native color selection for appearance settings.

use gpui_kit::Hsla;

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

/// Opens Windows' common color dialog on the long-lived STA shell thread.
///
/// `ChooseColorW` runs its own modal message loop. Calling it directly inside a
/// GPUI click handler re-enters the window proc while GPUI is still handling the
/// click; the dialog's paint/input messages can therefore corrupt or abort the
/// UI thread. The shell STA thread has the message pump and COM apartment used
/// by the rest of Windows' shell dialogs.
#[cfg(windows)]
pub(crate) async fn pick(current: Hsla) -> ColorPick {
    use futures::channel::oneshot;

    let rgb = current.to_rgb();
    let (tx, rx) = oneshot::channel();
    rf_win::sta::run(move |owner| {
        let result = rf_win::color_picker::pick_color(owner, byte(rgb.r), byte(rgb.g), byte(rgb.b));
        let _ = tx.send(result);
    });

    match rx.await {
        Ok(Ok(Some((r, g, b)))) => ColorPick::Picked(format_rgba(r, g, b, current.a)),
        Ok(Ok(None)) => ColorPick::Canceled,
        Ok(Err(error)) => {
            log::warn!("native color picker failed: {error}");
            ColorPick::Unavailable
        }
        Err(_) => {
            log::warn!("native color picker did not return a result");
            ColorPick::Unavailable
        }
    }
}

#[cfg(not(windows))]
pub(crate) async fn pick(_current: Hsla) -> ColorPick {
    ColorPick::Unavailable
}
