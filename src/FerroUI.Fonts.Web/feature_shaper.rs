//! The `font-feature-settings` and `font-language-override` descriptors of a face.
//!
//! Features are given to the shaper with each text run, by the properties of the text. What a
//! face declares is added here, in front of them, by a shaper that wraps the active one: it is
//! installed only when a face needs it, so nothing else pays for it. A language override replaces
//! the culture of the run, which every shaper already reads.
//!
//! The `font-size` descriptor is applied here too. A lookup of the font manager has no size, but a
//! run reaches the shaper with its size, and what is drawn follows the typeface of the shaped
//! buffer. So a run in a family with faces for different sizes is shaped in the face for its size,
//! and `ferroui-base` does not change. The line metrics of the run stay those of the face the lookup
//! found.

use ferroui_base::media::text_formatting::{ShapedBuffer, TextShaper, TextShaperOptions};
use ferroui_base::media::{FontFeature, GlyphTypeface, ITextShaperTypeface};
use ferroui_base::platform::ITextShaperImpl;
use ferroui_base::utilities::{Locale, ReadOnlyMemory};
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_fonts_web_core::css::FontFeatureSetting;
use ferroui_fonts_web_core::language::opentype_language_to_bcp47;
use ferroui_fonts_web_core::loading::FontFaceId;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The descriptor's features as the shaper takes them.
pub(crate) fn to_font_features(settings: &[FontFeatureSetting]) -> Rc<Vec<FontFeature>> {
    Rc::new(
        settings
            .iter()
            .map(|setting| FontFeature {
                tag: String::from_utf8_lossy(&setting.tag).into_owned(),
                value: setting.value.min(i32::MAX as u32) as i32,
                ..FontFeature::default()
            })
            .collect(),
    )
}

/// The features of a run: those of the face first, so that those of the text, which have the
/// higher precedence in CSS Fonts 4, section 7.2, win.
pub(crate) fn merged_features(face: &[FontFeature], text: Option<&Rc<Vec<FontFeature>>>) -> Rc<Vec<FontFeature>> {
    let mut merged = Vec::with_capacity(face.len() + text.map_or(0, |text| text.len()));
    merged.extend_from_slice(face);
    if let Some(text) = text {
        merged.extend_from_slice(text);
    }
    Rc::new(merged)
}

/// The culture of a `font-language-override` tag, when the tag is one the table knows.
pub(crate) fn language_of(tag: &str) -> Option<Locale> {
    opentype_language_to_bcp47(tag)?.parse().ok()
}

/// Chooses the face for a run of a size: `None` keeps the one the run has.
pub(crate) type SizeChooser = Rc<dyn Fn(FontFaceId, &Rc<GlyphTypeface>, f64) -> Option<Rc<GlyphTypeface>>>;

/// Told of the text set in an incremental face, and of the features of the run.
#[cfg(feature = "incremental")]
pub(crate) type TextObserver = Rc<dyn Fn(FontFaceId, &[u16], Option<&[FontFeature]>)>;

/// What a face adds to its runs. The typeface is held so that the address used as the key stays
/// that of this face.
struct FaceShaping {
    _typeface: Rc<GlyphTypeface>,
    features: Rc<Vec<FontFeature>>,
    language: Option<Locale>,
    /// The face this typeface is of, when its family has faces for different sizes.
    sized: Option<FontFaceId>,
    #[cfg(feature = "incremental")]
    observed: Option<FontFaceId>,
}

/// A shaper that adds the features and the language of a face to the runs set in it.
pub(crate) struct FontFeatureShaper {
    inner: Rc<dyn ITextShaperImpl>,
    /// By the address of the typeface, which the entry keeps alive.
    faces: RefCell<HashMap<*const GlyphTypeface, FaceShaping>>,
    size_chooser: RefCell<Option<SizeChooser>>,
    #[cfg(feature = "incremental")]
    observer: RefCell<Option<TextObserver>>,
}

impl FontFeatureShaper {
    /// Wraps the active shaper; `None` when there is none.
    pub(crate) fn install() -> Option<Rc<Self>> {
        let inner = FerroLocator::current().get_service::<dyn ITextShaperImpl>()?;
        let shaper = Rc::new(Self {
            inner,
            faces: RefCell::new(HashMap::new()),
            size_chooser: RefCell::new(None),
            #[cfg(feature = "incremental")]
            observer: RefCell::new(None),
        });
        let as_impl: Rc<dyn ITextShaperImpl> = shaper.clone();
        let locator = FerroLocator::current_mutable();
        locator.bind::<dyn ITextShaperImpl>().to_constant(as_impl.clone());
        locator.bind::<TextShaper>().to_constant(Rc::new(TextShaper::new(as_impl)));
        Some(shaper)
    }

    pub(crate) fn set_face(
        &self,
        typeface: &Rc<GlyphTypeface>,
        features: Rc<Vec<FontFeature>>,
        language: Option<Locale>,
    ) {
        let shaping = FaceShaping {
            _typeface: typeface.clone(),
            features,
            language,
            sized: None,
            #[cfg(feature = "incremental")]
            observed: None,
        };
        self.faces.borrow_mut().insert(Rc::as_ptr(typeface), shaping);
    }

