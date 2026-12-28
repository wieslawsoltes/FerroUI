//! 10-foot TV safe-area insets ([`ConsoleInsetsManager`]) and automated Xbox Accessibility
//! Guidelines (XAG) WCAG 2.1 contrast & text-size auditors.

use ferroui_base::media::Color;
use ferroui_base::reactive::IDisposable;
use ferroui_base::Thickness;
use ferroui_controls::platform::{IInsetsManager, InsetsManagerBase, SafeAreaChangedArgs};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::rc::Rc;

/// Standard console TV overscan safe-area presets (Xbox XR / broadcast safe zones).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum ConsoleSafeAreaPreset {
    /// 90% Title-Safe (5% margin on every edge — Xbox XR recommended default for HUD text).
    #[default]
    TitleSafe90,
    /// 95% Action-Safe (2.5% margin on every edge — edge-aligned visual chrome).
    ActionSafe95,
    /// Handheld 7–8" 1080p/800p panel (1.5% edge breathing margin, no TV overscan).
    HandheldCompact,
    /// User-calibrated per-edge overscan fraction clamped to `[0.0, 0.15]`.
    CustomOverscanFraction(f64),
}

impl ConsoleSafeAreaPreset {
    /// Returns the single-side overscan inset fraction in `[0.0, 0.15]`.
    pub fn edge_fraction(self) -> f64 {
        match self {
            Self::TitleSafe90 => 0.05,
            Self::ActionSafe95 => 0.025,
            Self::HandheldCompact => 0.015,
            Self::CustomOverscanFraction(f) => {
                if f.is_finite() { f.clamp(0.0, 0.15) } else { 0.05 }
            }
        }
    }

    /// Computes exact pixel/DIP safe-area [`Thickness`] for a viewport of `(width, height)`.
    pub fn compute_insets(self, viewport_width: f64, viewport_height: f64) -> Thickness {
        let w = if viewport_width.is_finite() { viewport_width.max(0.0) } else { 0.0 };
        let h = if viewport_height.is_finite() { viewport_height.max(0.0) } else { 0.0 };
        let frac = self.edge_fraction();
        let dx = (w * frac).round();
        let dy = (h * frac).round();
        Thickness::new(dx, dy, dx, dy)
    }
}

/// 10-foot TV safe-area insets manager implementing [`IInsetsManager`] for `FerroUI.Controls`.
pub struct ConsoleInsetsManager {
    base: InsetsManagerBase,
    preset: Cell<ConsoleSafeAreaPreset>,
    viewport_width: Cell<f64>,
    viewport_height: Cell<f64>,
}

impl ConsoleInsetsManager {
    pub fn new(preset: ConsoleSafeAreaPreset, viewport_width: f64, viewport_height: f64) -> Self {
        let base = InsetsManagerBase::new();
        let insets = preset.compute_insets(viewport_width, viewport_height);
        base.set_safe_area_padding(insets);
        Self {
            base,
            preset: Cell::new(preset),
            viewport_width: Cell::new(viewport_width.max(0.0)),
            viewport_height: Cell::new(viewport_height.max(0.0)),
        }
    }

    pub fn preset(&self) -> ConsoleSafeAreaPreset {
        self.preset.get()
    }

    /// Updates the safe-area preset / user overscan calibration and notifies subscribed `TopLevel`s.
    pub fn set_preset(&self, preset: ConsoleSafeAreaPreset) {
        self.preset.set(preset);
        self.recompute_and_notify();
    }

    /// Updates display viewport dimensions (e.g. 1080p ↔ 4K switch) and refreshes safe-area insets.
    pub fn set_viewport_size(&self, width: f64, height: f64) {
        self.viewport_width.set(if width.is_finite() { width.max(0.0) } else { 0.0 });
        self.viewport_height.set(if height.is_finite() { height.max(0.0) } else { 0.0 });
        self.recompute_and_notify();
    }

    fn recompute_and_notify(&self) {
        let insets = self
            .preset
            .get()
            .compute_insets(self.viewport_width.get(), self.viewport_height.get());
        self.base.set_safe_area_padding(insets);
        self.base.on_safe_area_changed(SafeAreaChangedArgs::new(insets));
    }
}

impl IInsetsManager for ConsoleInsetsManager {
    fn is_system_bar_visible(&self) -> Option<bool> {
        self.base.is_system_bar_visible()
    }

    fn set_is_system_bar_visible(&self, value: Option<bool>) {
        self.base.set_is_system_bar_visible(value);
    }

    fn display_edge_to_edge_preference(&self) -> bool {
        self.base.display_edge_to_edge_preference()
    }

