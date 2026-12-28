//! Official Blood programming language (`https://blood-lang.org/`) colour palette and geometry tokens
//! mapped onto WinUI 3's semantic theme system.

use ferroui_base::media::Color;

/// Exact Blood drop SVG path data from `https://blood-lang.org/favicon.svg` (`viewBox="0 0 1024 1024"`).
pub const BLOOD_DROP_PATH_DATA: &str =
    "M 494.75 307.37 A 20.0 20.0 0 0 1 529.25 307.37 L 648.24 509.99 A 158.0 158.0 0 1 1 375.76 509.99 Z";

/// Compact Blood drop path scaled to a `0..24` icon box for inline UI emblems.
pub const BLOOD_DROP_ICON_PATH_DATA: &str =
    "M 11.4 3.4 A 0.65 0.65 0 0 1 12.6 3.4 L 17.6 12.1 A 6.6 6.6 0 1 1 6.4 12.1 Z";

/// Complete Blood theme colour palette for one theme variant (Dark, Light, or High Contrast).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BloodPalette {
    // --- Surfaces & Grounds ---
    /// Primary window ground (`#090909` dark / `#F4F3EE` light).
    pub ground: Color,
    /// Secondary ground (`#0D0D0F` dark / `#ECEAE3` light).
    pub ground_secondary: Color,
    /// Elevated card surface (`#111114` dark / `#FFFFFF` light).
    pub surface: Color,
    /// Higher-elevation surface / flyout (`#17171B` dark / `#FAF9F6` light).
    pub surface_elevated: Color,
    /// Deep alternate backdrop (`#050506` dark / `#E4E1D8` light).
    pub ground_alt: Color,

    // --- Controls ---
    /// Rest control fill (buttons, text boxes, combos).
    pub control_fill: Color,
    /// Hover control fill.
    pub control_fill_hover: Color,
    /// Pressed control fill.
    pub control_fill_pressed: Color,
    /// Disabled control fill.
    pub control_fill_disabled: Color,
    /// Focused text input surface.
    pub input_active: Color,
    /// Solid control fill (slider outer thumb, strong badge).
    pub control_solid: Color,
    /// Strong control fill (slider rail, progress track).
    pub control_strong: Color,
    /// Disabled strong control fill.
    pub control_strong_disabled: Color,
    /// Subtle hover fill.
    pub subtle_hover: Color,
    /// Subtle pressed fill.
    pub subtle_pressed: Color,

    // --- Blood Crimson Accents ---
    /// Signature Blood red (`#DC1F3A` — `--bs-red`).
    pub accent: Color,
    /// Hover / bright crimson (`#E8324C` — `--bs-kick-ink`).
    pub accent_light1: Color,
    /// Active pulse crimson (`#F4475F`).
    pub accent_light2: Color,
    /// Accent text on dark surfaces (`#FF6B81`).
    pub accent_light3: Color,
    /// Deeper crimson (`#B81830`).
    pub accent_dark1: Color,
    /// Coagulated dark crimson (`#8C1124`).
    pub accent_dark2: Color,
    /// Subtle crimson surface tint (`#3B111B`).
    pub accent_dark3: Color,
    /// High-energy danger / arterial crimson (`#FF4057` — `--danger`).
    pub danger: Color,
    /// Muted crimson tint for selected list rows / subtle highlights.
    pub accent_subtle_bg: Color,

    // --- Ink / Typography ---
    /// Primary text ink (`#F2F2F2` dark / `#0E0E10` light).
    pub text_primary: Color,
    /// Secondary ink (`#A4A39D` dark / `#52514C` light).
    pub text_secondary: Color,
    /// Tertiary ink (`#706F6A` dark / `#7A7872` light).
    pub text_tertiary: Color,
    /// Disabled ink.
    pub text_disabled: Color,
    /// Inverse text.
    pub text_inverse: Color,
    /// Text on accent controls (high-contrast legible ink on `#DC1F3A`).
    pub text_on_accent: Color,
    /// Secondary text on accent controls.
    pub text_on_accent_secondary: Color,
    /// Disabled text on accent controls.
    pub text_on_accent_disabled: Color,
    /// Signature `blood-lang.org` black-ink-on-crimson stamp foreground (`#090909`).
    pub stamp_foreground: Color,

    // --- Hairlines & Strokes ---
    /// Primary hairline border (`#2A2A30` dark / `#D4D0C7` light).
    pub border_default: Color,
    /// Highlighted top/hover border (`#3E3E47` dark / `#BDB8AC` light).
    pub border_secondary: Color,
    /// Strong structural rule (`#555560` dark / `#999489` light).
    pub border_strong: Color,
    /// Card hairline stroke.
    pub card_stroke: Color,
    /// Divider rule.
    pub divider: Color,
    /// Focus outer ring (`#FF4057` dark / `#C81932` light).
    pub focus_outer: Color,
    /// Focus inner ring.
    pub focus_inner: Color,

    // --- Semantic Status ---
    pub success: Color,
    pub success_bg: Color,
    pub caution: Color,
    pub caution_bg: Color,
    pub critical: Color,
    pub critical_bg: Color,
}

