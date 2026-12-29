use crate::media::{BaselinePixelAlignment, TextHintingMode, TextRenderingMode};

/// Anything that stores [`TextOptions`] (implemented by `Visual` in `ferroui-base`).
pub trait ITextOptionsHost {
    /// Gets the current text options.
    fn text_options(&self) -> TextOptions;

    /// Sets the current text options.
    fn set_text_options(&self, value: TextOptions);
}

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
    pub fn get_text_options<V: ITextOptionsHost + ?Sized>(visual: &V) -> TextOptions {
        visual.text_options()
    }

    /// Sets the text options of a visual.
    pub fn set_text_options<V: ITextOptionsHost + ?Sized>(visual: &V, value: TextOptions) {
        visual.set_text_options(value);
    }

    /// Gets the value of the `TextRenderingMode` text option for a visual.
    pub fn get_text_rendering_mode<V: ITextOptionsHost + ?Sized>(visual: &V) -> TextRenderingMode {
        visual.text_options().text_rendering_mode
    }

    /// Sets the value of the `TextRenderingMode` text option for a visual.
    pub fn set_text_rendering_mode<V: ITextOptionsHost + ?Sized>(visual: &V, value: TextRenderingMode) {
        visual.set_text_options(TextOptions { text_rendering_mode: value, ..visual.text_options() });
    }

    /// Gets the value of the `TextHintingMode` text option for a visual.
    pub fn get_text_hinting_mode<V: ITextOptionsHost + ?Sized>(visual: &V) -> TextHintingMode {
        visual.text_options().text_hinting_mode
    }

    /// Sets the value of the `TextHintingMode` text option for a visual.
    pub fn set_text_hinting_mode<V: ITextOptionsHost + ?Sized>(visual: &V, value: TextHintingMode) {
        visual.set_text_options(TextOptions { text_hinting_mode: value, ..visual.text_options() });
    }

    /// Gets the value of the `BaselinePixelAlignment` text option for a
    /// visual.
    pub fn get_baseline_pixel_alignment<V: ITextOptionsHost + ?Sized>(visual: &V) -> BaselinePixelAlignment {
        visual.text_options().baseline_pixel_alignment
    }

    /// Sets the value of the `BaselinePixelAlignment` text option for a
    /// visual.
    pub fn set_baseline_pixel_alignment<V: ITextOptionsHost + ?Sized>(visual: &V, value: BaselinePixelAlignment) {
        visual.set_text_options(TextOptions { baseline_pixel_alignment: value, ..visual.text_options() });
    }

    /// The options text is drawn with under a transform to device pixels whose linear part is
    /// `m11 m12 / m21 m22` (single precision, as the renderers keep it; a FerroUI addition, #2217). Hinting fits the outlines of the glyphs to
    /// the pixels of the size they are drawn at, and baseline alignment moves a line onto a row of
    /// pixels. Under a transform that scales by less than one on an axis, or that rotates or skews,
    /// that fit is lost: a zoomed-out line of 10 to 13 px drawn at 3 to 6 device pixels has its
    /// stems distorted and its counters closed. There an unspecified hinting is none and an
    /// unspecified baseline is not aligned. Explicit options are kept, and so is every upright
    /// scale of one and more, fractional display scales (125 %, 150 %) included. The backends
    /// resolve the options with this before they draw a glyph run.
    #[inline]
    pub fn for_device_transform(mut self, m11: f32, m12: f32, m21: f32, m22: f32) -> TextOptions {
        // A skew or rotation below this is rounding, as is a scale this close below one.
        const SKEW_TOLERANCE: f32 = 0.001;
        const SCALE_TOLERANCE: f32 = 0.01;
        if m12.abs() > SKEW_TOLERANCE
            || m21.abs() > SKEW_TOLERANCE
            || m11.abs() < 1.0 - SCALE_TOLERANCE
            || m22.abs() < 1.0 - SCALE_TOLERANCE
        {
            if self.text_hinting_mode == TextHintingMode::Unspecified {
                self.text_hinting_mode = TextHintingMode::None;
            }
            if self.baseline_pixel_alignment == BaselinePixelAlignment::Unspecified {
                self.baseline_pixel_alignment = BaselinePixelAlignment::Unaligned;
            }
        }
        self
    }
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

    fn unspecified_under(m11: f32, m12: f32, m21: f32, m22: f32) -> (TextHintingMode, BaselinePixelAlignment) {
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
    fn upright_scales_of_one_and_more_keep_unspecified_hinting_and_baseline() {
        assert_eq!(unspecified_under(1.0, 0.0, 0.0, 1.0), KEPT, "identity");
        assert_eq!(unspecified_under(2.0, 0.0, 0.0, 2.0), KEPT, "2x");
        assert_eq!(unspecified_under(3.0, 0.0, 0.0, 3.0), KEPT, "3x");
        assert_eq!(unspecified_under(1.25, 0.0, 0.0, 1.25), KEPT, "125 %");
        assert_eq!(unspecified_under(1.5, 0.0, 0.0, 1.5), KEPT, "150 %");
        assert_eq!(unspecified_under(2.0, 0.0, 0.0, 1.5), KEPT, "one axis fractional");
        assert_eq!(unspecified_under(-1.0, 0.0, 0.0, 1.0), KEPT, "mirrored");
        assert_eq!(unspecified_under(1.0 - 1e-9, 0.0, 0.0, 1.0 - 1e-9), KEPT, "1x, rounded");
    }

    #[test]
    fn downscaled_rotated_and_skewed_transforms_turn_unspecified_hinting_and_baseline_off() {
        assert_eq!(unspecified_under(0.5, 0.0, 0.0, 0.5), UNHINTED, "0.5x");
        assert_eq!(unspecified_under(0.3, 0.0, 0.0, 0.3), UNHINTED, "a zoomed-out canvas");
        assert_eq!(unspecified_under(1.5, 0.0, 0.0, 0.75), UNHINTED, "one axis below one");
        let (sin, cos) = 30f32.to_radians().sin_cos();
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

        let light = TextOptions { text_hinting_mode: TextHintingMode::Light, ..TextOptions::default() };
        let resolved = light.for_device_transform(0.5, 0.0, 0.0, 0.5);
        assert_eq!(resolved.text_hinting_mode, TextHintingMode::Light);
        assert_eq!(resolved.baseline_pixel_alignment, BaselinePixelAlignment::Unaligned);
        let aligned =
            TextOptions { baseline_pixel_alignment: BaselinePixelAlignment::Aligned, ..TextOptions::default() };
        let resolved = aligned.for_device_transform(0.5, 0.0, 0.0, 0.5);
        assert_eq!(resolved.text_hinting_mode, TextHintingMode::None);
        assert_eq!(resolved.baseline_pixel_alignment, BaselinePixelAlignment::Aligned);
    }
}
