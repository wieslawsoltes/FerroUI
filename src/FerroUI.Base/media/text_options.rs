use crate::media::{BaselinePixelAlignment, TextHintingMode, TextRenderingMode};
use crate::Visual;

/// Provides options for controlling text rendering and hinting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextOptions {
    /// Gets the text rendering mode.
    pub text_rendering_mode: TextRenderingMode,
    /// Gets the text hinting mode.
    pub text_hinting_mode: TextHintingMode,
    /// Gets a value indicating whether the text baseline should be aligned to
    /// the pixel grid.
    pub baseline_pixel_alignment: BaselinePixelAlignment,
}

impl TextOptions {
    /// Merges this instance with `other`: every unspecified value of `self`
    /// is taken from `other`.
    pub fn merge_with(&self, other: TextOptions) -> TextOptions {
        let mut text_rendering_mode = self.text_rendering_mode;

        if text_rendering_mode == TextRenderingMode::Unspecified {
            text_rendering_mode = other.text_rendering_mode;
        }

        let mut text_hinting_mode = self.text_hinting_mode;

        if text_hinting_mode == TextHintingMode::Unspecified {
            text_hinting_mode = other.text_hinting_mode;
        }

        let mut baseline_pixel_alignment = self.baseline_pixel_alignment;

        if baseline_pixel_alignment == BaselinePixelAlignment::Unspecified {
            baseline_pixel_alignment = other.baseline_pixel_alignment;
        }

        TextOptions { text_rendering_mode, text_hinting_mode, baseline_pixel_alignment }
    }

    /// Gets the text options of a visual.
    pub fn get_text_options(visual: &Visual) -> TextOptions {
        visual.text_options()
    }

    /// Sets the text options of a visual.
    pub fn set_text_options(visual: &Visual, value: TextOptions) {
        visual.set_text_options(value);
    }

    /// Gets the value of the `TextRenderingMode` text option for a visual.
    pub fn get_text_rendering_mode(visual: &Visual) -> TextRenderingMode {
        visual.text_options().text_rendering_mode
    }

    /// Sets the value of the `TextRenderingMode` text option for a visual.
    pub fn set_text_rendering_mode(visual: &Visual, value: TextRenderingMode) {
        visual.set_text_options(TextOptions { text_rendering_mode: value, ..visual.text_options() });
    }

    /// Gets the value of the `TextHintingMode` text option for a visual.
    pub fn get_text_hinting_mode(visual: &Visual) -> TextHintingMode {
        visual.text_options().text_hinting_mode
    }

    /// Sets the value of the `TextHintingMode` text option for a visual.
    pub fn set_text_hinting_mode(visual: &Visual, value: TextHintingMode) {
        visual.set_text_options(TextOptions { text_hinting_mode: value, ..visual.text_options() });
    }

    /// Gets the value of the `BaselinePixelAlignment` text option for a
    /// visual.
    pub fn get_baseline_pixel_alignment(visual: &Visual) -> BaselinePixelAlignment {
        visual.text_options().baseline_pixel_alignment
    }

    /// Sets the value of the `BaselinePixelAlignment` text option for a
    /// visual.
    pub fn set_baseline_pixel_alignment(visual: &Visual, value: BaselinePixelAlignment) {
        visual.set_text_options(TextOptions { baseline_pixel_alignment: value, ..visual.text_options() });
    }

    /// The options text is drawn with under a transform to device pixels whose linear part is
    /// `m11 m12 / m21 m22` (a FerroUI addition, #2217). Hinting fits the outlines of the glyphs to
    /// the pixels of the size they are drawn at, and baseline alignment moves a line onto a row of
    /// pixels. Under a transform that scales by less than one or by a fraction, or that rotates or
    /// skews, those are not the pixels of the text: a zoomed-out line of 10 to 13 px drawn at 3 to 6
    /// device pixels has its stems distorted and its counters closed. There an unspecified hinting
    /// is none and an unspecified baseline is not aligned. Explicit options, and whole scales of one
    /// and more (1x, 2x, 3x), are kept. The backends resolve the options with this before they draw
    /// a glyph run.
    #[inline]
    pub fn for_device_transform(mut self, m11: f64, m12: f64, m21: f64, m22: f64) -> TextOptions {
        let hinting = self.text_hinting_mode == TextHintingMode::Unspecified;
        let baseline = self.baseline_pixel_alignment == BaselinePixelAlignment::Unspecified;
        if (hinting || baseline) && !is_whole_pixel_scale(m11, m12, m21, m22) {
            if hinting {
                self.text_hinting_mode = TextHintingMode::None;
            }
            if baseline {
                self.baseline_pixel_alignment = BaselinePixelAlignment::Unaligned;
            }
        }
        self
    }
}

