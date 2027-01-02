//! The font manager of the backend: the fonts of the system as the catalog of the engine finds
//! them, and faces made of font bytes an application brings.

use crate::font::{CatalogFace, FaceStyle, FontCatalog, FontFace};
use crate::typeface::ProGpuTypeface;
use ferroui_rendering_contracts::media::{
    FontSimulations, FontStretch, FontStyle, FontWeight, IPlatformTypeface,
    IPlatformTypefaceSimulator, Typeface,
};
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
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 7] = [
    ("Helvetica", &["/System/Library/Fonts/Helvetica.ttc"]),
    ("SF Pro", &["/System/Library/Fonts/SFNS.ttf"]),
    ("Menlo", &["/System/Library/Fonts/Menlo.ttc"]),
    ("Arial", &["/System/Library/Fonts/Supplemental/Arial.ttf", "/System/Library/Fonts/Supplemental/Arial Bold.ttf"]),
    ("Times New Roman", &["/System/Library/Fonts/Supplemental/Times New Roman.ttf", "/System/Library/Fonts/Times.ttc"]),
    ("Georgia", &["/System/Library/Fonts/Supplemental/Georgia.ttf"]),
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
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 6] = [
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
    (
        "Times New Roman",
        &[
            "C:\\Windows\\Fonts\\times.ttf",
            "C:\\Windows\\Fonts\\timesbd.ttf",
            "C:\\Windows\\Fonts\\timesi.ttf",
            "C:\\Windows\\Fonts\\timesbi.ttf",
        ],
    ),
    (
        "Georgia",
        &[
            "C:\\Windows\\Fonts\\georgia.ttf",
            "C:\\Windows\\Fonts\\georgiab.ttf",
            "C:\\Windows\\Fonts\\georgiai.ttf",
            "C:\\Windows\\Fonts\\georgiaz.ttf",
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
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 19] = [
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
    (
        "DejaVu Serif",
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSerif-Italic.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSerif-BoldItalic.ttf",
        ],
    ),
    (
        "DejaVu Serif",
        &[
            "/usr/share/fonts/dejavu-serif-fonts/DejaVuSerif.ttf",
            "/usr/share/fonts/dejavu-serif-fonts/DejaVuSerif-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSerif.ttf",
            "/usr/share/fonts/TTF/DejaVuSerif-Bold.ttf",
        ],
    ),
    (
        "Liberation Serif",
        &[
            "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSerif-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSerif-Italic.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSerif-BoldItalic.ttf",
        ],
    ),
    (
        "DejaVu Sans Mono",
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Oblique.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-BoldOblique.ttf",
        ],
    ),
    (
        "DejaVu Sans Mono",
        &[
            "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
            "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf",
        ],
    ),
    (
        "Liberation Mono",
        &[
            "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationMono-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationMono-Italic.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationMono-BoldItalic.ttf",
        ],
    ),
    (
        "Liberation Mono",
        &[
            "/usr/share/fonts/liberation-mono/LiberationMono-Regular.ttf",
            "/usr/share/fonts/liberation-mono/LiberationMono-Bold.ttf",
            "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
            "/usr/share/fonts/liberation/LiberationMono-Bold.ttf",
        ],
    ),
    (
        "Noto Sans Mono",
        &[
            "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSansMono-Bold.ttf",
            "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
        ],
    ),
    (
        "Noto Color Emoji",
        &[
            "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
            "/usr/share/fonts/noto/NotoColorEmoji.ttf",
        ],
    ),
    (
        "Ubuntu",
        &[
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-RI.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-BI.ttf",
        ],
    ),
];

#[cfg(not(any(target_vendor = "apple", target_os = "windows", unix)))]
const FAST_DEFAULT_CANDIDATES: [(&str, &[&str]); 0] = [];

/// Normalized ASCII-lowercase key for a requested CSS/UI family name (strips outer quotes/whitespace).
fn normalized_family_key(family_name: &str) -> String {
    family_name
        .trim()
        .trim_matches(|ch| ch == '"' || ch == '\'')
        .trim()
        .to_ascii_lowercase()
}