    /// Marks a typeface as one of a family with faces for different sizes.
    pub(crate) fn set_sized(&self, typeface: &Rc<GlyphTypeface>, id: FontFaceId) {
        if let Some(entry) = self.faces.borrow_mut().get_mut(&Rc::as_ptr(typeface)) {
            entry.sized = Some(id);
        }
    }

    pub(crate) fn has_size_chooser(&self) -> bool {
        self.size_chooser.borrow().is_some()
    }

    pub(crate) fn set_size_chooser(&self, chooser: SizeChooser) {
        *self.size_chooser.borrow_mut() = Some(chooser);
    }

    /// Whether this shaper holds a reference to a typeface.
    pub(crate) fn contains(&self, typeface: &Rc<GlyphTypeface>) -> bool {
        self.faces.borrow().contains_key(&Rc::as_ptr(typeface))
    }

    /// The options of a run in the face for its size, when that is another face.
    fn for_size(&self, options: &TextShaperOptions) -> Option<TextShaperOptions> {
        let id = self.faces.borrow().get(&Rc::as_ptr(options.glyph_typeface())).and_then(|entry| entry.sized)?;
        let chooser = self.size_chooser.borrow().clone()?;
        let face = chooser(id, options.glyph_typeface(), options.font_rendering_em_size())?;
        if Rc::ptr_eq(&face, options.glyph_typeface()) {
            return None;
        }
        Some(
            TextShaperOptions::with_all(
                face,
                options.font_rendering_em_size(),
                options.bidi_level(),
                options.culture().cloned(),
                options.incremental_tab_width(),
                options.letter_spacing(),
                options.font_features().cloned(),
            )
            .with_concat_flags(options.produce_concat_flags()),
        )
    }

    /// Reports the text of this typeface, which belongs to an incremental face.
    #[cfg(feature = "incremental")]
    pub(crate) fn observe(&self, typeface: &Rc<GlyphTypeface>, id: FontFaceId) {
        if let Some(entry) = self.faces.borrow_mut().get_mut(&Rc::as_ptr(typeface)) {
            entry.observed = Some(id);
        }
    }

    #[cfg(feature = "incremental")]
    pub(crate) fn set_observer(&self, observer: TextObserver) {
        *self.observer.borrow_mut() = Some(observer);
    }

    pub(crate) fn remove(&self, typeface: &Rc<GlyphTypeface>) {
        self.faces.borrow_mut().remove(&Rc::as_ptr(typeface));
    }

    pub(crate) fn clear(&self) {
        self.faces.borrow_mut().clear();
    }
}

impl ITextShaperImpl for FontFeatureShaper {
    fn shape_text(&self, text: &ReadOnlyMemory<u16>, options: &TextShaperOptions) -> Rc<ShapedBuffer> {
        let for_size = self.for_size(options);
        let options = for_size.as_ref().unwrap_or(options);
        #[cfg(feature = "incremental")]
        {
            let key = Rc::as_ptr(options.glyph_typeface());
            let observed = self.faces.borrow().get(&key).and_then(|entry| entry.observed);
            let observer = self.observer.borrow().clone();
            if let (Some(id), Some(observer)) = (observed, observer) {
                observer(id, text.span(), options.font_features().map(|features| features.as_slice()));
            }
        }
        let face = self
            .faces
            .borrow()
            .get(&Rc::as_ptr(options.glyph_typeface()))
            .map(|entry| (entry.features.clone(), entry.language.clone()));
        let Some((features, language)) = face else {
            return self.inner.shape_text(text, options);
        };
        let features = if features.is_empty() {
            options.font_features().cloned()
        } else {
            Some(merged_features(&features, options.font_features()))
        };
        let merged = TextShaperOptions::with_all(
            options.glyph_typeface().clone(),
            options.font_rendering_em_size(),
            options.bidi_level(),
            language.or_else(|| options.culture().cloned()),
            options.incremental_tab_width(),
            options.letter_spacing(),
            features,
        )
        .with_concat_flags(options.produce_concat_flags());
        self.inner.shape_text(text, &merged)
    }

    fn create_typeface(&self, glyph_typeface: &GlyphTypeface) -> Rc<dyn ITextShaperTypeface> {
        self.inner.create_typeface(glyph_typeface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feature(tag: &str, value: i32) -> FontFeature {
        FontFeature { tag: tag.into(), value, ..FontFeature::default() }
    }

    #[test]
    fn the_descriptor_becomes_features_of_the_whole_run() {
        let settings = [FontFeatureSetting { tag: *b"smcp", value: 1 }, FontFeatureSetting { tag: *b"liga", value: 0 }];
        let features = to_font_features(&settings);
        assert_eq!(features[0].tag, "smcp");
        assert_eq!(features[1].value, 0);
        assert_eq!((features[0].start, features[0].end), (FontFeature::default().start, FontFeature::default().end));
    }

    #[test]
    fn the_features_of_the_text_come_last_so_they_win() {
        let face = [feature("liga", 0), feature("smcp", 1)];
        let text = Rc::new(vec![feature("liga", 1)]);
        let merged = merged_features(&face, Some(&text));
        let tags: Vec<(&str, i32)> = merged.iter().map(|feature| (feature.tag.as_str(), feature.value)).collect();
        assert_eq!(tags, [("liga", 0), ("smcp", 1), ("liga", 1)]);
        assert_eq!(merged_features(&face, None).len(), 2);
    }
}
