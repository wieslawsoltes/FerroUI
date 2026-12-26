use crate::skia_sharp_extensions::{font_style_to_slant, slant_to_font_style};
use crate::skia_typeface::SkiaTypeface;
use ferroui_rendering_contracts::media::{
    FontSimulations, FontStretch, FontStyle, FontWeight, IPlatformTypeface, Typeface,
};
use ferroui_rendering_contracts::media::fonts::tables::{FontSelectionFlags, OS2Table};
use ferroui_rendering_contracts::platform::IFontManagerImpl;
use ferroui_rendering_contracts::utilities::{current_ui_locale, Locale};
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

/// The font manager of Core Text that finds the fonts of the system but does not list them.
///
/// `FontMgr::new` reads the names of all installed families from the font server, and only
/// `get_installed_font_family_names` asks for them: a face is matched by Core Text itself, by its
/// family, its style or a character. Skia takes the names from a collection of fonts where it is
/// given one, so this manager has a collection of one font. `None` on a system without that font:
/// Core Text has no array for a collection that matches nothing, and Skia reads it without a check.
#[cfg(target_vendor = "apple")]
fn matching_font_mgr() -> Option<FontMgr> {
    use skia_safe::wrapper::PointerWrapper;
    use std::ffi::{c_char, c_void};
    use std::mem::MaybeUninit;
    use std::ptr::null;

    const UTF8: u32 = 0x0800_0100;

    /// C++ returns a `sk_sp` in memory of the caller, as C returns a structure of more than two
    /// words; Skia writes the first word.
    #[repr(C)]
    struct Returned([MaybeUninit<*mut c_void>; 3]);

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFArrayCreate(
            allocator: *const c_void,
            values: *const *const c_void,
            count: isize,
            callbacks: *const c_void,
        ) -> *const c_void;
        fn CFRelease(object: *const c_void);
        fn CFStringCreateWithCString(allocator: *const c_void, text: *const c_char, encoding: u32) -> *const c_void;
        static kCFTypeArrayCallBacks: c_void;
    }
    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        fn CTFontCollectionCreateWithFontDescriptors(
            descriptors: *const c_void,
            options: *const c_void,
        ) -> *const c_void;
        fn CTFontCollectionCreateMatchingFontDescriptors(collection: *const c_void) -> *const c_void;
        fn CTFontDescriptorCreateWithNameAndSize(name: *const c_void, size: f64) -> *const c_void;
    }
    unsafe extern "C" {
        /// `sk_sp<SkFontMgr> SkFontMgr_New_CoreText(CTFontCollectionRef)`
        #[link_name = "_Z22SkFontMgr_New_CoreTextPK18__CTFontCollection"]
        fn new_core_text(collection: *const c_void) -> Returned;
    }

    // SAFETY: the arguments are those the functions are declared with, null where they may be; what
    // is created here is released here, and Skia keeps a reference of its own to the collection. The
    // first word of the result is an owned reference to the manager, which `wrap` takes over.
    unsafe {
        let name = CFStringCreateWithCString(null(), c"Helvetica".as_ptr(), UTF8);
        let font = CTFontDescriptorCreateWithNameAndSize(name, 0.0);
        let query = CFArrayCreate(null(), &font, 1, &raw const kCFTypeArrayCallBacks);
        let collection = CTFontCollectionCreateWithFontDescriptors(query, null());
        for object in [name, font, query] {
            CFRelease(object);
        }
        let fonts = CTFontCollectionCreateMatchingFontDescriptors(collection);
        let manager = (!fonts.is_null()).then(|| {
            CFRelease(fonts);
            new_core_text(collection).0[0].assume_init()
        });
        CFRelease(collection);
        FontMgr::wrap(manager?.cast())
    }
}

/// A font manager over the fonts of the system, to match them with.
fn new_font_mgr() -> FontMgr {
    #[cfg(target_vendor = "apple")]
    if let Some(manager) = matching_font_mgr() {
        return manager;
    }
    FontMgr::new()
}

