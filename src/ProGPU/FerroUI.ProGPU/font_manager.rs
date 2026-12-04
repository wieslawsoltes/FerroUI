//! The font manager of the backend: the fonts of the system as the catalog of the engine finds
//! them, and faces made of font bytes an application brings.

use crate::font::{CatalogFace, FaceStyle, FontCatalog, FontFace};
use crate::typeface::ProGpuTypeface;
use ferroui_base::media::{FontSimulations, FontStretch, FontStyle, FontWeight, IPlatformTypeface, Typeface};
use ferroui_base::platform::IFontManagerImpl;
use ferroui_base::utilities::{current_ui_locale, Locale};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::io::Read;
use std::rc::Rc;

/// The families tried, in this order, as the default family of the system.
const DEFAULT_FAMILIES: [&str; 6] = ["Helvetica", "Arial", "Segoe UI", "DejaVu Sans", "Liberation Sans", "Noto Sans"];

/// The font manager over the catalog of the engine.
#[derive(Default)]
pub struct ProGpuFontManager {
    default_family: OnceCell<String>,
    families: OnceCell<Vec<String>>,
    typefaces: RefCell<HashMap<(u32, FaceStyle, bool), Rc<dyn IPlatformTypeface>>>,
    family_matches: RefCell<HashMap<(String, FaceStyle), Option<CatalogFace>>>,
    char_matches: RefCell<HashMap<(u32, FaceStyle, String, String), Option<CatalogFace>>>,
}

fn face_style(style: FontStyle, weight: FontWeight, stretch: FontStretch) -> FaceStyle {
    FaceStyle { weight: weight.0.clamp(1, 1000), width: stretch as i32, italic: style != FontStyle::Normal }
}

/// Returns the BCP-47 language tag only when ProGPU's fallback preference table branches on it
/// (`ar`, `ja`, `ko`, `zh`). Passing an empty tag for other locales (`en-US`, etc.) lets
/// `system_font_catalog::try_match_character` use its internal character cache instead of scanning
/// every system font face on disk.
fn fallback_language_tag(culture: &Locale) -> String {
    if *culture == Locale::UNKNOWN {
        return String::new();
    }
    match culture.id.language.as_str() {
        "ar" | "ja" | "ko" | "zh" => culture.to_string(),
        _ => String::new(),
    }
}

impl ProGpuFontManager {
    /// The font manager of the system fonts.
    pub fn new() -> Self {
        Self::default()
    }

    fn catalog_faces(catalog: &FontCatalog) -> impl Iterator<Item = CatalogFace> + '_ {
        (0..catalog.face_count()).filter_map(|index| catalog.face(index))
    }

    /// The typeface of a face of the catalog at `style`, with the simulations of what the face
    /// cannot give, cached per `(catalog_index, style, simulate)`.
    fn typeface_of(&self, catalog: &FontCatalog, entry: &CatalogFace, style: FaceStyle, simulate: bool) -> Option<Rc<dyn IPlatformTypeface>> {
        let key = (entry.index, style, simulate);
        if let Some(cached) = self.typefaces.borrow().get(&key) {
            return Some(cached.clone());
        }
        let face = catalog.load(entry.index)?;
        let (_, applied) = face.resolve_style(style);
        let mut font_simulations = FontSimulations::None;
        if simulate {
            if style.weight >= 600 && face.weight() < 600 && !applied.weight() {
                font_simulations |= FontSimulations::Bold;
            }
            if style.italic && !face.italic() && !applied.slant() {
                font_simulations |= FontSimulations::Oblique;
            }
        }
        let typeface: Rc<dyn IPlatformTypeface> = ProGpuTypeface::new(face, Some(entry.family.clone()), Some(style), font_simulations);
        self.typefaces.borrow_mut().insert(key, typeface.clone());
        Some(typeface)
    }
}

impl IFontManagerImpl for ProGpuFontManager {
    fn get_default_font_family_name(&self) -> String {
        self.default_family
            .get_or_init(|| {
                let Some(catalog) = FontCatalog::system() else {
                    return String::new();
                };
                let regular = FaceStyle { weight: 400, width: 5, italic: false };
                DEFAULT_FAMILIES
                    .iter()
                    .find_map(|family| catalog.match_family(family, regular))
                    .or_else(|| catalog.face(0))
                    .map(|face| face.family)
                    .unwrap_or_default()
            })
            .clone()
    }

    fn get_installed_font_family_names(&self, _check_for_updates: bool) -> Vec<String> {
        // The catalog is discovered once for the process: fonts installed after are not seen.
        self.families
            .get_or_init(|| {
                let Some(catalog) = FontCatalog::system() else {
                    return Vec::new();
                };
                let mut families: Vec<String> = Self::catalog_faces(catalog).map(|face| face.family).filter(|family| !family.is_empty()).collect();
                families.sort();
                families.dedup();
                families
            })
            .clone()
    }

    fn try_match_character(
        &self,
        codepoint: i32,
        font_style: FontStyle,
        font_weight: FontWeight,
        font_stretch: FontStretch,
        family_name: Option<&str>,
        culture: Option<&Locale>,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let catalog = FontCatalog::system()?;
        let code_point = u32::try_from(codepoint).ok()?;
        let current_culture;
        let culture = match culture {
            Some(culture) => culture,
            None => {
                current_culture = current_ui_locale();
                &current_culture
            }
        };
        let language = fallback_language_tag(culture);
        let family = family_name.unwrap_or("");
        let style = face_style(font_style, font_weight, font_stretch);
        let key = (code_point, style, family.to_ascii_lowercase(), language.clone());
        let cached = self.char_matches.borrow().get(&key).cloned();
        let entry = match cached {
            Some(entry) => entry?,
            None => {
                let matched = catalog.match_character(family, style, &language, code_point);
                self.char_matches.borrow_mut().insert(key, matched.clone());
                matched?
            }
        };
        self.typeface_of(catalog, &entry, style, false)
    }

    fn try_create_glyph_typeface(&self, family_name: &str, style: FontStyle, weight: FontWeight, stretch: FontStretch) -> Option<Rc<dyn IPlatformTypeface>> {
        let catalog = FontCatalog::system()?;
        let style = face_style(style, weight, stretch);
        let key = (family_name.to_ascii_lowercase(), style);
        let cached = self.family_matches.borrow().get(&key).cloned();
        let entry = match cached {
            Some(entry) => entry?,
            None => {
                let matched = catalog.match_family(family_name, style);
                self.family_matches.borrow_mut().insert(key, matched.clone());
                matched?
            }
        };
        self.typeface_of(catalog, &entry, style, true)
    }

    fn try_create_glyph_typeface_from_stream(&self, stream: &mut dyn Read, font_simulations: FontSimulations) -> Option<Rc<dyn IPlatformTypeface>> {
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).ok()?;
        let face = FontFace::from_bytes(&bytes, 0)?;
        Some(ProGpuTypeface::new(face, None, None, font_simulations))
    }

    fn try_get_family_typefaces(&self, family_name: &str) -> Option<Vec<Typeface>> {
        let catalog = FontCatalog::system()?;
        let typefaces: Vec<Typeface> = Self::catalog_faces(catalog)
            .filter(|face| face.family.eq_ignore_ascii_case(family_name))
            .map(|face| {
                Typeface::from_name_with_style(
                    family_name,
                    if face.italic { FontStyle::Italic } else { FontStyle::Normal },
                    FontWeight(i32::from(face.weight)),
                    FontStretch::from_i32(i32::from(face.width)).unwrap_or(FontStretch::Normal),
                )
            })
            .collect();
        (!typefaces.is_empty()).then_some(typefaces)
    }
}
