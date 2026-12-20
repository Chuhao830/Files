//! Monitor rectangle geometry kept for the snip overlay: convert a physical-monitor rectangle to logical pixels and match a toolkit
//! display to its monitor. Pure; moved out of the deleted Dock shell's cover host.

use rf_core::desktop::geom::Rect;
use rf_win::desktop::monitors::MonitorInfo;

/// A window's bounds in the toolkit's terms: logical pixels of the monitor it is on (physical / scale). `rect` is the monitor rectangle.
pub fn logical_bounds(rect: Rect, scale: f32) -> (f32, f32, f32, f32) {
    let s = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    (rect.left as f32 / s, rect.top as f32 / s, rect.width() as f32 / s, rect.height() as f32 / s)
}

/// Whether a display the toolkit reports (its bounds in logical pixels of its own scale) is the monitor `m`.
pub fn is_same_display(logical: (f32, f32, f32, f32), m: &MonitorInfo) -> bool {
    let s = m.dpi as f32 / 96.0;
    let (x, y, w, h) = logical_bounds(m.rect, s);
    (logical.0 - x).abs() < 1.5 && (logical.1 - y).abs() < 1.5 && (logical.2 - w).abs() < 1.5 && (logical.3 - h).abs() < 1.5
}