/// The font manager of Skia over the fonts of the system: one for all threads, which the thread that
/// needs it first makes and the others wait for.
///
/// The first match waits for the font server, so it is made while the application is still starting
/// ([`read_system_fonts`]).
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
            ferroui_rendering_contracts::start_time!(FontList);
            SystemFonts(new_font_mgr())
        })
        .0
        .clone()
}

#[cfg(not(feature = "language-binding"))]
fn first_font_mgr() -> FontMgr {
    new_font_mgr()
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
        let sk_font_style = skia_safe::FontStyle::new(
            Weight::from(font_weight.0),
            Width::from(font_stretch as i32),
            font_style_to_slant(font_style),
        );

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
        // On Apple's systems the manager that matches knows the family of one font
        // (`matching_font_mgr`): the first question reads the list.
        if check_for_updates || (cfg!(target_vendor = "apple") && self.font_mgr().count_families() < 2) {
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

        ferroui_rendering_contracts::start_time!(Typeface);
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
        let bytes = include_bytes!("../FerroUI.Skia/test_assets/assets/Inter-Regular.ttf").to_vec();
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

    /// The faces of a match, as the family, the style and the bytes of the `head` and `name` tables
    /// tell them apart.
    #[cfg(target_vendor = "apple")]
    fn face(typeface: Option<skia_safe::Typeface>) -> Option<(String, skia_safe::FontStyle, Vec<u8>)> {
        typeface.map(|typeface| {
            let mut tables = Vec::new();
            for tag in [b"head", b"name"] {
                let table = typeface.copy_table_data(u32::from_be_bytes(*tag)).expect("a table");
                tables.extend_from_slice(table.as_bytes());
            }
            (typeface.family_name(), typeface.font_style(), tables)
        })
    }

    /// Core Text matches, not the list: the manager without it gives the faces of the one with it.
    #[test]
    #[cfg(target_vendor = "apple")]
    fn a_manager_without_the_list_matches_the_same_faces() {
        let matching = matching_font_mgr().expect("a manager without the list");
        let full = FontMgr::new();
        assert_eq!(matching.count_families(), 1);
        assert!(full.count_families() > 1);
        let styles = [
            skia_safe::FontStyle::normal(),
            skia_safe::FontStyle::bold(),
            skia_safe::FontStyle::italic(),
            skia_safe::FontStyle::bold_italic(),
        ];
        for family in ["Helvetica", "Times", "Menlo", ".AppleSystemUIFont", "Segoe UI", "No Such Family"] {
            for style in styles {
                assert_eq!(
                    face(matching.match_family_style(family, style)),
                    face(full.match_family_style(family, style)),
                    "{family}"
                );
            }
            assert_eq!(matching.match_family(family).count(), full.match_family(family).count(), "{family}");
        }
        for character in ['a', '\u{444}', '\u{4e2d}', '\u{5d0}', '\u{1f600}', '\u{e000}'] {
            for (family, style) in [("", styles[0]), ("Helvetica", styles[1])] {
                assert_eq!(
                    face(matching.match_family_style_character(family, style, &["en-US"], character as i32)),
                    face(full.match_family_style_character(family, style, &["en-US"], character as i32)),
                    "{character:?} from {family:?}"
                );
            }
        }
    }

    /// The families are listed when they are asked for, not by the first face; the answer is the one
    /// of a manager with the list, before and after an update.
    #[test]
    fn the_families_are_listed_when_they_are_asked_for() {
        let manager = FontManagerImpl::new();
        let name = manager.get_default_font_family_name();
        manager
            .try_create_glyph_typeface(&name, FontStyle::Normal, FontWeight::Normal, FontStretch::Normal)
            .expect("the default face");
        #[cfg(target_vendor = "apple")]
        assert_eq!(manager.font_mgr().count_families(), 1, "the first face read the list of the families");

        let families: Vec<String> = FontMgr::new().family_names().collect();
        assert_eq!(manager.get_installed_font_family_names(false), families);
        assert_eq!(manager.get_installed_font_family_names(false), families);
        assert_eq!(manager.get_installed_font_family_names(true), families);
    }
}
