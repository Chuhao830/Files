//! Colour look for the snip toolbar / notice. Kept out of the deleted Dock shell: a light/dark palette and the frame look the overlay
//! windows paint with.
//!
//! The colours mirror the Dock's island palette: dark 0x1C1C1E at 72 %, light 0xF5F5F7 at 78 %, light text on dark glass, dark text on
//! light. The Dock's own glass/plain coupling is dropped — the snip window always paints its own plain fill.

use gpui_kit::{Hsla, rgb};

use crate::theme::Palette as ThemePalette;

/// A colour and how opaque it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub rgb: u32,
    pub alpha: f32,
}

impl Tint {
    pub const fn new(rgb: u32, alpha: f32) -> Tint {
        Tint { rgb, alpha }
    }

    pub fn hsla(self) -> Hsla {
        let mut h: Hsla = rgb(self.rgb).into();
        h.a = self.alpha;
        h
    }

    /// Between two tints: `t` 0 is `a`, 1 is `b` (colour channel by channel, and the opacity).
    pub fn mix(a: Tint, b: Tint, t: f32) -> Tint {
        let t = t.clamp(0.0, 1.0);
        let ch = |shift: u32| {
            let (x, y) = (((a.rgb >> shift) & 0xFF) as f32, ((b.rgb >> shift) & 0xFF) as f32);
            (x + (y - x) * t).round() as u32
        };
        Tint { rgb: ch(16) << 16 | ch(8) << 8 | ch(0), alpha: a.alpha + (b.alpha - a.alpha) * t }
    }
}

/// The colours of one frame: the dark look (`mix` 0.0) and the light one (`mix` 1.0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub mix: f32,
}

impl Palette {
    fn pick(self, f: impl Fn(bool) -> Tint) -> Tint {
        Tint::mix(f(true), f(false), self.mix)
    }

    pub fn fallback_fill(self) -> Tint {
        self.pick(fallback_fill)
    }

    pub fn text(self) -> Tint {
        self.pick(text)
    }

    pub fn text_secondary(self) -> Tint {
        self.pick(text_secondary)
    }

    pub fn field_fill(self) -> Tint {
        self.pick(field_fill)
    }

    pub fn hover_fill(self) -> Tint {
        self.pick(hover_fill)
    }

    pub fn pressed_fill(self) -> Tint {
        self.pick(pressed_fill)
    }

    pub fn press_plate(self) -> Tint {
        self.pick(press_plate)
    }

    pub fn separator(self) -> Tint {
        self.pick(separator)
    }

    pub fn placeholder_fill(self) -> Tint {
        self.pick(placeholder_fill)
    }
}

/// The colours of one frame.
pub struct Look {
    pub pal: Palette,
    /// The system dark look (light text on dark glass).
    pub dark: bool,
    pub accent: Hsla,
    /// The glyph or text on a surface filled with the accent: dark on a light accent, white on a deep one.
    pub on_accent: Hsla,
}

impl Look {
    /// The frame's palette decides the tone; the app's own palette supplies the accent and the colour that goes on it.
    pub fn of(pal: Palette) -> Look {
        let dark = pal.mix < 0.5;
        let theme = if dark { ThemePalette::dark() } else { ThemePalette::light() };
        Look { pal, dark, accent: theme.accent, on_accent: theme.accent_text }
    }
}

fn fallback_fill(dark: bool) -> Tint {
    if dark { Tint::new(0x1C1C1E, 0.72) } else { Tint::new(0xF5F5F7, 0.78) }
}

fn text(dark: bool) -> Tint {
    if dark { Tint::new(0xFFFFFF, 0.94) } else { Tint::new(0x1A1A1A, 0.92) }
}

fn text_secondary(dark: bool) -> Tint {
    if dark { Tint::new(0xFFFFFF, 0.70) } else { Tint::new(0x000000, 0.62) }
}

fn field_fill(dark: bool) -> Tint {
    if dark { Tint::new(0xFFFFFF, 0.10) } else { Tint::new(0x000000, 0.07) }
}

fn hover_fill(dark: bool) -> Tint {
    if dark { Tint::new(0xFFFFFF, 0.10) } else { Tint::new(0x000000, 0.08) }
}

fn pressed_fill(dark: bool) -> Tint {
    if dark { Tint::new(0xFFFFFF, 0.16) } else { Tint::new(0x000000, 0.13) }
}

fn press_plate(dark: bool) -> Tint {
    if dark { Tint::new(0xFFFFFF, 0.24) } else { Tint::new(0x000000, 0.19) }
}

fn separator(dark: bool) -> Tint {
    if dark { Tint::new(0xFFFFFF, 0.22) } else { Tint::new(0x000000, 0.20) }
}

fn placeholder_fill(dark: bool) -> Tint {
    if dark { Tint::new(0xFFFFFF, 0.14) } else { Tint::new(0x000000, 0.10) }
}