/// Ordered candidate families for standard CSS/UI generic families, complementing
/// `ProGPU.Rust`'s system font catalog alias table and accelerating fast-path lookups.
fn generic_family_candidates(family_name: &str) -> Option<&'static [&'static str]> {
    #[cfg(target_vendor = "apple")]
    const GENERIC_SANS: &[&str] = &[
        "SF Pro", "SF Pro Text", "Helvetica Neue", "Helvetica", "Arial", "Inter", "DejaVu Sans",
        "Liberation Sans", "Noto Sans",
    ];
    #[cfg(target_vendor = "apple")]
    const GENERIC_SERIF: &[&str] = &[
        "New York", "Times New Roman", "Times", "Georgia", "DejaVu Serif", "Liberation Serif",
        "Noto Serif",
    ];
    #[cfg(target_vendor = "apple")]
    const GENERIC_MONO: &[&str] = &[
        "SF Mono", "Menlo", "Monaco", "Courier New", "Courier", "DejaVu Sans Mono",
        "Liberation Mono", "Noto Sans Mono",
    ];
    #[cfg(target_vendor = "apple")]
    const GENERIC_CURSIVE: &[&str] = &[
        "Apple Chancery", "Snell Roundhand", "Bradley Hand", "Comic Sans MS", "Georgia",
        "Times New Roman",
    ];
    #[cfg(target_vendor = "apple")]
    const GENERIC_FANTASY: &[&str] = &["Papyrus", "Copperplate", "Impact", "Helvetica Neue", "Helvetica"];
    #[cfg(target_vendor = "apple")]
    const GENERIC_EMOJI: &[&str] = &["Apple Color Emoji", "Noto Color Emoji", "Segoe UI Emoji"];
    #[cfg(target_vendor = "apple")]
    const GENERIC_ROUNDED: &[&str] = &["SF Pro Rounded", "SF Pro", "Helvetica Neue", "Helvetica"];

    #[cfg(target_os = "windows")]
    const GENERIC_SANS: &[&str] = &[
        "Segoe UI", "Segoe UI Variable", "Arial", "Tahoma", "Inter", "DejaVu Sans",
        "Liberation Sans", "Noto Sans",
    ];
    #[cfg(target_os = "windows")]
    const GENERIC_SERIF: &[&str] = &[
        "Times New Roman", "Georgia", "Cambria", "DejaVu Serif", "Liberation Serif", "Noto Serif",
    ];
    #[cfg(target_os = "windows")]
    const GENERIC_MONO: &[&str] = &[
        "Consolas", "Cascadia Mono", "Courier New", "Lucida Console", "DejaVu Sans Mono",
        "Liberation Mono", "Noto Sans Mono",
    ];
    #[cfg(target_os = "windows")]
    const GENERIC_CURSIVE: &[&str] = &["Comic Sans MS", "Segoe Script", "Gabriola", "Georgia", "Segoe UI"];
    #[cfg(target_os = "windows")]
    const GENERIC_FANTASY: &[&str] = &["Impact", "Papyrus", "Copperplate Gothic", "Segoe UI"];
    #[cfg(target_os = "windows")]
    const GENERIC_EMOJI: &[&str] = &["Segoe UI Emoji", "Noto Color Emoji", "Segoe UI Symbol"];
    #[cfg(target_os = "windows")]
    const GENERIC_ROUNDED: &[&str] = &["Segoe UI", "Nunito", "Quicksand", "Arial"];

    #[cfg(target_os = "android")]
    const GENERIC_SANS: &[&str] = &["Roboto", "Noto Sans", "DejaVu Sans", "Liberation Sans", "Inter"];
    #[cfg(target_os = "android")]
    const GENERIC_SERIF: &[&str] = &["Noto Serif", "Droid Serif", "DejaVu Serif", "Liberation Serif"];
    #[cfg(target_os = "android")]
    const GENERIC_MONO: &[&str] = &["Droid Sans Mono", "Roboto Mono", "Noto Sans Mono", "DejaVu Sans Mono"];
    #[cfg(target_os = "android")]
    const GENERIC_CURSIVE: &[&str] = &["Dancing Script", "Noto Serif", "Roboto"];
    #[cfg(target_os = "android")]
    const GENERIC_FANTASY: &[&str] = &["Roboto", "Noto Sans"];
    #[cfg(target_os = "android")]
    const GENERIC_EMOJI: &[&str] = &["Noto Color Emoji", "Android Emoji", "Noto Emoji"];
    #[cfg(target_os = "android")]
    const GENERIC_ROUNDED: &[&str] = &["Roboto", "Noto Sans", "DejaVu Sans"];

    #[cfg(not(any(target_vendor = "apple", target_os = "windows", target_os = "android")))]
    const GENERIC_SANS: &[&str] = &[
        "DejaVu Sans", "Liberation Sans", "Noto Sans", "Ubuntu", "Inter", "Cantarell", "Roboto",
        "Helvetica Neue", "Helvetica", "Arial", "Segoe UI", "SF Pro",
    ];
    #[cfg(not(any(target_vendor = "apple", target_os = "windows", target_os = "android")))]
    const GENERIC_SERIF: &[&str] = &[
        "DejaVu Serif", "Liberation Serif", "Noto Serif", "FreeSerif", "Georgia",
        "Times New Roman", "Cambria", "New York",
    ];
    #[cfg(not(any(target_vendor = "apple", target_os = "windows", target_os = "android")))]
    const GENERIC_MONO: &[&str] = &[
        "DejaVu Sans Mono", "Liberation Mono", "Noto Sans Mono", "JetBrains Mono", "Ubuntu Mono",
        "Fira Code", "Cascadia Mono", "Consolas", "Menlo", "SF Mono", "Courier New",
    ];
    #[cfg(not(any(target_vendor = "apple", target_os = "windows", target_os = "android")))]
    const GENERIC_CURSIVE: &[&str] = &[
        "Z003", "URW Chancery L", "Comic Sans MS", "Segoe Script", "Apple Chancery",
        "Dancing Script", "DejaVu Serif", "Liberation Serif", "Noto Serif", "DejaVu Sans",
    ];
    #[cfg(not(any(target_vendor = "apple", target_os = "windows", target_os = "android")))]
    const GENERIC_FANTASY: &[&str] = &[
        "Impact", "URW Bookman", "C059", "Papyrus", "Copperplate", "DejaVu Sans",
        "Liberation Sans", "Noto Sans",
    ];
    #[cfg(not(any(target_vendor = "apple", target_os = "windows", target_os = "android")))]
    const GENERIC_EMOJI: &[&str] = &[
        "Noto Color Emoji", "Noto Emoji", "Twemoji", "EmojiOne Color", "Symbola",
        "Apple Color Emoji", "Segoe UI Emoji", "DejaVu Sans",
    ];
    #[cfg(not(any(target_vendor = "apple", target_os = "windows", target_os = "android")))]
    const GENERIC_ROUNDED: &[&str] = &[
        "SF Pro Rounded", "Nunito", "Quicksand", "Inter", "DejaVu Sans", "Liberation Sans",
        "Noto Sans", "Segoe UI",
    ];

    match normalized_family_key(family_name).as_str() {
        "sans-serif" | "system-ui" | "ui-sans-serif" | "-apple-system" | "blinkmacsystemfont" => {
            Some(GENERIC_SANS)
        }
        "serif" | "ui-serif" => Some(GENERIC_SERIF),
        "monospace" | "ui-monospace" => Some(GENERIC_MONO),
        "cursive" => Some(GENERIC_CURSIVE),
        "fantasy" => Some(GENERIC_FANTASY),
        "emoji" => Some(GENERIC_EMOJI),
        "ui-rounded" => Some(GENERIC_ROUNDED),
        _ => None,
    }
}