/// Whether a linear transform maps the pixels of text onto whole device pixels, one or more each:
/// no rotation or skew, and a whole scale of at least one on both axes (a mirror counts as its scale).
fn is_whole_pixel_scale(m11: f64, m12: f64, m21: f64, m22: f64) -> bool {
    // A skew or rotation below this is rounding, as is a scale this close to a whole number.
    const SKEW_TOLERANCE: f64 = 0.001;
    const SCALE_TOLERANCE: f64 = 0.01;
    let whole = |scale: f64| {
        let scale = scale.abs();
        scale >= 1.0 - SCALE_TOLERANCE && (scale - scale.round()).abs() <= SCALE_TOLERANCE
    };
    m12.abs() <= SKEW_TOLERANCE && m21.abs() <= SKEW_TOLERANCE && whole(m11) && whole(m22)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_with_takes_unspecified_values_from_other() {
        let a = TextOptions { text_hinting_mode: TextHintingMode::Light, ..Default::default() };
        let b = TextOptions {
            text_rendering_mode: TextRenderingMode::Antialias,
            text_hinting_mode: TextHintingMode::Strong,
            baseline_pixel_alignment: BaselinePixelAlignment::Aligned,
        };

        let merged = a.merge_with(b);

        assert_eq!(merged.text_rendering_mode, TextRenderingMode::Antialias);
        assert_eq!(merged.text_hinting_mode, TextHintingMode::Light);
        assert_eq!(merged.baseline_pixel_alignment, BaselinePixelAlignment::Aligned);
    }

    /// The options of a run drawn with nothing specified under `m11 m12 / m21 m22`.
    fn unspecified_under(m11: f64, m12: f64, m21: f64, m22: f64) -> (TextHintingMode, BaselinePixelAlignment) {
        let options = TextOptions::default().for_device_transform(m11, m12, m21, m22);
        assert_eq!(
            options.text_rendering_mode,
            TextRenderingMode::Unspecified,
            "the rendering mode is not resolved here"
        );
        (options.text_hinting_mode, options.baseline_pixel_alignment)
    }

    const KEPT: (TextHintingMode, BaselinePixelAlignment) =
        (TextHintingMode::Unspecified, BaselinePixelAlignment::Unspecified);
    const UNHINTED: (TextHintingMode, BaselinePixelAlignment) =
        (TextHintingMode::None, BaselinePixelAlignment::Unaligned);

    #[test]
    fn whole_scales_keep_unspecified_hinting_and_baseline() {
        assert_eq!(unspecified_under(1.0, 0.0, 0.0, 1.0), KEPT, "identity");
        assert_eq!(unspecified_under(2.0, 0.0, 0.0, 2.0), KEPT, "2x");
        assert_eq!(unspecified_under(3.0, 0.0, 0.0, 3.0), KEPT, "3x");
        // A mirror, and a scale a rounding away from a whole one.
        assert_eq!(unspecified_under(-1.0, 0.0, 0.0, 1.0), KEPT, "mirrored");
        assert_eq!(unspecified_under(2.0 + 1e-9, 0.0, 0.0, 2.0 - 1e-9), KEPT, "2x, rounded");
    }

    #[test]
    fn downscaled_fractional_and_rotated_transforms_turn_unspecified_hinting_and_baseline_off() {
        assert_eq!(unspecified_under(0.5, 0.0, 0.0, 0.5), UNHINTED, "0.5x");
        assert_eq!(unspecified_under(0.3, 0.0, 0.0, 0.3), UNHINTED, "a zoomed-out canvas");
        assert_eq!(unspecified_under(1.5, 0.0, 0.0, 1.5), UNHINTED, "1.5x");
        assert_eq!(unspecified_under(2.0, 0.0, 0.0, 1.5), UNHINTED, "one axis fractional");
        let (sin, cos) = 30f64.to_radians().sin_cos();
        assert_eq!(unspecified_under(cos, sin, -sin, cos), UNHINTED, "rotated by 30 degrees");
        assert_eq!(unspecified_under(0.0, 1.0, -1.0, 0.0), UNHINTED, "rotated by 90 degrees");
        assert_eq!(unspecified_under(1.0, 0.0, 0.2, 1.0), UNHINTED, "skewed");
    }

    #[test]
    fn explicit_hinting_and_baseline_are_kept_under_any_transform() {
        let explicit = TextOptions {
            text_rendering_mode: TextRenderingMode::Antialias,
            text_hinting_mode: TextHintingMode::Strong,
            baseline_pixel_alignment: BaselinePixelAlignment::Aligned,
        };
        assert_eq!(explicit.for_device_transform(0.5, 0.0, 0.0, 0.5), explicit);
        assert_eq!(explicit.for_device_transform(0.0, 1.0, -1.0, 0.0), explicit);

        // Each option on its own: only the unspecified one is resolved.
        let light = TextOptions { text_hinting_mode: TextHintingMode::Light, ..TextOptions::default() };
        let resolved = light.for_device_transform(0.5, 0.0, 0.0, 0.5);
        assert_eq!(resolved.text_hinting_mode, TextHintingMode::Light);
        assert_eq!(resolved.baseline_pixel_alignment, BaselinePixelAlignment::Unaligned);
        let aligned =
            TextOptions { baseline_pixel_alignment: BaselinePixelAlignment::Aligned, ..TextOptions::default() };
        let resolved = aligned.for_device_transform(1.5, 0.0, 0.0, 1.5);
        assert_eq!(resolved.text_hinting_mode, TextHintingMode::None);
        assert_eq!(resolved.baseline_pixel_alignment, BaselinePixelAlignment::Aligned);
    }
}
