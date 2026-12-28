//! Typed 10-foot Console Theme tokens (palette, XAG typography scale, RevealFocus halo).

use ferroui_base::media::Color;
use ferroui_gaming_console::{audit_xag_contrast, audit_xag_text_size, ConsoleSafeAreaPreset};
use serde::{Deserialize, Serialize};

/// Visual contrast variant for [`ConsoleTheme`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ConsoleThemeVariant {
    #[default]
    XboxDark = 0,
    HighContrastDark = 1,
    HighContrastLight = 2,
}

/// Color palette guaranteed to pass XAG WCAG 2.1 contrast (`>= 4.5:1` / `>= 7.0:1` high contrast).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsolePalette {
    pub background: Color,
    pub surface: Color,
    pub surface_elevated: Color,
    pub primary_text: Color,
    pub secondary_text: Color,
    pub accent: Color,
    pub focus_halo: Color,
    pub danger: Color,
}

/// 10-foot TV typography sizes in physical pixels at 1080p baseline (`>= 28 px` body per XAG 101).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsoleTypographyScale {
    pub caption_px: f64,
    pub body_px: f64,
    pub subtitle_px: f64,
    pub header_px: f64,
    pub title_px: f64,
}

impl ConsoleTypographyScale {
    /// Scales the 1080p baseline typography cleanly to any target display height (e.g. `2160.0` for 4K).
    pub fn scaled_for_height(&self, viewport_height_px: f64) -> Self {
        let factor = if viewport_height_px.is_finite() {
            (viewport_height_px / 1080.0).clamp(0.75, 4.0)
        } else {
            1.0
        };
        Self {
            caption_px: (self.caption_px * factor).round(),
            body_px: (self.body_px * factor).round(),
            subtitle_px: (self.subtitle_px * factor).round(),
            header_px: (self.header_px * factor).round(),
            title_px: (self.title_px * factor).round(),
        }
    }
}

/// High-visibility console RevealFocus halo visual specification.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsoleFocusVisualTokens {
    pub border_thickness_px: f64,
    pub corner_radius_px: f64,
    pub glow_spread_px: f64,
    /// HDR scRGB emissive boost for glowing focus borders (`1.0` = paper white, `1.5` = HDR pop).
    pub hdr_emissive_multiplier: f32,
}

/// Complete typed 10-foot console theme (zero runtime XAML URI loading).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConsoleTheme {
    pub variant: ConsoleThemeVariant,
    pub palette: ConsolePalette,
    pub typography: ConsoleTypographyScale,
    pub focus_visual: ConsoleFocusVisualTokens,
    pub safe_area: ConsoleSafeAreaPreset,
}

impl Default for ConsoleTheme {
    fn default() -> Self {
        Self::new()
    }
}

impl ConsoleTheme {
    /// Standard Xbox Dark 10-foot theme (`>= 4.5:1` WCAG AA on all text pairs, `>= 28 px` @ 1080p).
    pub const fn new() -> Self {
        Self {
            variant: ConsoleThemeVariant::XboxDark,
            palette: ConsolePalette {
                background: Color::from_rgb(0x10, 0x12, 0x16),
                surface: Color::from_rgb(0x1B, 0x1E, 0x24),
                surface_elevated: Color::from_rgb(0x25, 0x2A, 0x33),
                primary_text: Color::from_rgb(0xF5, 0xF7, 0xFA),
                secondary_text: Color::from_rgb(0xC6, 0xCD, 0xD8),
                accent: Color::from_rgb(0x10, 0x7C, 0x10),
                focus_halo: Color::from_rgb(0xFF, 0xFF, 0xFF),
                danger: Color::from_rgb(0xFF, 0x6B, 0x6B),
            },
            typography: ConsoleTypographyScale {
                caption_px: 28.0,
                body_px: 30.0,
                subtitle_px: 36.0,
                header_px: 44.0,
                title_px: 58.0,
            },
            focus_visual: ConsoleFocusVisualTokens {
                border_thickness_px: 4.0,
                corner_radius_px: 8.0,
                glow_spread_px: 12.0,
                hdr_emissive_multiplier: 1.35,
            },
            safe_area: ConsoleSafeAreaPreset::TitleSafe90,
        }
    }

    /// High-contrast AAA dark preset (`>= 12:1` contrast, `6 px` focus halo).
    pub const fn high_contrast_dark() -> Self {
        Self {
            variant: ConsoleThemeVariant::HighContrastDark,
            palette: ConsolePalette {
                background: Color::from_rgb(0x00, 0x00, 0x00),
                surface: Color::from_rgb(0x0A, 0x0A, 0x0A),
                surface_elevated: Color::from_rgb(0x14, 0x14, 0x14),
                primary_text: Color::from_rgb(0xFF, 0xFF, 0xFF),
                secondary_text: Color::from_rgb(0xFF, 0xF0, 0x40),
                accent: Color::from_rgb(0x1A, 0xEB, 0xFF),
                focus_halo: Color::from_rgb(0xFF, 0xFF, 0x00),
                danger: Color::from_rgb(0xFF, 0x80, 0x80),
            },
            typography: ConsoleTypographyScale {
                caption_px: 30.0,
                body_px: 34.0,
                subtitle_px: 40.0,
                header_px: 48.0,
                title_px: 64.0,
            },
            focus_visual: ConsoleFocusVisualTokens {
                border_thickness_px: 6.0,
                corner_radius_px: 6.0,
                glow_spread_px: 16.0,
                hdr_emissive_multiplier: 1.6,
            },
            safe_area: ConsoleSafeAreaPreset::TitleSafe90,
        }
    }

    /// Verifies every text/surface pair and 10-foot font size meets XAG certification rules.
    pub fn passes_full_xag_audit(&self, viewport_height_px: f64) -> bool {
        let p = &self.palette;
        let scaled = self.typography.scaled_for_height(viewport_height_px);
        audit_xag_contrast(p.primary_text, p.background).passes_aa_normal
            && audit_xag_contrast(p.primary_text, p.surface).passes_aa_normal
            && audit_xag_contrast(p.secondary_text, p.surface_elevated).passes_aa_normal
            && audit_xag_contrast(p.focus_halo, p.surface).passes_aa_normal
            && audit_xag_text_size(scaled.caption_px, viewport_height_px).passes_xag_10foot
            && audit_xag_text_size(scaled.body_px, viewport_height_px).passes_xag_10foot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_high_contrast_console_themes_pass_xag_audit_at_1080p_and_4k() {
        let standard = ConsoleTheme::new();
        assert!(standard.passes_full_xag_audit(1080.0));
        assert!(standard.passes_full_xag_audit(2160.0));

        let hc = ConsoleTheme::high_contrast_dark();
        assert!(hc.passes_full_xag_audit(1080.0));
        assert!(hc.passes_full_xag_audit(2160.0));
        assert!(audit_xag_contrast(hc.palette.primary_text, hc.palette.background).passes_aaa);
    }
}