/// Cross-platform UI and web family aliases consulted when an exact installed family is absent.
fn cross_platform_alias_candidates(family_name: &str) -> Option<&'static [&'static str]> {
    const ALIAS_SANS: &[&str] = &[
        "Segoe UI", "SF Pro", "Helvetica Neue", "Helvetica", "Arial", "Inter", "Roboto",
        "DejaVu Sans", "Liberation Sans", "Noto Sans", "Ubuntu",
    ];
    const ALIAS_SERIF: &[&str] = &[
        "Times New Roman", "Times", "Georgia", "Cambria", "New York", "Liberation Serif",
        "DejaVu Serif", "Noto Serif",
    ];
    const ALIAS_MONO: &[&str] = &[
        "Consolas", "Cascadia Mono", "SF Mono", "Menlo", "Monaco", "JetBrains Mono",
        "DejaVu Sans Mono", "Liberation Mono", "Noto Sans Mono", "Courier New", "Courier",
    ];
    const ALIAS_EMOJI: &[&str] = &[
        "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", "Noto Emoji", "Symbola",
    ];

    match normalized_family_key(family_name).as_str() {
        "segoe ui" | "segoe ui variable" | "sf pro" | "sf pro text" | "sf pro display"
        | ".applesystemuifont" | ".sf ns" | ".sfns-regular" | "inter" | "helvetica neue"
        | "helvetica" | "arial" | "roboto" | "tahoma" | "verdana" | "dejavu sans"
        | "liberation sans" | "noto sans" | "ubuntu" | "cantarell" => Some(ALIAS_SANS),
        "times new roman" | "times" | "georgia" | "cambria" | "new york" | "dejavu serif"
        | "liberation serif" | "noto serif" | "garamond" | "palatino" => Some(ALIAS_SERIF),
        "consolas" | "cascadia mono" | "cascadia code" | "menlo" | "sf mono" | "monaco"
        | "courier new" | "courier" | "dejavu sans mono" | "liberation mono"
        | "noto sans mono" | "jetbrains mono" | "fira code" | "ubuntu mono"
        | "droid sans mono" | "roboto mono" | "lucida console" => Some(ALIAS_MONO),
        "apple color emoji" | "segoe ui emoji" | "noto color emoji" | "noto emoji" => {
            Some(ALIAS_EMOJI)
        }
        _ => None,
    }
}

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
    let key = normalized_family_key(family_name);
    FAST_DEFAULT_CANDIDATES
        .iter()
        .copied()
        .find(|(family, paths)| {
            key.eq_ignore_ascii_case(family)
                && paths.iter().any(|p| std::path::Path::new(p).is_file())
        })
}

