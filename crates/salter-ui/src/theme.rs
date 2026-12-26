//! The Windows 11 Fluent colours. Names and values follow the WinUI theme resources; `docs/design.md` explains
//! where each one is used.

use crate::paint::{Color, argb};

/// Light, dark or a high-contrast theme.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(missing_docs)]
pub enum Mode {
    Light,
    Dark,
    HighContrast(SystemColors),
}

/// The colours of a high-contrast theme.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(missing_docs)]
pub struct SystemColors {
    pub window: Color,
    pub text: Color,
    pub highlight: Color,
    pub highlight_text: Color,
    pub disabled: Color,
    pub link: Color,
}

/// The shades of the user's accent colour the flyout uses.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(missing_docs)]
pub struct Accent {
    pub light2: Color,
    pub light3: Color,
    pub dark1: Color,
    pub dark2: Color,
}

impl Default for Accent {
    /// The default Windows blue.
    fn default() -> Self {
        Self {
            light2: argb(0xFF4C_C2FF),
            light3: argb(0xFF99_EBFF),
            dark1: argb(0xFF00_5FB8),
            dark2: argb(0xFF00_3E92),
        }
    }
}

/// Every colour the flyout draws with.
#[derive(Debug, Clone, PartialEq)]
#[allow(missing_docs)]
pub struct Theme {
    pub dark: bool,
    pub high_contrast: bool,
    pub text: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub text_disabled: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,
    pub accent_disabled: Color,
    pub accent_text: Color,
    pub on_accent: Color,
    pub on_accent_pressed: Color,
    pub on_accent_disabled: Color,
    pub control: Color,
    pub control_hover: Color,
    pub control_pressed: Color,
    pub control_disabled: Color,
    /// A text box with the focus.
    pub control_input: Color,
    pub control_stroke: Color,
    /// The heavier end of the outline that lifts buttons off the surface.
    pub control_edge: Color,
    /// Outlines that must stand out: check boxes, switches, the underline of a text box.
    pub control_strong: Color,
    pub control_strong_disabled: Color,
    pub track: Color,
    pub track_hover: Color,
    pub segment: Color,
    pub subtle_hover: Color,
    pub subtle_pressed: Color,
    pub card: Color,
    pub card_stroke: Color,
    pub divider: Color,
    pub floating: Color,
    pub floating_hover: Color,
    pub floating_pressed: Color,
    pub floating_stroke: Color,
    /// Menus and tooltips.
    pub popup: Color,
    pub success: Color,
    pub critical: Color,
    pub focus_outer: Color,
    pub focus_inner: Color,
    /// A very light layer over the acrylic backdrop.
    pub glass: Color,
    /// The window without acrylic: a gradient from top to bottom.
    pub solid: [Color; 2],
    /// The window's one-pixel outline, drawn by the system.
    pub rim: Color,
}

impl Theme {
    /// Creates the theme for a mode and accent.
    pub fn new(mode: Mode, accent: Accent) -> Self {
        match mode {
            Mode::Dark => Self::dark(accent),
            Mode::Light => Self::light(accent),
            Mode::HighContrast(colors) => Self::contrast(colors),
        }
    }

    fn dark(accent: Accent) -> Self {
        Self {
            dark: true,
            high_contrast: false,
            text: argb(0xFFFF_FFFF),
            text_secondary: argb(0xC5FF_FFFF),
            text_tertiary: argb(0x87FF_FFFF),
            text_disabled: argb(0x5DFF_FFFF),
            accent: accent.light2,
            accent_hover: accent.light2.fade(0.9),
            accent_pressed: accent.light2.fade(0.8),
            accent_disabled: argb(0x28FF_FFFF),
            accent_text: accent.light3,
            on_accent: argb(0xFF00_0000),
            on_accent_pressed: argb(0x8000_0000),
            on_accent_disabled: argb(0x87FF_FFFF),
            control: argb(0x0FFF_FFFF),
            control_hover: argb(0x15FF_FFFF),
            control_pressed: argb(0x08FF_FFFF),
            control_disabled: argb(0x0BFF_FFFF),
            control_input: argb(0xB31E_1E1E),
            control_stroke: argb(0x12FF_FFFF),
            control_edge: argb(0x18FF_FFFF),
            control_strong: argb(0x8BFF_FFFF),
            control_strong_disabled: argb(0x28FF_FFFF),
            track: argb(0x1900_0000),
            track_hover: argb(0x0BFF_FFFF),
            segment: argb(0xFF45_4545),
            subtle_hover: argb(0x0FFF_FFFF),
            subtle_pressed: argb(0x0AFF_FFFF),
            card: argb(0x0DFF_FFFF),
            card_stroke: argb(0x1900_0000),
            divider: argb(0x15FF_FFFF),
            floating: argb(0xE62C_2C2C),
            floating_hover: argb(0xF238_3838),
            floating_pressed: argb(0xF226_2626),
            floating_stroke: argb(0x3300_0000),
            popup: argb(0xFF2C_2C2C),
            success: argb(0xFF6C_CB5F),
            critical: argb(0xFFFF_99A4),
            focus_outer: argb(0xFFFF_FFFF),
            focus_inner: argb(0xB300_0000),
            glass: argb(0x2E00_0000),
            solid: [argb(0xFF0E_1013), argb(0xFF1B_1E24)],
            rim: argb(0xFF36_393F),
        }
    }