impl BloodPalette {
    /// Signature `blood-lang.org` **Obsidian Ink** dark palette.
    pub const DARK: Self = Self {
        ground: Color::from_rgb(0x09, 0x09, 0x0A),
        ground_secondary: Color::from_rgb(0x0E, 0x0E, 0x10),
        surface: Color::from_rgb(0x12, 0x12, 0x15),
        surface_elevated: Color::from_rgb(0x18, 0x18, 0x1C),
        ground_alt: Color::from_rgb(0x05, 0x05, 0x06),

        control_fill: Color::from_rgb(0x19, 0x19, 0x1D),
        control_fill_hover: Color::from_rgb(0x23, 0x23, 0x29),
        control_fill_pressed: Color::from_rgb(0x13, 0x13, 0x16),
        control_fill_disabled: Color::from_argb(0x99, 0x16, 0x16, 0x19),
        input_active: Color::from_rgb(0x11, 0x11, 0x14),
        control_solid: Color::from_rgb(0x2B, 0x2B, 0x32),
        control_strong: Color::from_rgb(0x52, 0x52, 0x5B),
        control_strong_disabled: Color::from_rgb(0x2E, 0x2E, 0x34),
        subtle_hover: Color::from_argb(0x1A, 0xDC, 0x1F, 0x3A),
        subtle_pressed: Color::from_argb(0x28, 0xDC, 0x1F, 0x3A),

        accent: Color::from_rgb(0xDC, 0x1F, 0x3A),
        accent_light1: Color::from_rgb(0xE8, 0x32, 0x4C),
        accent_light2: Color::from_rgb(0xF4, 0x47, 0x5F),
        accent_light3: Color::from_rgb(0xFF, 0x6E, 0x82),
        accent_dark1: Color::from_rgb(0xB8, 0x18, 0x30),
        accent_dark2: Color::from_rgb(0x8C, 0x11, 0x24),
        accent_dark3: Color::from_rgb(0x4B, 0x1A, 0x26),
        danger: Color::from_rgb(0xFF, 0x40, 0x57),
        accent_subtle_bg: Color::from_rgb(0x28, 0x10, 0x17),

        text_primary: Color::from_rgb(0xF2, 0xF2, 0xF0),
        text_secondary: Color::from_rgb(0xA4, 0xA3, 0x9D),
        text_tertiary: Color::from_rgb(0x70, 0x6F, 0x6A),
        text_disabled: Color::from_rgb(0x52, 0x52, 0x56),
        text_inverse: Color::from_rgb(0x09, 0x09, 0x0A),
        text_on_accent: Color::from_rgb(0xFF, 0xFF, 0xFF),
        text_on_accent_secondary: Color::from_argb(0xD8, 0xFF, 0xFF, 0xFF),
        text_on_accent_disabled: Color::from_argb(0x88, 0xFF, 0xFF, 0xFF),
        stamp_foreground: Color::from_rgb(0x09, 0x09, 0x0A),

        border_default: Color::from_rgb(0x2A, 0x2A, 0x30),
        border_secondary: Color::from_rgb(0x42, 0x42, 0x4C),
        border_strong: Color::from_rgb(0x5E, 0x5E, 0x6A),
        card_stroke: Color::from_rgb(0x24, 0x24, 0x2A),
        divider: Color::from_rgb(0x22, 0x22, 0x28),
        focus_outer: Color::from_rgb(0xFF, 0x40, 0x57),
        focus_inner: Color::from_rgb(0x09, 0x09, 0x0A),

        success: Color::from_rgb(0x4A, 0xDE, 0x80),
        success_bg: Color::from_rgb(0x13, 0x2B, 0x1C),
        caution: Color::from_rgb(0xFA, 0xCC, 0x15),
        caution_bg: Color::from_rgb(0x2E, 0x25, 0x0E),
        critical: Color::from_rgb(0xFF, 0x40, 0x57),
        critical_bg: Color::from_rgb(0x3A, 0x12, 0x1B),
    };

