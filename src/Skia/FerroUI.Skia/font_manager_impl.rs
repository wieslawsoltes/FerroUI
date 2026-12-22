use crate::skia_sharp_extensions::{font_style_to_slant, slant_to_font_style};
use crate::skia_typeface::SkiaTypeface;
use ferroui_base::media::{
    FontSimulations, FontStretch, FontStyle, FontWeight, IPlatformTypeface, Typeface,
};
use ferroui_base::media::fonts::tables::{FontSelectionFlags, OS2Table};
use ferroui_base::platform::IFontManagerImpl;
use ferroui_base::utilities::{current_ui_locale, Locale};
use skia_safe::font_style::{Weight, Width};
use skia_safe::{Data, FontMgr};
use std::cell::{OnceCell, RefCell};
use std::io::Read;
use std::rc::Rc;

/// Known fast-path OS default font family + file checked before initializing `SkFontMgr` so apps
/// using only bundled stream fonts avoid touching the platform font registry at startup.
#[cfg(target_os = "macos")]
const FAST_DEFAULT_FAMILIES: [(&str, &str); 2] = [
    ("Helvetica", "/System/Library/Fonts/Helvetica.ttc"),
    (".AppleSystemUIFont", "/System/Library/Fonts/SFNS.ttf"),
];
#[cfg(target_os = "ios")]
const FAST_DEFAULT_FAMILIES: [(&str, &str); 4] = [
    (".AppleSystemUIFont", "/System/Library/Fonts/CoreUI/SFUI.ttf"),
    ("Helvetica", "/System/Library/Fonts/Core/Helvetica.ttc"),
    ("Helvetica", "/System/Library/Fonts/Helvetica.ttc"),
    (".AppleSystemUIFont", "/System/Library/Fonts/SFNS.ttf"),
];
#[cfg(target_os = "windows")]
const FAST_DEFAULT_FAMILIES: [(&str, &str); 2] = [
    ("Segoe UI", "C:\\Windows\\Fonts\\segoeui.ttf"),
    ("Arial", "C:\\Windows\\Fonts\\arial.ttf"),
];
#[cfg(target_os = "android")]
const FAST_DEFAULT_FAMILIES: [(&str, &str); 2] = [
    ("sans-serif", "/system/fonts/Roboto-Regular.ttf"),
    ("sans-serif", "/system/etc/fonts.xml"),
];
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
const FAST_DEFAULT_FAMILIES: [(&str, &str); 10] = [
    // Debian / Ubuntu
    ("DejaVu Sans", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
    ("Liberation Sans", "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"),
    ("Noto Sans", "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"),
    // Fedora / RHEL
    ("DejaVu Sans", "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf"),
    ("Liberation Sans", "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf"),
    ("Noto Sans", "/usr/share/fonts/google-noto/NotoSans-Regular.ttf"),
    // Arch Linux
    ("DejaVu Sans", "/usr/share/fonts/TTF/DejaVuSans.ttf"),
    ("Liberation Sans", "/usr/share/fonts/liberation/LiberationSans-Regular.ttf"),
    ("Noto Sans", "/usr/share/fonts/noto/NotoSans-Regular.ttf"),
    // openSUSE
    ("DejaVu Sans", "/usr/share/fonts/truetype/DejaVuSans.ttf"),
];
#[cfg(not(any(target_vendor = "apple", target_os = "windows", unix)))]
const FAST_DEFAULT_FAMILIES: [(&str, &str); 0] = [];

/// The font manager of Skia over the fonts of the system: one for all threads, which the thread that
/// needs it first makes and the others wait for.
///
/// It is the list of the families of the system, which takes 13 ms on a Mac, so it is made while the
/// application is still starting ([`read_system_fonts`]).
#[cfg(feature = "language-binding")]
fn first_font_mgr() -> FontMgr {
    struct SystemFonts(FontMgr);
    // SAFETY: a font manager of Skia is shared by threads: it does not change once it is made, what it
    // looks up it keeps behind locks of its own, and its reference count is atomic.
    unsafe impl Send for SystemFonts {}
    // SAFETY: as above.
    unsafe impl Sync for SystemFonts {}
    static SYSTEM_FONTS: std::sync::OnceLock<SystemFonts> = std::sync::OnceLock::new();
    SYSTEM_FONTS
        .get_or_init(|| {
            ferroui_base::start_time!(FontList);
            SystemFonts(FontMgr::new())
        })
        .0
        .clone()
}

#[cfg(not(feature = "language-binding"))]
fn first_font_mgr() -> FontMgr {
    FontMgr::new()
}

/// Has a thread of its own read the fonts of the system, and find the face an application has that names
/// none: whoever needs them before that is done waits for the rest of it only.
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub fn read_system_fonts() {
    static IS_ASKED: std::sync::Once = std::sync::Once::new();
    IS_ASKED.call_once(|| {
        // Where there is no thread, the first who needs them reads them.
        let _ = std::thread::Builder::new().name("ferroui-fonts".into()).spawn(|| {
            #[cfg(all(target_vendor = "apple", feature = "metal"))]
            let _pool = crate::gpu::metal::AutoReleasePool::new();
            let fonts = first_font_mgr();
            let is_there = |(_, path): &&(&str, &str)| std::path::Path::new(path).is_file();
            if let Some((family, _)) = FAST_DEFAULT_FAMILIES.iter().find(is_there) {
                drop(fonts.match_family_style(family, skia_safe::FontStyle::normal()));
            }
        });
    });
}

/// The Skia font manager: system fonts through Skia's default font manager, initialized lazily.
pub struct FontManagerImpl {
    sk_font_manager: RefCell<Option<FontMgr>>,
    default_family: OnceCell<String>,
}

impl FontManagerImpl {
    /// Creates a font manager over the system's fonts without eagerly probing the platform
    /// font registry until a font is actually requested.
    pub fn new() -> Self {
        Self { sk_font_manager: RefCell::new(None), default_family: OnceCell::new() }
    }

    fn font_mgr(&self) -> std::cell::Ref<'_, FontMgr> {
        if self.sk_font_manager.borrow().is_none() {
            *self.sk_font_manager.borrow_mut() = Some(first_font_mgr());
        }
        std::cell::Ref::map(self.sk_font_manager.borrow(), |mgr| mgr.as_ref().unwrap())
    }

    fn try_match_character_typeface(
        &self,
        codepoint: i32,
        font_style: FontStyle,
        font_weight: FontWeight,
        font_stretch: FontStretch,
        family_name: Option<&str>,
        culture: Option<&Locale>,
    ) -> Option<skia_safe::Typeface> {
        let is_normal_stretch = font_stretch == FontStretch::Normal;

        let sk_font_style = if font_weight == FontWeight::Normal && font_style == FontStyle::Normal && is_normal_stretch
        {
            skia_safe::FontStyle::normal()
        } else if font_weight == FontWeight::Normal && font_style == FontStyle::Italic && is_normal_stretch {
            skia_safe::FontStyle::italic()
        } else if font_weight == FontWeight::Bold && font_style == FontStyle::Normal && is_normal_stretch {
            skia_safe::FontStyle::bold()
        } else if font_weight == FontWeight::Bold && font_style == FontStyle::Italic && is_normal_stretch {
            skia_safe::FontStyle::bold_italic()
        } else {
            skia_safe::FontStyle::new(
                Weight::from(font_weight.0),
                Width::from(font_stretch as i32),
                font_style_to_slant(font_style),
            )
        };

        let current_culture;
        let culture = match culture {
            Some(culture) => culture,
            None => {
                current_culture = current_ui_locale();
                &current_culture
            }
        };
        // The BCP-47 tag of the locale; empty for the invariant culture, the unknown locale.
        let culture_name = if *culture == Locale::UNKNOWN { String::new() } else { culture.to_string() };

        self.font_mgr().match_family_style_character(
            family_name.unwrap_or(""),
            sk_font_style,
            &[culture_name.as_str()],
            codepoint,
        )
    }
}

