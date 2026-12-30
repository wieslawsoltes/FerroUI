use crate::helpers::script_tag::script_tag;
use crate::vello_typeface::VelloTypeface;
use ferroui_rendering_contracts::media::text_formatting::unicode::{Codepoint, Script};
use ferroui_rendering_contracts::media::{FontSimulations, FontStretch, FontStyle, FontWeight, IPlatformTypeface, Typeface};
use ferroui_rendering_contracts::platform::IFontManagerImpl;
use ferroui_rendering_contracts::utilities::{current_ui_locale, Locale};
use fontique::{
    Collection, CollectionOptions, FallbackKey, FamilyId, FamilyInfo, FontInfo, GenericFamily, Language, SourceCache,
    SourceCacheOptions,
};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::io::Read;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

/// Known fast-path OS font locations checked before scanning every installed font with
/// `fontique::Collection::new(system_fonts: true)` (which takes 50-250 ms at startup).
#[cfg(target_os = "macos")]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 4] = [
    ("Helvetica", &["/System/Library/Fonts/Helvetica.ttc"]),
    ("SF Pro", &["/System/Library/Fonts/SFNS.ttf"]),
    ("Menlo", &["/System/Library/Fonts/Menlo.ttc"]),
    (
        "Arial",
        &[
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            "/System/Library/Fonts/Supplemental/Arial Italic.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold Italic.ttf",
        ],
    ),
];
#[cfg(target_os = "ios")]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 4] = [
    ("Helvetica", &["/System/Library/Fonts/Core/Helvetica.ttc", "/System/Library/Fonts/Helvetica.ttc"]),
    (
        ".AppleSystemUIFont",
        &["/System/Library/Fonts/CoreUI/SFUI.ttf", "/System/Library/Fonts/SFNS.ttf"],
    ),
    ("Menlo", &["/System/Library/Fonts/Core/Menlo.ttc", "/System/Library/Fonts/Menlo.ttc"]),
    ("Arial", &["/System/Library/Fonts/Core/Arial.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf"]),
];
#[cfg(target_os = "windows")]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 3] = [
    (
        "Segoe UI",
        &[
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "C:\\Windows\\Fonts\\segoeuib.ttf",
            "C:\\Windows\\Fonts\\segoeuii.ttf",
            "C:\\Windows\\Fonts\\segoeuiz.ttf",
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
];
#[cfg(target_os = "android")]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 3] = [
    (
        "Roboto",
        &[
            "/system/fonts/Roboto-Regular.ttf",
            "/system/fonts/Roboto-Bold.ttf",
            "/system/fonts/Roboto-Italic.ttf",
            "/system/fonts/Roboto-Medium.ttf",
        ],
    ),
    (
        "sans-serif",
        &[
            "/system/fonts/Roboto-Regular.ttf",
            "/system/fonts/Roboto-Bold.ttf",
            "/system/fonts/Roboto-Italic.ttf",
        ],
    ),
    ("Droid Sans Mono", &["/system/fonts/DroidSansMono.ttf"]),
];
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 3] = [
    (
        "DejaVu Sans",
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Oblique.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-BoldOblique.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Oblique.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-BoldOblique.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Oblique.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-BoldOblique.ttf",
            "/usr/share/fonts/truetype/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/DejaVuSans-Oblique.ttf",
            "/usr/share/fonts/truetype/DejaVuSans-BoldOblique.ttf",
        ],
    ),
    (
        "Liberation Sans",
        &[
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Italic.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-BoldItalic.ttf",
            "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
            "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Bold.ttf",
            "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Italic.ttf",
            "/usr/share/fonts/liberation-sans-fonts/LiberationSans-BoldItalic.ttf",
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
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Italic.ttf",
            "/usr/share/fonts/google-noto/NotoSans-BoldItalic.ttf",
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

struct FastFaceEntry {
    blob: fontique::Blob<u8>,
    index: u32,
    weight: i32,
    italic: bool,
}

fn load_fast_candidate_entries(family: &'static str, paths: &'static [&'static str]) -> Option<Arc<[FastFaceEntry]>> {
    static CACHE: OnceLock<Mutex<HashMap<&'static str, Option<Arc<[FastFaceEntry]>>>>> = OnceLock::new();
    let map = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(cached) = map.lock().unwrap_or_else(|e| e.into_inner()).get(family) {
        return cached.clone();
    }
    let mut loaded = Vec::new();
    for path in paths {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let blob = fontique::Blob::new(Arc::new(bytes));
        let max_faces: u32 = if path.ends_with(".ttc") || path.ends_with(".otc") { 16 } else { 1 };
        for index in 0..max_faces {
            let Some(tf) = VelloTypeface::new(blob.clone(), index, FontSimulations::None, &[]) else {
                break;
            };
            loaded.push(FastFaceEntry {
                blob: blob.clone(),
                index,
                weight: tf.weight().0,
                italic: tf.style() != FontStyle::Normal,
            });
        }
    }
    let result: Option<Arc<[FastFaceEntry]>> = (!loaded.is_empty()).then(|| Arc::from(loaded));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard.entry(family).or_insert_with(|| result.clone()).clone()
}

/// The fonts of the system as they were last enumerated, for every font
/// manager of the process: enumerating them reads every font file of the
/// system, and a font manager is created for every application (and for
/// every test). A font manager works on a copy, which shares the families
/// and reads the data of a font when it is first asked for.
static ENUMERATED: Mutex<Option<Collection>> = Mutex::new(None);

/// The enumerated fonts of the system; `refresh` enumerates them again.
fn enumerated_collection(refresh: bool) -> Collection {
    let mut enumerated = ENUMERATED.lock().unwrap_or_else(|e| e.into_inner());

    if refresh {
        *enumerated = None;
    }

    enumerated
        .get_or_insert_with(|| Collection::new(CollectionOptions { shared: false, system_fonts: true }))
        .clone()
}
/// The families a character is looked for in before every installed family
/// is searched: the fonts text is set in, then the one for mathematics.
const PREFERRED_FALLBACKS: [GenericFamily; 4] =
    [GenericFamily::SansSerif, GenericFamily::SystemUi, GenericFamily::Serif, GenericFamily::Math];

/// The fonts of the system and what was found in them.
struct SystemFonts {
    collection: Collection,
    source_cache: SourceCache,
    /// The family that has a character, by the character and the language
    /// it was asked for: the search of every installed family is done once.
    fallbacks: HashMap<(u32, String), Option<FamilyId>>,
    /// Cached sorted, deduplicated names of installed families that resolve
    /// to at least one parseable SFNT face.
    installed_families: Option<Vec<String>>,
}

impl SystemFonts {
    fn new(refresh: bool) -> Self {
        Self {
            collection: enumerated_collection(refresh),
            source_cache: SourceCache::new(SourceCacheOptions::default()),
            fallbacks: HashMap::new(),
            installed_families: None,
        }
    }

    /// The font of a family that matches the attributes best, its data, and
    /// what has to be synthesized for the attributes it does not have.
    fn match_font(
        &mut self,
        family: &FamilyInfo,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Option<MatchedFont> {
        let (width, slant, boldness) = (to_width(stretch), to_style(style), fontique::FontWeight::new(weight.0 as f32));
        let font = family.match_font(width, slant, boldness, true)?;
        let data = font.load(Some(&mut self.source_cache))?;

        Some(MatchedFont { font: font.clone(), data, synthesis: font.synthesis(width, slant, boldness) })
    }

    /// Whether the font of a family that matches the attributes has a glyph
    /// for a character.
    fn family_has_character(
        &mut self,
        family: FamilyId,
        codepoint: u32,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> bool {
        let Some(family) = self.collection.family(family) else {
            return false;
        };

        self.match_font(&family, style, weight, stretch).is_some_and(|matched| matched.has_character(codepoint))
    }

    /// Whether the matched font of `family` contains color emoji tables
    /// (`COLR`, `CBDT`, `sbix`, or `SVG `).
    fn family_is_color_font(
        &mut self,
        family: FamilyId,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> bool {
        let Some(family) = self.collection.family(family) else {
            return false;
        };

        self.match_font(&family, style, weight, stretch).is_some_and(|matched| matched.is_color_font())
    }
}

/// A font of the system that was matched.
struct MatchedFont {
    font: FontInfo,
    data: fontique::Blob<u8>,
    synthesis: fontique::Synthesis,
}

impl MatchedFont {
    fn has_character(&self, codepoint: u32) -> bool {
        self.font
            .charmap_index()
            .charmap(self.data.data())
            .and_then(|charmap| charmap.map(codepoint))
            .is_some_and(|glyph| glyph != 0)
    }

    fn is_color_font(&self) -> bool {
        use skrifa::raw::TableProvider;
        skrifa::FontRef::from_index(self.data.data(), self.font.index()).is_ok_and(|font| {
            font.colr().is_ok() || font.cbdt().is_ok() || font.sbix().is_ok() || font.svg().is_ok()
        })
    }

    /// The typeface of the font, at the position in the variation space
    /// that the attributes it was matched for ask of a variable font.
    fn create_typeface(&self, font_simulations: FontSimulations) -> Option<Rc<VelloTypeface>> {
        let tags: Vec<[u8; 4]> = self.synthesis.variation_settings().iter().map(|(tag, _)| tag.to_be_bytes()).collect();
        let settings: Vec<(&str, f32)> = tags
            .iter()
            .zip(self.synthesis.variation_settings())
            .filter_map(|(tag, (_, value))| Some((std::str::from_utf8(tag).ok()?, *value)))
            .collect();

        VelloTypeface::new(self.data.clone(), self.font.index(), font_simulations, &settings)
    }
}

fn to_width(stretch: FontStretch) -> fontique::FontWidth {
    const RATIOS: [f32; 9] = [0.5, 0.625, 0.75, 0.875, 1.0, 1.125, 1.25, 1.5, 2.0];

    fontique::FontWidth::from_ratio(RATIOS[(stretch as i32 - 1).clamp(0, 8) as usize])
}

fn to_style(style: FontStyle) -> fontique::FontStyle {
    match style {
        FontStyle::Normal => fontique::FontStyle::Normal,
        FontStyle::Italic => fontique::FontStyle::Italic,
        FontStyle::Oblique => fontique::FontStyle::Oblique(None),
    }
}

fn from_style(style: fontique::FontStyle) -> FontStyle {
    match style {
        fontique::FontStyle::Normal => FontStyle::Normal,
        fontique::FontStyle::Italic => FontStyle::Italic,
        fontique::FontStyle::Oblique(_) => FontStyle::Oblique,
    }
}

fn from_width(width: fontique::FontWidth) -> FontStretch {
    const RATIOS: [f32; 9] = [0.5, 0.625, 0.75, 0.875, 1.0, 1.125, 1.25, 1.5, 2.0];

    let mut nearest = 4;
    for (index, ratio) in RATIOS.iter().enumerate() {
        if (ratio - width.ratio()).abs() < (RATIOS[nearest] - width.ratio()).abs() {
            nearest = index;
        }
    }

    FontStretch::from_i32(nearest as i32 + 1).unwrap_or(FontStretch::Normal)
}

/// The Vello font manager: the installed fonts of the system through
/// `fontique`, which enumerates them with the font interface of the
/// platform (CoreText, DirectWrite, fontconfig) and reads the font files
/// itself.
///
/// The Skia backend asks Skia's font manager; `fontique` gives the
/// families, the match of a family by weight, style and stretch and the
/// data of a font the same way, and a fallback family for a script and a
/// language where Skia gives one for a character: the script of the
/// character is looked up here, and a character without a script of its own
/// (a symbol, an emoji) or one the fallback family lacks is searched in the
/// installed families (design document, section 1.4).
pub struct FontManagerImpl {
    /// The fonts of the system, enumerated when they are first asked for.
    system_fonts: RefCell<Option<SystemFonts>>,
    default_family: OnceCell<String>,
}

impl FontManagerImpl {
    /// Creates a font manager over the system's fonts.
    pub fn new() -> Self {
        Self { system_fonts: RefCell::new(None), default_family: OnceCell::new() }
    }

    fn system_fonts(&self) -> std::cell::RefMut<'_, SystemFonts> {
        std::cell::RefMut::map(self.system_fonts.borrow_mut(), |system_fonts| {
            system_fonts.get_or_insert_with(|| SystemFonts::new(false))
        })
    }

    /// The typeface of the font of an installed family that matches the
    /// attributes best, without simulations: what Skia's font manager
    /// answers to `matchFamilyStyle`.
    ///
    /// Returns `None` when no family of that name is installed.
    pub fn try_match_family_style(
        &self,
        family_name: &str,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Option<Rc<VelloTypeface>> {
        let mut system_fonts = self.system_fonts();

        let family = system_fonts.collection.family_by_name(family_name)?;

        system_fonts.match_font(&family, style, weight, stretch)?.create_typeface(FontSimulations::None)
    }

    /// The typeface of an installed family, or of the default family of
    /// the system when no family of that name is installed or none is
    /// named: what Skia's font manager answers to `legacyMakeTypeface`.
    pub fn legacy_make_typeface(
        &self,
        family_name: Option<&str>,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Option<Rc<VelloTypeface>> {
        family_name
            .and_then(|family_name| self.try_match_family_style(family_name, style, weight, stretch))
            .or_else(|| self.try_match_family_style(&self.get_default_font_family_name(), style, weight, stretch))
    }

    /// The family of the system that has a glyph for a character.
    fn find_fallback_family(
        system_fonts: &mut SystemFonts,
        codepoint: u32,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
        culture: &Locale,
    ) -> Option<FamilyId> {
        // The BCP-47 tag of the locale; empty for the invariant culture, the unknown locale.
        let culture_name = if *culture == Locale::UNKNOWN { String::new() } else { culture.to_string() };
        let key = (codepoint, culture_name);

        if let Some(family) = system_fonts.fallbacks.get(&key) {
            return *family;
        }

        let has_character = |system_fonts: &mut SystemFonts, family: FamilyId| {
            system_fonts.family_has_character(family, codepoint, style, weight, stretch)
        };

        let character = Codepoint::new(codepoint);
        let script = character.script();
        let emoji: Vec<FamilyId> = system_fonts.collection.generic_families(GenericFamily::Emoji).collect();
        let mut candidates: Vec<FamilyId> = Vec::new();

        // A character that is an emoji unless a text says otherwise is
        // looked for in the emoji font before the fonts of text, so that
        // monochrome outline glyphs in text fonts (e.g. DejaVu Sans on Linux)
        // do not shadow the system color emoji font; any other character is
        // checked in text fonts first so a text symbol is not drawn as a picture.
        if character.has_emoji_presentation() {
            candidates.extend(emoji.iter().copied());
        }

        // The default family first for non-emoji text: a fallback of the
        // system starts from the font plain text is set in, and stays in it
        // when it has the character.
        candidates.extend(system_fonts.collection.generic_families(GenericFamily::SansSerif).take(1));

        // What the system falls back to for the script of the character in
        // the language of the culture.
        if !matches!(script, Script::Unknown | Script::Common | Script::Inherited) {
            let language = Language::parse(&key.1).ok();
            let fallback_key = FallbackKey::new(fontique::Script::from_bytes(script_tag(script)), language.as_ref());

            candidates.extend(system_fonts.collection.fallback_families(fallback_key));
        }

        for generic in PREFERRED_FALLBACKS {
            candidates.extend(system_fonts.collection.generic_families(generic));
        }

        let mut found = candidates.into_iter().find(|family| has_character(system_fonts, *family));

        // Every installed family, in the order of their names; the emoji
        // font and the last resort font, which has a glyph for every
        // character, after the fonts of text.
        if found.is_none() {
            let ids: Vec<FamilyId> = system_fonts.collection.family_ids().collect();
            let mut families: Vec<(u8, String, FamilyId)> = ids
                .into_iter()
                .filter_map(|family| {
                    let name = system_fonts.collection.family_name(family)?.to_owned();
                    let rank = if name.contains("LastResort") {
                        2
                    } else if emoji.contains(&family) {
                        1
                    } else {
                        0
                    };

                    Some((rank, name, family))
                })
                .collect();
            use ferroui_system::collections::SharedSort;
            families.sort_shared_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
            families.dedup_by_key(|(_, _, family)| *family);

            found = families.into_iter().map(|(_, _, family)| family).find(|family| has_character(system_fonts, *family));
        }

        system_fonts.fallbacks.insert(key, found);
        found
    }
}

impl Default for FontManagerImpl {
    fn default() -> Self {
        Self::new()
    }
}

impl IFontManagerImpl for FontManagerImpl {
    fn get_default_font_family_name(&self) -> String {
        self.default_family
            .get_or_init(|| {
                if self.system_fonts.borrow().is_none() {
                    if let Some((family, _)) = fast_default_candidate() {
                        return family.to_owned();
                    }
                }
                let mut system_fonts = self.system_fonts();
                let system_fonts = &mut *system_fonts;

                // The family the system sets plain text in: Skia's default typeface
                // on the platforms the port runs on is its sans-serif family.
                let families: Vec<FamilyId> = [GenericFamily::SansSerif, GenericFamily::SystemUi]
                    .into_iter()
                    .flat_map(|generic| system_fonts.collection.generic_families(generic).collect::<Vec<_>>())
                    .collect();

                families
                    .into_iter()
                    .find_map(|family| system_fonts.collection.family_name(family).map(str::to_owned))
                    .or_else(|| {
                        let mut names: Vec<String> = system_fonts.collection.family_names().map(str::to_owned).collect();
                        names.sort();
                        names.into_iter().find(|name| !name.starts_with('.'))
                    })
                    .unwrap_or_default()
            })
            .clone()
    }

    fn get_installed_font_family_names(&self, check_for_updates: bool) -> Vec<String> {
        if check_for_updates {
            *self.system_fonts.borrow_mut() = Some(SystemFonts::new(true));
        }

        // A family once, under its own name: the collection also knows it
        // by the names it has in other languages, by which it is matched. A
        // family of which the name begins with a dot is one the system
        // keeps for itself: it is matched by name, and not listed, as the
        // system does not list it. Families whose files cannot be parsed as
        // OpenType/TrueType (e.g. X11 Type1 `.pfb` fonts listed by fontconfig)
        // are omitted so every advertised family resolves to a valid typeface.
        let mut system_fonts = self.system_fonts();
        if let Some(cached) = &system_fonts.installed_families {
            return cached.clone();
        }
        let ids: Vec<FamilyId> = system_fonts.collection.family_ids().collect();
        let mut names: Vec<String> = ids
            .into_iter()
            .filter_map(|family_id| {
                let name = system_fonts.collection.family_name(family_id)?.to_owned();
                if name.starts_with('.') {
                    return None;
                }
                let family = system_fonts.collection.family(family_id)?;
                (!family.fonts().is_empty()).then_some(name)
            })
            .collect();

        names.sort();
        names.dedup();
        system_fonts.installed_families = Some(names.clone());
        names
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
        let codepoint = u32::try_from(codepoint).ok()?;

        let current_culture;
        let culture = match culture {
            Some(culture) => culture,
            None => {
                current_culture = current_ui_locale();
                &current_culture
            }
        };

        let mut system_fonts = self.system_fonts();
        let system_fonts = &mut *system_fonts;

        let is_emoji_presentation = Codepoint::new(codepoint).has_emoji_presentation();

        // The family that was asked for, when it has the character.
        let named = family_name
            .filter(|name| !name.is_empty())
            .and_then(|name| system_fonts.collection.family_id(name))
            .filter(|family| {
                system_fonts.family_has_character(*family, codepoint, font_style, font_weight, font_stretch)
            });

        // For characters with default emoji presentation (e.g. U+1F600), a
        // monochrome text font (such as DejaVu Sans on Linux) should not shadow
        // a system color emoji font during fallback matching.
        let prefer_named = named.is_some_and(|family| {
            !is_emoji_presentation
                || system_fonts.family_is_color_font(family, font_style, font_weight, font_stretch)
        });

        let family = if prefer_named {
            named?
        } else {
            Self::find_fallback_family(
                system_fonts,
                codepoint,
                font_style,
                font_weight,
                font_stretch,
                culture,
            )
            .or(named)?
        };

        let family = system_fonts.collection.family(family)?;
        let matched = system_fonts.match_font(&family, font_style, font_weight, font_stretch)?;

        Some(matched.create_typeface(FontSimulations::None)? as Rc<dyn IPlatformTypeface>)
    }

    fn try_create_glyph_typeface(
        &self,
        family_name: &str,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        if self.system_fonts.borrow().is_none() && stretch == FontStretch::Normal {
            if let Some((canonical, paths)) = fast_candidate_by_name(family_name) {
                if let Some(entries) = load_fast_candidate_entries(canonical, paths) {
                    let want_italic = style != FontStyle::Normal;
                    if let Some(best) = entries.iter().min_by_key(|entry| {
                        let slant_penalty = if entry.italic == want_italic { 0 } else { 10_000 };
                        slant_penalty + (entry.weight - weight.0).abs()
                    }) {
                        // Only take the fast path when slant and weight match closely
                        // without requiring synthetic fallbacks that the full system
                        // collection might satisfy with a dedicated installed face.
                        if best.italic == want_italic && (best.weight - weight.0).abs() <= 100 {
                            let mut simulations = FontSimulations::None;
                            if weight.0 >= 600 && best.weight < 600 {
                                simulations |= FontSimulations::Bold;
                            }
                            if style == FontStyle::Italic && !best.italic {
                                simulations |= FontSimulations::Oblique;
                            }
                            if let Some(tf) = VelloTypeface::new(best.blob.clone(), best.index, simulations, &[]) {
                                return Some(tf as Rc<dyn IPlatformTypeface>);
                            }
                        }
                    }
                }
            }
        }
        let mut system_fonts = self.system_fonts();

        let family = system_fonts.collection.family_by_name(family_name)?;
        let matched = system_fonts.match_font(&family, style, weight, stretch)?;

        // As the Skia backend decides it: a weight from semi-bold on a font
        // that is not that heavy is emboldened, an italic style on an
        // upright font is slanted. A variable font is set to the weight or
        // the slant on its axis instead.
        let varies = |tag: &[u8; 4]| {
            matched.synthesis.variation_settings().iter().any(|(axis, _)| axis.to_be_bytes() == *tag)
        };

        let mut font_simulations = FontSimulations::None;

        if weight.0 >= 600 && matched.font.weight().value() < 600.0 && !varies(b"wght") {
            font_simulations |= FontSimulations::Bold;
        }

        if style == FontStyle::Italic
            && matched.font.style() == fontique::FontStyle::Normal
            && !varies(b"ital")
            && !varies(b"slnt")
        {
            font_simulations |= FontSimulations::Oblique;
        }

        Some(matched.create_typeface(font_simulations)? as Rc<dyn IPlatformTypeface>)
    }

    fn try_create_glyph_typeface_from_stream(
        &self,
        stream: &mut dyn Read,
        font_simulations: FontSimulations,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).ok()?;

        Some(VelloTypeface::from_bytes(bytes, font_simulations)? as Rc<dyn IPlatformTypeface>)
    }

    fn try_get_family_typefaces(&self, family_name: &str) -> Option<Vec<Typeface>> {
        let family = self.system_fonts().collection.family_by_name(family_name)?;

        if family.fonts().is_empty() {
            return None;
        }

        Some(
            family
                .fonts()
                .iter()
                .map(|font| {
                    Typeface::from_name_with_style(
                        family_name,
                        from_style(font.style()),
                        FontWeight(font.weight().value().round() as i32),
                        from_width(font.width()),
                    )
                })
                .collect(),
        )
    }
}