    fn set_display_edge_to_edge_preference(&self, value: bool) {
        self.base.set_display_edge_to_edge_preference(value);
    }

    fn displays_edge_to_edge(&self) -> bool {
        self.base.displays_edge_to_edge()
    }

    fn safe_area_padding(&self) -> Thickness {
        self.base.safe_area_padding()
    }

    fn system_bar_color(&self) -> Option<Color> {
        self.base.system_bar_color()
    }

    fn set_system_bar_color(&self, value: Option<Color>) {
        self.base.set_system_bar_color(value);
    }

    fn safe_area_changed(&self, handler: Rc<dyn Fn(&SafeAreaChangedArgs)>) -> Rc<dyn IDisposable> {
        self.base.safe_area_changed(handler)
    }
}

/// Computes WCAG 2.1 relative luminance in `[0.0, 1.0]` for an sRGB [`Color`].
pub fn relative_luminance(color: Color) -> f64 {
    fn channel(c: u8) -> f64 {
        let s = c as f64 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

/// Result of an automated XAG WCAG 2.1 contrast audit (`>= 4.5:1` AA normal / `>= 3.0:1` large).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct XagContrastReport {
    pub contrast_ratio: f64,
    pub passes_aa_normal: bool,
    pub passes_aa_large: bool,
    pub passes_aaa: bool,
}

/// Audits foreground/background color pair against Xbox Accessibility Guidelines (XAG 102).
pub fn audit_xag_contrast(foreground: Color, background: Color) -> XagContrastReport {
    let l1 = relative_luminance(foreground);
    let l2 = relative_luminance(background);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    let ratio = (hi + 0.05) / (lo + 0.05);
    XagContrastReport {
        contrast_ratio: ratio,
        passes_aa_normal: ratio >= 4.5,
        passes_aa_large: ratio >= 3.0,
        passes_aaa: ratio >= 7.0,
    }
}

/// Result of an automated XAG 10-foot text legibility audit (`>= 28 px @ 1080p` / `>= 56 px @ 4K`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct XagTextSizeReport {
    pub font_size_px: f64,
    pub required_min_px: f64,
    pub passes_xag_10foot: bool,
}

/// Audits physical font size against XAG 101 10-foot minimum (`28 px` at `1080p`, scaled by display height).
pub fn audit_xag_text_size(font_size_px: f64, viewport_height_px: f64) -> XagTextSizeReport {
    let vh = if viewport_height_px.is_finite() {
        viewport_height_px.max(480.0)
    } else {
        1080.0
    };
    let required = (28.0 * (vh / 1080.0)).max(18.0);
    let actual = if font_size_px.is_finite() { font_size_px.max(0.0) } else { 0.0 };
    XagTextSizeReport {
        font_size_px: actual,
        required_min_px: required,
        passes_xag_10foot: actual + 1e-6 >= required,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_safe_90_and_overscan_calibration_compute_exact_insets() {
        let mgr = ConsoleInsetsManager::new(ConsoleSafeAreaPreset::TitleSafe90, 1920.0, 1080.0);
        let pad = mgr.safe_area_padding();
        assert_eq!(pad, Thickness::new(96.0, 54.0, 96.0, 54.0));

        mgr.set_viewport_size(3840.0, 2160.0);
        assert_eq!(mgr.safe_area_padding(), Thickness::new(192.0, 108.0, 192.0, 108.0));

        mgr.set_preset(ConsoleSafeAreaPreset::CustomOverscanFraction(0.50));
        assert_eq!(mgr.preset().edge_fraction(), 0.15);
    }

    #[test]
    fn xag_contrast_and_10foot_text_auditors_enforce_thresholds() {
        let white_on_dark = audit_xag_contrast(Color::from_rgb(245, 245, 248), Color::from_rgb(16, 18, 22));
        assert!(white_on_dark.passes_aa_normal);
        assert!(white_on_dark.passes_aaa);
        assert!(white_on_dark.contrast_ratio > 14.0);

        let low_contrast = audit_xag_contrast(Color::from_rgb(110, 110, 110), Color::from_rgb(90, 90, 90));
        assert!(!low_contrast.passes_aa_normal);

        assert!(audit_xag_text_size(28.0, 1080.0).passes_xag_10foot);
        assert!(!audit_xag_text_size(20.0, 1080.0).passes_xag_10foot);
        assert!(audit_xag_text_size(56.0, 2160.0).passes_xag_10foot);
        assert!(!audit_xag_text_size(40.0, 2160.0).passes_xag_10foot);
    }
}
