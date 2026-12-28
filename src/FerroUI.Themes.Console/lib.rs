//! 10-Foot Console & TV Theme Preset for FerroUI (Issue #1731, Epic E8.1).
//!
//! Typed, zero-runtime-URI-load theme preset enforcing Xbox Accessibility Guidelines (XAG):
//! - Minimum 10-foot typography (`>= 28 px` body @ 1080p, `>= 56 px` @ 4K).
//! - Audited `>= 4.5:1` WCAG AA (and `>= 7.0:1` High Contrast AAA) foreground/background ratios.
//! - High-visibility animated RevealFocus console halo parameters.

pub mod console_theme;

pub use console_theme::{
    ConsoleFocusVisualTokens, ConsolePalette, ConsoleTheme, ConsoleThemeVariant,
    ConsoleTypographyScale,
};