    /// Archival Paper & Crimson Ink light palette (`BloodLight`).
    pub const LIGHT: Self = Self {
        ground: Color::from_rgb(0xF4, 0xF3, 0xEE),
        ground_secondary: Color::from_rgb(0xEC, 0xEA, 0xE3),
        surface: Color::from_rgb(0xFF, 0xFF, 0xFF),
        surface_elevated: Color::from_rgb(0xFA, 0xF9, 0xF6),
        ground_alt: Color::from_rgb(0xE3, 0xE0, 0xD7),

        control_fill: Color::from_rgb(0xFF, 0xFF, 0xFF),
        control_fill_hover: Color::from_rgb(0xEC, 0xE9, 0xE1),
        control_fill_pressed: Color::from_rgb(0xE1, 0xDD, 0xD4),
        control_fill_disabled: Color::from_rgb(0xEA, 0xE8, 0xE1),
        input_active: Color::from_rgb(0xFF, 0xFF, 0xFF),
        control_solid: Color::from_rgb(0xFF, 0xFF, 0xFF),
        control_strong: Color::from_rgb(0x9A, 0x95, 0x8A),
        control_strong_disabled: Color::from_rgb(0xCB, 0xC6, 0xBC),
        subtle_hover: Color::from_argb(0x16, 0xC8, 0x19, 0x32),
        subtle_pressed: Color::from_argb(0x24, 0xC8, 0x19, 0x32),

        accent: Color::from_rgb(0xC8, 0x19, 0x32),
        accent_light1: Color::from_rgb(0xDC, 0x1F, 0x3A),
        accent_light2: Color::from_rgb(0xE8, 0x32, 0x4C),
        accent_light3: Color::from_rgb(0xF4, 0x47, 0x5F),
        accent_dark1: Color::from_rgb(0xA4, 0x13, 0x28),
        accent_dark2: Color::from_rgb(0x7F, 0x0E, 0x1F),
        accent_dark3: Color::from_rgb(0x5C, 0x09, 0x16),
        danger: Color::from_rgb(0xDC, 0x1F, 0x3A),
        accent_subtle_bg: Color::from_rgb(0xFC, 0xE8, 0xEC),

        text_primary: Color::from_rgb(0x0E, 0x0E, 0x10),
        text_secondary: Color::from_rgb(0x52, 0x51, 0x4C),
        text_tertiary: Color::from_rgb(0x7A, 0x78, 0x72),
        text_disabled: Color::from_rgb(0xA3, 0xA0, 0x98),
        text_inverse: Color::from_rgb(0xFF, 0xFF, 0xFF),
        text_on_accent: Color::from_rgb(0xFF, 0xFF, 0xFF),
        text_on_accent_secondary: Color::from_argb(0xD8, 0xFF, 0xFF, 0xFF),
        text_on_accent_disabled: Color::from_argb(0x99, 0xFF, 0xFF, 0xFF),
        stamp_foreground: Color::from_rgb(0xFF, 0xFF, 0xFF),

        border_default: Color::from_rgb(0xD2, 0xCE, 0xC4),
        border_secondary: Color::from_rgb(0xB6, 0xB1, 0xA5),
        border_strong: Color::from_rgb(0x88, 0x83, 0x78),
        card_stroke: Color::from_rgb(0xD9, 0xD5, 0xCC),
        divider: Color::from_rgb(0xDF, 0xDC, 0xD4),
        focus_outer: Color::from_rgb(0xC8, 0x19, 0x32),
        focus_inner: Color::from_rgb(0xFF, 0xFF, 0xFF),

        success: Color::from_rgb(0x16, 0x80, 0x3C),
        success_bg: Color::from_rgb(0xDF, 0xF6, 0xE5),
        caution: Color::from_rgb(0x9A, 0x5B, 0x00),
        caution_bg: Color::from_rgb(0xFE, 0xF3, 0xC7),
        critical: Color::from_rgb(0xC8, 0x19, 0x32),
        critical_bg: Color::from_rgb(0xFD, 0xE7, 0xEA),
    };

