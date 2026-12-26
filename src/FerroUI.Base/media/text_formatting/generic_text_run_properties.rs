use std::cell::OnceCell;
use std::rc::Rc;

use crate::media::text_formatting::TextRunProperties;
use crate::media::{
    BaselineAlignment, FontFamily, FontFeatureCollection, GlyphTypeface, IBrush, TextDecorationCollection, Typeface,
};
use crate::utilities::Locale;

/// Generic implementation of `TextRunProperties`.
pub struct GenericTextRunProperties {
    typeface: Typeface,
    requested_font_family: Option<FontFamily>,
    font_rendering_em_size: f64,
    font_scale: f64,
    text_decorations: Option<TextDecorationCollection>,
    foreground_brush: Option<Rc<dyn IBrush>>,
    background_brush: Option<Rc<dyn IBrush>>,
    font_features: Option<FontFeatureCollection>,
    baseline_alignment: BaselineAlignment,
    culture_info: Option<Locale>,
    cached_glyph_typeface: OnceCell<Rc<GlyphTypeface>>,
    #[cfg(feature = "language-binding")]
    source_number: i32,
}

impl GenericTextRunProperties {
    // Internal upstream; public so the Skia unit tests reach it.
    pub const DEFAULT_FONT_RENDERING_EM_SIZE: f64 = 12.0;

    /// Creates properties for a typeface with the default em size (12) and
    /// nothing else set.
    pub fn new(typeface: Typeface) -> Self {
        Self::with_font_size(typeface, Self::DEFAULT_FONT_RENDERING_EM_SIZE)
    }

    /// Creates properties for a typeface and em size.
    pub fn with_font_size(typeface: Typeface, font_rendering_em_size: f64) -> Self {
        Self::with_all(typeface, font_rendering_em_size, None, None, None, BaselineAlignment::Baseline, None, None)
    }

    /// Creates properties with every value specified.
    #[allow(clippy::too_many_arguments)]
    pub fn with_all(
        typeface: Typeface,
        font_rendering_em_size: f64,
        text_decorations: Option<TextDecorationCollection>,
        foreground_brush: Option<Rc<dyn IBrush>>,
        background_brush: Option<Rc<dyn IBrush>>,
        baseline_alignment: BaselineAlignment,
        culture_info: Option<Locale>,
        font_features: Option<FontFeatureCollection>,
    ) -> Self {
        Self {
            typeface,
            requested_font_family: None,
            font_rendering_em_size,
            font_scale: 1.0,
            text_decorations,
            foreground_brush,
            background_brush,
            font_features,
            baseline_alignment,
            culture_info,
            cached_glyph_typeface: OnceCell::new(),
            #[cfg(feature = "language-binding")]
            source_number: -1,
        }
    }

    /// The properties with the number a language binding knows them by.
    #[cfg(feature = "language-binding")]
    pub fn with_source_number(mut self, number: i32) -> Self {
        self.source_number = number;
        self
    }

    pub(crate) fn with_font_scale(mut self, scale: f64) -> Self {
        self.font_scale = scale;
        self
    }

    pub(crate) fn with_cached_glyph_typeface(mut self, glyph_typeface: Rc<GlyphTypeface>) -> Self {
        self.cached_glyph_typeface = OnceCell::from(glyph_typeface);
        self
    }

    /// The properties as those made from others: fallback changes the glyph typeface while retaining the source family.
    pub(crate) fn made_from(mut self, source: &dyn TextRunProperties) -> Self {
        self.requested_font_family = Some(source.requested_font_family().clone());
        #[cfg(feature = "language-binding")]
        {
            self.source_number = source.source_number();
        }
        self
    }
}

impl TextRunProperties for GenericTextRunProperties {
    fn typeface(&self) -> &Typeface {
        &self.typeface
    }

    fn requested_font_family(&self) -> &FontFamily {
        self.requested_font_family.as_ref().unwrap_or_else(|| self.typeface.font_family())
    }

    fn font_rendering_em_size(&self) -> f64 {
        self.font_rendering_em_size
    }

    fn font_scale(&self) -> f64 {
        self.font_scale
    }

    fn text_decorations(&self) -> Option<&TextDecorationCollection> {
        self.text_decorations.as_ref()
    }

    fn foreground_brush(&self) -> Option<&Rc<dyn IBrush>> {
        self.foreground_brush.as_ref()
    }

    fn background_brush(&self) -> Option<&Rc<dyn IBrush>> {
        self.background_brush.as_ref()
    }

    fn font_features(&self) -> Option<&FontFeatureCollection> {
        self.font_features.as_ref()
    }

    fn baseline_alignment(&self) -> BaselineAlignment {
        self.baseline_alignment
    }

    fn culture_info(&self) -> Option<&Locale> {
        self.culture_info.as_ref()
    }

    #[cfg(feature = "language-binding")]
    fn source_number(&self) -> i32 {
        self.source_number
    }

    fn cached_glyph_typeface(&self) -> Rc<GlyphTypeface> {
        // A variable font with an optical size axis is at the optical size of the text (#859).
        self.cached_glyph_typeface
            .get_or_init(|| {
                crate::media::glyph_typeface_optical_size::glyph_typeface_for_text(
                    self.typeface.glyph_typeface(),
                    self.typeface.font_family(),
                    self.requested_font_family(),
                    self.effective_font_rendering_em_size(),
                )
            })
            .clone()
    }
}
