//! The font manager of the backend: the fonts of the system as the catalog of the engine finds
//! them, and faces made of font bytes an application brings.

use crate::font::{CatalogFace, FaceStyle, FontCatalog, FontFace};
use crate::typeface::ProGpuTypeface;
use ferroui_rendering_contracts::media::{FontSimulations, FontStretch, FontStyle, FontWeight, IPlatformTypeface, Typeface};
use ferroui_rendering_contracts::platform::IFontManagerImpl;
use ferroui_rendering_contracts::utilities::{current_ui_locale, Locale};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::io::Read;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

/// The families tried, in this order, as the default family of the system.
const DEFAULT_FAMILIES: [&str; 6] = ["Helvetica", "Arial", "Segoe UI", "DejaVu Sans", "Liberation Sans", "Noto Sans"];

/// Known fast-path OS default font locations checked before waiting on full-disk catalog scans.
#[cfg(target_os = "macos")]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 5] = [
    ("Helvetica", &["/System/Library/Fonts/Helvetica.ttc"]),
    ("SF Pro", &["/System/Library/Fonts/SFNS.ttf"]),
    ("Menlo", &["/System/Library/Fonts/Menlo.ttc"]),
    ("Arial", &["/System/Library/Fonts/Supplemental/Arial.ttf", "/System/Library/Fonts/Supplemental/Arial Bold.ttf"]),
    ("Apple Color Emoji", &["/System/Library/Fonts/Apple Color Emoji.ttc"]),
];

#[cfg(target_os = "ios")]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 5] = [
    ("SF Pro", &["/System/Library/Fonts/CoreUI/SFUI.ttf", "/System/Library/Fonts/Core/SFUI.ttf"]),
    ("Helvetica", &["/System/Library/Fonts/Core/Helvetica.ttc"]),
    ("Helvetica Neue", &["/System/Library/Fonts/Core/HelveticaNeue.ttc"]),
    ("Menlo", &["/System/Library/Fonts/Core/Courier.ttc"]),
    ("Apple Color Emoji", &["/System/Library/Fonts/CoreAddition/AppleColorEmoji-160px.ttc", "/System/Library/Fonts/Core/AppleColorEmoji@2x.ttc"]),
];

#[cfg(target_os = "windows")]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 4] = [
    (
        "Segoe UI",
        &[
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "C:\\Windows\\Fonts\\segoeuib.ttf",
            "C:\\Windows\\Fonts\\segoeuii.ttf",
            "C:\\Windows\\Fonts\\segoeuiz.ttf",
            "C:\\Windows\\Fonts\\segoeuil.ttf",
            "C:\\Windows\\Fonts\\seguisb.ttf",
        ],
    ),
    (
        "Consolas",
        &[
            "C:\\Windows\\Fonts\\consola.ttf",
            "C:\\Windows\\Fonts\\consolab.ttf",
            "C:\\Windows\\Fonts\\consolai.ttf",
            "C:\\Windows\\Fonts\\consolaz.ttf",
        ],
    ),
    (
        "Arial",
        &[
            "C:\\Windows\\Fonts\\arial.ttf",
            "C:\\Windows\\Fonts\\arialbd.ttf",
            "C:\\Windows\\Fonts\\ariali.ttf",
            "C:\\Windows\\Fonts\\arialbi.ttf",
        ],
    ),
    ("Segoe UI Emoji", &["C:\\Windows\\Fonts\\seguiemj.ttf"]),
];

#[cfg(target_os = "android")]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 4] = [
    (
        "Roboto",
        &[
            "/system/fonts/Roboto-Regular.ttf",
            "/system/fonts/Roboto-Bold.ttf",
            "/system/fonts/Roboto-Italic.ttf",
            "/system/fonts/Roboto-BoldItalic.ttf",
            "/system/fonts/RobotoStatic-Regular.ttf",
        ],
    ),
    (
        "sans-serif",
        &[
            "/system/fonts/Roboto-Regular.ttf",
            "/system/fonts/Roboto-Bold.ttf",
            "/system/fonts/Roboto-Italic.ttf",
            "/system/fonts/Roboto-BoldItalic.ttf",
        ],
    ),
    ("Droid Sans Mono", &["/system/fonts/DroidSansMono.ttf", "/system/fonts/RobotoMono-Regular.ttf"]),
    ("Noto Color Emoji", &["/system/fonts/NotoColorEmoji.ttf"]),
];

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 9] = [
    (
        "DejaVu Sans",
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Oblique.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-BoldOblique.ttf",
        ],
    ),
    (
        "DejaVu Sans",
        &[
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Oblique.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-BoldOblique.ttf",
        ],
    ),
    (
        "DejaVu Sans",
        &[
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Oblique.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-BoldOblique.ttf",
        ],
    ),
    (
        "Liberation Sans",
        &[
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Italic.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-BoldItalic.ttf",
        ],
    ),
    (
        "Liberation Sans",
        &[
            "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
            "/usr/share/fonts/liberation-sans/LiberationSans-Bold.ttf",
            "/usr/share/fonts/liberation-sans/LiberationSans-Italic.ttf",
            "/usr/share/fonts/liberation-sans/LiberationSans-BoldItalic.ttf",
        ],
    ),
    (
        "Liberation Sans",
        &[
            "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/liberation/LiberationSans-Italic.ttf",
            "/usr/share/fonts/liberation/LiberationSans-BoldItalic.ttf",
        ],
    ),
    (
        "Noto Sans",
        &[
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Italic.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-BoldItalic.ttf",
        ],
    ),
    (
        "Noto Sans",
        &[
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Italic.ttf",
            "/usr/share/fonts/google-noto/NotoSans-BoldItalic.ttf",
        ],
    ),
    (
        "Noto Sans",
        &[
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/noto/NotoSans-Italic.ttf",
            "/usr/share/fonts/noto/NotoSans-BoldItalic.ttf",
        ],
    ),
];