    fn light(accent: Accent) -> Self {
        Self {
            dark: false,
            high_contrast: false,
            text: argb(0xE400_0000),
            text_secondary: argb(0x9E00_0000),
            text_tertiary: argb(0x7200_0000),
            text_disabled: argb(0x5C00_0000),
            accent: accent.dark1,
            accent_hover: accent.dark1.fade(0.9),
            accent_pressed: accent.dark1.fade(0.8),
            accent_disabled: argb(0x3700_0000),
            accent_text: accent.dark2,
            on_accent: argb(0xFFFF_FFFF),
            on_accent_pressed: argb(0xB3FF_FFFF),
            on_accent_disabled: argb(0xFFFF_FFFF),
            control: argb(0xB3FF_FFFF),
            control_hover: argb(0x80F9_F9F9),
            control_pressed: argb(0x4DF9_F9F9),
            control_disabled: argb(0x4DF9_F9F9),
            control_input: argb(0xFFFF_FFFF),
            control_stroke: argb(0x0F00_0000),
            control_edge: argb(0x2900_0000),
            control_strong: argb(0x7200_0000),
            control_strong_disabled: argb(0x3700_0000),
            track: argb(0x0600_0000),
            track_hover: argb(0x0F00_0000),
            segment: argb(0xFFFF_FFFF),
            subtle_hover: argb(0x0900_0000),
            subtle_pressed: argb(0x0600_0000),
            card: argb(0xB3FF_FFFF),
            card_stroke: argb(0x0F00_0000),
            divider: argb(0x0F00_0000),
            floating: argb(0xF0FB_FBFB),
            floating_hover: argb(0xF7F3_F3F3),
            floating_pressed: argb(0xF7EB_EBEB),
            floating_stroke: argb(0x0F00_0000),
            popup: argb(0xFFF9_F9F9),
            success: argb(0xFF0F_7B0F),
            critical: argb(0xFFC4_2B1C),
            focus_outer: argb(0xE400_0000),
            focus_inner: argb(0xB3FF_FFFF),
            glass: argb(0x40FF_FFFF),
            solid: [argb(0xFFF7_F8FA), argb(0xFFE8_ECF2)],
            rim: argb(0xFFC4_C8CF),
        }
    }

    fn contrast(c: SystemColors) -> Self {
        let clear = Color::TRANSPARENT;
        Self {
            dark: c.window.r + c.window.g + c.window.b < 1.5,
            high_contrast: true,
            text: c.text,
            text_secondary: c.text,
            text_tertiary: c.text,
            text_disabled: c.disabled,
            accent: c.highlight,
            accent_hover: c.highlight,
            accent_pressed: c.highlight,
            accent_disabled: c.window,
            accent_text: c.link,
            on_accent: c.highlight_text,
            on_accent_pressed: c.highlight_text,
            on_accent_disabled: c.disabled,
            control: c.window,
            control_hover: c.window,
            control_pressed: c.window,
            control_disabled: c.window,
            control_input: c.window,
            control_stroke: c.text,
            control_edge: c.text,
            control_strong: c.text,
            control_strong_disabled: c.disabled,
            track: c.window,
            track_hover: c.window,
            segment: c.highlight,
            subtle_hover: c.text.fade(0.25),
            subtle_pressed: c.text.fade(0.35),
            card: clear,
            card_stroke: c.text,
            divider: c.text,
            floating: c.window,
            floating_hover: c.window,
            floating_pressed: c.window,
            floating_stroke: c.text,
            popup: c.window,
            success: c.text,
            critical: c.text,
            focus_outer: c.text,
            focus_inner: c.window,
            glass: c.window,
            solid: [c.window; 2],
            rim: c.text,
        }
    }

    /// The text of a selected segment.
    pub fn segment_text(&self) -> Color {
        if self.high_contrast { self.on_accent } else { self.text }
    }
}