/// Whether the platform font manager simulates bold and slant inside the typefaces it matches:
/// DirectWrite and fontconfig do, Core Text never does, and its traits can disagree with the
/// OS/2 table (upstream 80659c4c3e).
const PLATFORM_SIMULATES: bool = !cfg!(any(target_os = "macos", target_os = "ios"));

/// The weight class of an OS/2 table on the scale of 1 to 1000: the legacy classes 1 to 9 are
/// hundreds.
fn os2_weight(weight_class: u16) -> i32 {
    match weight_class {
        1..=9 => i32::from(weight_class) * 100,
        other => i32::from(other),
    }
}

/// The simulations the platform applied inside `typeface`: the weight or the slant it reports
/// that its font file does not have. A variable face never reports a platform bold (its OS/2
/// table describes the default instance), and its slant is real when it has a `slnt` or `ital`
/// axis.
fn platform_simulations(typeface: &skia_safe::Typeface) -> FontSimulations {
    if !PLATFORM_SIMULATES {
        return FontSimulations::None;
    }
    let style = typeface.font_style();
    let slanted = style.slant() != skia_safe::font_style::Slant::Upright;
    let bold = *style.weight() >= 600;
    if !slanted && !bold {
        return FontSimulations::None;
    }
    let wrapper = SkiaTypeface::new(typeface.clone(), FontSimulations::None);
    let Ok(Some(os2)) = OS2Table::try_load(&*wrapper) else { return FontSimulations::None };
    let axes = typeface.variation_design_parameters().unwrap_or_default();
    let has_axis = |tag: &[u8; 4]| axes.iter().any(|axis| *axis.tag == u32::from_be_bytes(*tag));
    let mut simulations = FontSimulations::None;
    if bold && axes.is_empty() && os2_weight(os2.weight_class) < 600 {
        simulations |= FontSimulations::Bold;
    }
    let designed_slant = os2.selection.intersects(FontSelectionFlags::ITALIC | FontSelectionFlags::OBLIQUE)
        || has_axis(b"slnt")
        || has_axis(b"ital");
    if slanted && !designed_slant {
        simulations |= FontSimulations::Oblique;
    }
    simulations
}