#[cfg(not(any(target_vendor = "apple", target_os = "windows", unix)))]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 0] = [];

fn fast_default_candidate() -> Option<(&'static str, &'static [&'static str])> {
    static CANDIDATE: OnceLock<Option<(&'static str, &'static [&'static str])>> = OnceLock::new();
    *CANDIDATE.get_or_init(|| {
        FAST_DEFAULT_CANDIDATES
            .iter()
            .copied()
            .find(|(_, paths)| paths.iter().any(|p| std::path::Path::new(p).is_file()))
    })
}

fn fast_candidate_by_name(family_name: &str) -> Option<(&'static str, &'static [&'static str])> {
    FAST_DEFAULT_CANDIDATES
        .iter()
        .copied()
        .find(|(family, _)| family_name.eq_ignore_ascii_case(family))
}

type FastCandidateFaceList = Arc<[Arc<FontFace>]>;
type FastCandidateFaceCache = Mutex<HashMap<&'static str, Option<FastCandidateFaceList>>>;
type PlatformTypeface = Rc<dyn IPlatformTypeface>;
type CharMatchKey = (u32, FaceStyle, String, String);

fn load_fast_candidate_faces(family: &'static str, paths: &'static [&'static str]) -> Option<FastCandidateFaceList> {
    static CACHE: OnceLock<FastCandidateFaceCache> = OnceLock::new();
    let map = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(cached) = map.lock().unwrap_or_else(|e| e.into_inner()).get(family) {
        return cached.clone();
    }
    let mut loaded = Vec::new();
    for path in paths {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let shared: Arc<[u8]> = Arc::from(bytes);
        let max_faces: u32 = if path.ends_with(".ttc") || path.ends_with(".otc") { 16 } else { 1 };
        for index in 0..max_faces {
            match FontFace::from_shared_bytes(shared.clone(), index) {
                Some(face) => loaded.push(face),
                None => break,
            }
        }
    }
    let result: Option<Arc<[Arc<FontFace>]>> = (!loaded.is_empty()).then(|| Arc::from(loaded));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard.entry(family).or_insert_with(|| result.clone()).clone()
}

fn match_fast_default_face(family_name: &str, style: FaceStyle) -> Option<(&'static str, Arc<FontFace>)> {
    let (family, paths) = fast_candidate_by_name(family_name)?;
    let faces = load_fast_candidate_faces(family, paths)?;
    let best = faces
        .iter()
        .min_by_key(|face| {
            let slant_penalty: i32 = if face.italic() == style.italic { 0 } else { 10_000 };
            let weight_diff = (i32::from(face.weight()) - style.weight).abs();
            slant_penalty + weight_diff
        })?
        .clone();
    Some((family, best))
}

/// The font manager over the catalog of the engine.
#[derive(Default)]
pub struct ProGpuFontManager {
    default_family: OnceCell<String>,
    families: OnceCell<Vec<String>>,
    typefaces: RefCell<HashMap<(u32, FaceStyle, bool), PlatformTypeface>>,
    fast_typefaces: RefCell<HashMap<(&'static str, FaceStyle), PlatformTypeface>>,
    family_matches: RefCell<HashMap<(String, FaceStyle), Option<CatalogFace>>>,
    char_matches: RefCell<HashMap<CharMatchKey, Option<CatalogFace>>>,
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
    ///
    /// Does not eagerly spawn a full-disk `FontCatalog::system()` scan at startup so CPU and
    /// disk I/O are not contested during UI build, layout, and first frame (apps using bundled
    /// fonts or fast-path OS default families never need the full catalog scan).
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
                if let Some((family, _)) = fast_default_candidate() {
                    return family.to_string();
                }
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
        let style = face_style(style, weight, stretch);
        if FontCatalog::try_system_if_ready().is_none() {
            if let Some((canonical_family, _)) = fast_candidate_by_name(family_name) {
                if let Some(cached) = self.fast_typefaces.borrow().get(&(canonical_family, style)) {
                    return Some(cached.clone());
                }
                if let Some((family, face)) = match_fast_default_face(family_name, style) {
                    let (_, applied) = face.resolve_style(style);
                    let mut font_simulations = FontSimulations::None;
                    if style.weight >= 600 && face.weight() < 600 && !applied.weight() {
                        font_simulations |= FontSimulations::Bold;
                    }
                    if style.italic && !face.italic() && !applied.slant() {
                        font_simulations |= FontSimulations::Oblique;
                    }
                    let typeface: Rc<dyn IPlatformTypeface> =
                        ProGpuTypeface::new(face, Some(family.to_string()), Some(style), font_simulations);
                    self.fast_typefaces.borrow_mut().insert((family, style), typeface.clone());
                    return Some(typeface);
                }
            }
        }
        let catalog = FontCatalog::system()?;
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