    /// High-contrast Blood palette (maximum contrast obsidian & vivid crimson).
    pub const HIGH_CONTRAST: Self = Self {
        ground: Color::from_rgb(0x00, 0x00, 0x00),
        ground_secondary: Color::from_rgb(0x00, 0x00, 0x00),
        surface: Color::from_rgb(0x00, 0x00, 0x00),
        surface_elevated: Color::from_rgb(0x0A, 0x0A, 0x0A),
        ground_alt: Color::from_rgb(0x00, 0x00, 0x00),

        control_fill: Color::from_rgb(0x00, 0x00, 0x00),
        control_fill_hover: Color::from_rgb(0x1C, 0x1C, 0x1C),
        control_fill_pressed: Color::from_rgb(0x2E, 0x2E, 0x2E),
        control_fill_disabled: Color::from_rgb(0x00, 0x00, 0x00),
        input_active: Color::from_rgb(0x00, 0x00, 0x00),
        control_solid: Color::from_rgb(0x00, 0x00, 0x00),
        control_strong: Color::from_rgb(0xFF, 0xFF, 0xFF),
        control_strong_disabled: Color::from_rgb(0x76, 0x76, 0x76),
        subtle_hover: Color::from_rgb(0x22, 0x0A, 0x10),
        subtle_pressed: Color::from_rgb(0x3A, 0x0F, 0x1A),

        accent: Color::from_rgb(0xFF, 0x33, 0x52),
        accent_light1: Color::from_rgb(0xFF, 0x52, 0x6B),
        accent_light2: Color::from_rgb(0xFF, 0x70, 0x85),
        accent_light3: Color::from_rgb(0xFF, 0x99, 0xA8),
        accent_dark1: Color::from_rgb(0xDC, 0x1F, 0x3A),
        accent_dark2: Color::from_rgb(0xB8, 0x18, 0x30),
        accent_dark3: Color::from_rgb(0x66, 0x0D, 0x1A),
        danger: Color::from_rgb(0xFF, 0x33, 0x52),
        accent_subtle_bg: Color::from_rgb(0x33, 0x08, 0x10),

        text_primary: Color::from_rgb(0xFF, 0xFF, 0xFF),
        text_secondary: Color::from_rgb(0xE8, 0xE8, 0xE8),
        text_tertiary: Color::from_rgb(0xCC, 0xCC, 0xCC),
        text_disabled: Color::from_rgb(0x76, 0x76, 0x76),
        text_inverse: Color::from_rgb(0x00, 0x00, 0x00),
        text_on_accent: Color::from_rgb(0x00, 0x00, 0x00),
        text_on_accent_secondary: Color::from_rgb(0x00, 0x00, 0x00),
        text_on_accent_disabled: Color::from_rgb(0x76, 0x76, 0x76),
        stamp_foreground: Color::from_rgb(0x00, 0x00, 0x00),

        border_default: Color::from_rgb(0xFF, 0xFF, 0xFF),
        border_secondary: Color::from_rgb(0xFF, 0xFF, 0xFF),
        border_strong: Color::from_rgb(0xFF, 0xFF, 0xFF),
        card_stroke: Color::from_rgb(0xFF, 0xFF, 0xFF),
        divider: Color::from_rgb(0xFF, 0xFF, 0xFF),
        focus_outer: Color::from_rgb(0xFF, 0xFF, 0x00),
        focus_inner: Color::from_rgb(0x00, 0x00, 0x00),

        success: Color::from_rgb(0x3F, 0xF2, 0x3F),
        success_bg: Color::from_rgb(0x00, 0x00, 0x00),
        caution: Color::from_rgb(0xFF, 0xFF, 0x00),
        caution_bg: Color::from_rgb(0x00, 0x00, 0x00),
        critical: Color::from_rgb(0xFF, 0x33, 0x52),
        critical_bg: Color::from_rgb(0x00, 0x00, 0x00),
    };
}