fn resolve_fast_candidate(family_name: &str) -> Option<(&'static str, &'static [&'static str])> {
    if let Some(exact) = fast_candidate_by_name(family_name) {
        return Some(exact);
    }
    let key = normalized_family_key(family_name);
    match key.as_str() {
        // Specialized generic families must fall through to `FontCatalog::system()` rather than
        // being hijacked to a plain sans-serif fast-path candidate.
        "cursive" | "fantasy" | "emoji" | "ui-rounded" => None,
        "sans-serif" | "system-ui" | "ui-sans-serif" | "-apple-system" | "blinkmacsystemfont" => {
            if let Some(candidates) = generic_family_candidates(&key) {
                for candidate in candidates {
                    if let Some(found) = fast_candidate_by_name(candidate) {
                        return Some(found);
                    }
                }
            }
            fast_default_candidate()
        }
        "serif" | "ui-serif" | "monospace" | "ui-monospace" => {
            let candidates = generic_family_candidates(&key)?;
            for candidate in candidates {
                if let Some(found) = fast_candidate_by_name(candidate) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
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

fn match_fast_candidate_face(
    family: &'static str,
    paths: &'static [&'static str],
    style: FaceStyle,
) -> Option<(&'static str, Arc<FontFace>)> {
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

fn match_catalog_family_with_aliases(
    catalog: &FontCatalog,
    family_name: &str,
    style: FaceStyle,
) -> Option<CatalogFace> {
    if let Some(matched) = catalog.match_family(family_name, style) {
        return Some(matched);
    }
    let normalized = normalized_family_key(family_name);
    if normalized != family_name {
        if let Some(matched) = catalog.match_family(&normalized, style) {
            return Some(matched);
        }
    }
    if let Some(candidates) = generic_family_candidates(family_name) {
        for candidate in candidates {
            if let Some(matched) = catalog.match_family(candidate, style) {
                return Some(matched);
            }
        }
        return DEFAULT_FAMILIES
            .iter()
            .find_map(|family| catalog.match_family(family, style))
            .or_else(|| catalog.face(0));
    }
    if let Some(candidates) = cross_platform_alias_candidates(family_name) {
        for candidate in candidates {
            if let Some(matched) = catalog.match_family(candidate, style) {
                return Some(matched);
            }
        }
    }
    None
}

/// The simulator of a typeface of this backend, for `register_typeface_simulator`. A feature that
/// makes simulated faces registers it (the desktop feature `simulated-typefaces`), not the
/// backend: an application without one links no simulator.
pub fn typeface_simulator_of(
    typeface: &dyn IPlatformTypeface,
) -> Option<&dyn IPlatformTypefaceSimulator> {
    typeface
        .as_any()
        .downcast_ref::<ProGpuTypeface>()
        .map(|typeface| typeface as &dyn IPlatformTypefaceSimulator)
}

/// ProGPU applies synthetic bold widening and oblique skew when drawing (`ProGpuGlyphRun`),
/// so every simulated variant shares the underlying [`FontFace`] and preserves any active
/// variation coordinates/settings while honoring the requested simulated style/weight/stretch.
impl IPlatformTypefaceSimulator for ProGpuTypeface {
    fn try_create_simulated_typeface(
        &self,
        font_simulations: FontSimulations,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let typeface: Rc<dyn IPlatformTypeface> =
            self.with_simulations(font_simulations, style, weight, stretch);
        Some(typeface)
    }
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

    /// Returns the [`IPlatformTypefaceSimulator`] for a [`ProGpuTypeface`], suitable for passing
    /// to `ferroui_base::media::register_typeface_simulator`.
    pub fn typeface_simulator_of(
        typeface: &dyn IPlatformTypeface,
    ) -> Option<&dyn IPlatformTypefaceSimulator> {
        typeface_simulator_of(typeface)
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
            if let Some((canonical_family, paths)) = resolve_fast_candidate(family_name) {
                if let Some(cached) = self.fast_typefaces.borrow().get(&(canonical_family, style)) {
                    return Some(cached.clone());
                }
                if let Some((family, face)) = match_fast_candidate_face(canonical_family, paths, style) {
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
        let key = (normalized_family_key(family_name), style);
        let cached = self.family_matches.borrow().get(&key).cloned();
        let entry = match cached {
            Some(entry) => entry?,
            None => {
                let matched = match_catalog_family_with_aliases(catalog, family_name, style);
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
        let collect_for = |resolved_name: &str| -> Vec<Typeface> {
            Self::catalog_faces(catalog)
                .filter(|face| face.family.eq_ignore_ascii_case(resolved_name))
                .map(|face| {
                    Typeface::from_name_with_style(
                        resolved_name,
                        if face.italic { FontStyle::Italic } else { FontStyle::Normal },
                        FontWeight(i32::from(face.weight)),
                        FontStretch::from_i32(i32::from(face.width)).unwrap_or(FontStretch::Normal),
                    )
                })
                .collect()
        };
        let exact = collect_for(family_name);
        if !exact.is_empty() {
            return Some(exact);
        }
        let normalized = normalized_family_key(family_name);
        if normalized != family_name {
            let normalized_matches = collect_for(&normalized);
            if !normalized_matches.is_empty() {
                return Some(normalized_matches);
            }
        }
        let regular = FaceStyle { weight: 400, width: 5, italic: false };
        let resolved = match_catalog_family_with_aliases(catalog, family_name, regular)?;
        let aliased = collect_for(&resolved.family);
        (!aliased.is_empty()).then_some(aliased)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTER: &[u8] =
        include_bytes!("../../FerroUI.Rendering.Contracts/test_assets/fonts/Inter-Regular.ttf");

    #[test]
    fn generic_css_and_cross_platform_alias_tables_cover_standard_families() {
        for generic in [
            "sans-serif",
            "serif",
            "monospace",
            "system-ui",
            "ui-sans-serif",
            "ui-serif",
            "ui-monospace",
            "cursive",
            "fantasy",
            "emoji",
            "ui-rounded",
            "-apple-system",
            "BlinkMacSystemFont",
            " 'Sans-Serif' ",
        ] {
            assert!(
                generic_family_candidates(generic).is_some_and(|list| !list.is_empty()),
                "generic family `{generic}` should map to candidate families"
            );
        }
        for alias in [
            "Segoe UI",
            "SF Pro",
            "Helvetica Neue",
            "Arial",
            "Inter",
            "Consolas",
            "Menlo",
            "Times New Roman",
            "Georgia",
        ] {
            assert!(
                cross_platform_alias_candidates(alias).is_some_and(|list| !list.is_empty()),
                "cross-platform family `{alias}` should map to alias candidates"
            );
        }
        assert_eq!(normalized_family_key("  \"Segoe UI\"  "), "segoe ui");
        assert_eq!(normalized_family_key(" 'Sans-Serif' "), "sans-serif");
    }

    #[test]
    fn specialized_generics_do_not_hijack_to_sans_serif_in_fast_path() {
        for specialized in ["cursive", "fantasy", "emoji", "ui-rounded", " 'cursive' "] {
            assert!(
                resolve_fast_candidate(specialized).is_none(),
                "fast path must not hijack `{specialized}` to a plain sans-serif candidate"
            );
        }
    }

    #[test]
    fn generic_families_resolve_when_system_fonts_exist() {
        let manager = ProGpuFontManager::new();
        if manager.get_default_font_family_name().is_empty() {
            return;
        }
        for family in [
            "sans-serif",
            "serif",
            "monospace",
            "system-ui",
            "ui-sans-serif",
            "ui-serif",
            "ui-monospace",
            "cursive",
            "fantasy",
            "emoji",
            "Segoe UI",
            "SF Pro",
            "Consolas",
            " 'sans-serif' ",
        ] {
            let resolved = manager.try_create_glyph_typeface(
                family,
                FontStyle::Normal,
                FontWeight::Normal,
                FontStretch::Normal,
            );
            assert!(resolved.is_some(), "expected `{family}` to resolve on ProGpuFontManager");
        }
        assert!(
            manager.try_get_family_typefaces("sans-serif").is_some_and(|faces| !faces.is_empty()),
            "try_get_family_typefaces should fall back through alias tables"
        );
    }

    #[test]
    fn typeface_simulator_preserves_face_and_honors_requested_weight_style_stretch() {
        let manager = ProGpuFontManager::new();
        let base = manager
            .try_create_glyph_typeface_from_stream(&mut &INTER[..], FontSimulations::None)
            .expect("Inter typeface from stream");
        let simulator = typeface_simulator_of(&*base)
            .expect("ProGpuTypeface should expose IPlatformTypefaceSimulator");
        let simulated = simulator
            .try_create_simulated_typeface(
                FontSimulations::Bold | FontSimulations::Oblique,
                FontStyle::Oblique,
                FontWeight::Bold,
                FontStretch::Condensed,
            )
            .expect("simulated variant created");
        assert_eq!(simulated.font_simulations(), FontSimulations::Bold | FontSimulations::Oblique);
        assert_eq!(simulated.style(), FontStyle::Oblique);
        assert_eq!(simulated.weight(), FontWeight::Bold);
        assert_eq!(simulated.stretch(), FontStretch::Condensed);
        assert_eq!(simulated.family_name(), base.family_name());
        let base_pg = ProGpuTypeface::try_get(&*base).expect("base ProGpuTypeface");
        let sim_pg = ProGpuTypeface::try_get(&*simulated).expect("simulated ProGpuTypeface");
        assert!(
            Arc::ptr_eq(base_pg.face(), sim_pg.face()),
            "simulated typeface must share underlying FontFace without copying font bytes"
        );
        assert_eq!(base_pg.coordinates().as_ref(), sim_pg.coordinates().as_ref());
    }
}