/// The platform typeface of a face the platform matched to a request, for a family match and
/// for a character fallback alike (upstream 80659c4c3e): the simulations the platform applied
/// are reported, and a missing bold (a face below 600 for a request of 600 or more, the rule of
/// CSS) or a missing slant (an upright face for an italic or oblique request) is simulated.
fn matched_typeface(typeface: skia_safe::Typeface, style: FontStyle, weight: FontWeight) -> Rc<dyn IPlatformTypeface> {
    let platform = platform_simulations(&typeface);
    let face = typeface.font_style();
    let mut simulations = FontSimulations::None;
    if weight.0 >= 600 && *face.weight() < 600 {
        simulations |= FontSimulations::Bold;
    }
    if style != FontStyle::Normal && face.slant() == skia_safe::font_style::Slant::Upright {
        simulations |= FontSimulations::Oblique;
    }
    SkiaTypeface::matched(typeface, simulations, platform, Some((weight, style)))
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
                if self.sk_font_manager.borrow().is_none() {
                    if let Some((family, _)) =
                        FAST_DEFAULT_FAMILIES.iter().find(|(_, path)| std::path::Path::new(path).is_file())
                    {
                        return (*family).to_string();
                    }
                }
                self.font_mgr()
                    .legacy_make_typeface(None, skia_safe::FontStyle::normal())
                    .map(|typeface| typeface.family_name())
                    .unwrap_or_default()
            })
            .clone()
    }

    fn get_installed_font_family_names(&self, check_for_updates: bool) -> Vec<String> {
        if check_for_updates {
            *self.sk_font_manager.borrow_mut() = Some(FontMgr::new());
        }

        self.font_mgr().family_names().collect()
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
        let sk_typeface = self.try_match_character_typeface(
            codepoint,
            font_style,
            font_weight,
            font_stretch,
            family_name,
            culture,
        )?;

        // The fallback face keeps the simulations of the request (upstream 80659c4c3e).
        Some(matched_typeface(sk_typeface, font_style, font_weight))
    }

    /// The private names of the system UI font of Apple's systems (`.AppleSystemUIFont` and the
    /// other names with a leading dot) are aliases: Core Text gives the face of the system font
    /// for them. Any other name is an alias only if the face is of that family.
    fn is_family_alias(&self, family_name: &str, face_family_name: &str) -> bool {
        cfg!(target_vendor = "apple") && family_name.starts_with('.') && !face_family_name.is_empty()
    }

    fn try_create_glyph_typeface(
        &self,
        family_name: &str,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let font_style =
            skia_safe::FontStyle::new(Weight::from(weight.0), Width::from(stretch as i32), font_style_to_slant(style));

        ferroui_base::start_time!(Typeface);
        let sk_typeface = self.font_mgr().match_family_style(family_name, font_style).or_else(|| {
            // If the default family name alias (e.g. Android "sans-serif" or FAST_DEFAULT_FAMILIES)
            // fails a direct lookup in SkFontMgr, fall back to Skia's platform default typeface so
            // `$Default` never panics at startup (#2321).
            let is_default = family_name.eq_ignore_ascii_case(&self.get_default_font_family_name());
            #[cfg(target_os = "android")]
            let is_default = is_default || family_name.eq_ignore_ascii_case("sans-serif");
            is_default.then(|| self.font_mgr().legacy_make_typeface(None, font_style)).flatten()
        })?;

        Some(matched_typeface(sk_typeface, style, weight))
    }

    fn try_create_glyph_typeface_from_stream(
        &self,
        stream: &mut dyn Read,
        font_simulations: FontSimulations,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).ok()?;

        let sk_typeface = self.font_mgr().new_from_data(Data::new_copy(&bytes), None)?;

        Some(SkiaTypeface::new(sk_typeface, font_simulations))
    }

    fn try_get_family_typefaces(&self, family_name: &str) -> Option<Vec<Typeface>> {
        let mut set = self.font_mgr().match_family(family_name);

        let count = set.count();
        if count == 0 {
            return None;
        }

        let mut typefaces = Vec::with_capacity(count);

        for index in 0..count {
            let (font_style, _) = set.style(index);
            typefaces.push(Typeface::from_name_with_style(
                family_name,
                slant_to_font_style(font_style.slant()),
                FontWeight(*font_style.weight()),
                FontStretch::from_i32(*font_style.width()).unwrap_or(FontStretch::Normal),
            ));
        }

        Some(typefaces)
    }
}

#[cfg(test)]
mod font_data_tests {
    use super::*;

    /// Hands its buffer over instead of copying it, as a decoded web font is passed in.
    struct MovingReader(Vec<u8>);

    impl Read for MovingReader {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("the stream path reads a font with read_to_end");
        }

        fn read_to_end(&mut self, buffer: &mut Vec<u8>) -> std::io::Result<usize> {
            assert!(buffer.is_empty());
            std::mem::swap(buffer, &mut self.0);
            Ok(buffer.len())
        }
    }

    #[test]
    fn the_stream_path_takes_a_decoded_font_and_keeps_one_copy() {
        let bytes = include_bytes!("test_assets/assets/Inter-Regular.ttf").to_vec();
        let mut reader = MovingReader(bytes);
        let typeface = FontManagerImpl::new()
            .try_create_glyph_typeface_from_stream(&mut reader, FontSimulations::None)
            .expect("a typeface");
        // The buffer moved into the backend, which copies it into an `SkData` and drops it.
        assert_eq!(reader.0.capacity(), 0);
        assert!(typeface.family_name().contains("Inter"));
    }

    #[test]
    fn default_font_family_always_resolves_a_typeface() {
        let manager = FontManagerImpl::new();
        let default_name = manager.get_default_font_family_name();
        assert!(!default_name.is_empty(), "default font family name should be non-empty");
        let face = manager
            .try_create_glyph_typeface(&default_name, FontStyle::Normal, FontWeight::Normal, FontStretch::Normal)
            .expect("default font family name must resolve to a platform typeface (#2321)");
        assert!(!face.family_name().is_empty());
    }
}
