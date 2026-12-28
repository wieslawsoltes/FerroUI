//! Official Blood programming language (`https://blood-lang.org/`) WOFF2 web fonts loaded through
//! `ferroui-fonts-web` (`WebFontCollection` + `@font-face` + Brotli WOFF2 decoding).
//!
//! All ten font files are redistributed under the SIL Open Font License 1.1 (`OFL-1.1`):
//! - **Anton** (`anton.woff2`) — hero wordmark (`--bs-wordmark`)
//! - **OpenMono Cond** (`openmono-cond-500.woff2`) — condensed editorial headings (`--bs-head-face`)
//! - **OpenMono Kinky** (`openmono-kinky-400.woff2`, `openmono-kinky-400i.woff2`,
//!   `openmono-brand-500.woff2`, `openmono-brand-700.woff2`) — primary UI & body monospace (`--bs-text`)
//! - **Open Mono** (`openmono-regular-latin.woff2`, `openmono-bold-latin.woff2`) — clean monospace fallback
//! - **IBM Plex Mono** (`ibm-plex-mono-400.woff2`, `ibm-plex-mono-500.woff2`) — technical code & telemetry

use ferroui_base::media::fonts::IFontCollection;
use ferroui_base::media::FontManagerOptions;
use ferroui_base::platform::register_assets;
use ferroui_base::threading::Dispatcher;
use ferroui_controls::AppBuilder;
use ferroui_fonts_web::{AppBuilderExtension as WebFontsAppBuilderExtension, WebFontCollection};
use ferroui_fonts_web_core::loading::{FontFaceId, FontFaceSetLoadStatus};
use ferroui_fonts_web_core::matching::{FontMatchRequest, FontStyleRequest};
use std::rc::Rc;
use std::sync::Once;
use std::time::{Duration, Instant};

/// Assembly name under which the embedded Blood WOFF2 web fonts are registered (`ferres://FerroUI.Themes.Blood/...`).
pub const ASSEMBLY_NAME: &str = "FerroUI.Themes.Blood";

/// Hero display wordmark font family (`--bs-wordmark` on `blood-lang.org`).
pub const BLOOD_WORDMARK_FONT_FAMILY: &str = "fonts:WebFonts#Anton, fonts:WebFonts#OpenMono Cond";

/// Condensed editorial section heading font family (`--bs-head-face` on `blood-lang.org`).
pub const BLOOD_HEADING_FONT_FAMILY: &str = "fonts:WebFonts#OpenMono Cond, fonts:WebFonts#OpenMono Kinky";

/// Default UI & body font family (`--bs-text` on `blood-lang.org`).
pub const BLOOD_UI_FONT_FAMILY: &str =
    "fonts:WebFonts#OpenMono Kinky, fonts:WebFonts#Open Mono, fonts:WebFonts#IBM Plex Mono";

/// Technical code / telemetry font family.
pub const BLOOD_MONO_FONT_FAMILY: &str = "fonts:WebFonts#IBM Plex Mono, fonts:WebFonts#Open Mono";

/// Exact `@font-face` stylesheet matching `https://blood-lang.org/`, resolving every WOFF2 face
/// from the crate's embedded `ferres://` assets through `ferroui-fonts-web`.
pub const BLOOD_WEB_FONT_CSS: &str = r#"
@font-face {
  font-family: "Anton";
  font-style: normal;
  font-weight: 400;
  font-display: swap;
  src: url("ferres://FerroUI.Themes.Blood/Fonts/anton.woff2") format("woff2");
}
@font-face {
  font-family: "OpenMono Cond";
  font-style: normal;
  font-weight: 500;
  font-display: swap;
  src: url("ferres://FerroUI.Themes.Blood/Fonts/openmono-cond-500.woff2") format("woff2");
}
@font-face {
  font-family: "OpenMono Kinky";
  font-style: normal;
  font-weight: 400;
  font-display: swap;
  src: url("ferres://FerroUI.Themes.Blood/Fonts/openmono-kinky-400.woff2") format("woff2");
}
@font-face {
  font-family: "OpenMono Kinky";
  font-style: italic;
  font-weight: 400;
  font-display: swap;
  src: url("ferres://FerroUI.Themes.Blood/Fonts/openmono-kinky-400i.woff2") format("woff2");
}
@font-face {
  font-family: "OpenMono Kinky";
  font-style: normal;
  font-weight: 500;
  font-display: swap;
  src: url("ferres://FerroUI.Themes.Blood/Fonts/openmono-brand-500.woff2") format("woff2");
}
@font-face {
  font-family: "OpenMono Kinky";
  font-style: normal;
  font-weight: 700;
  font-display: swap;
  src: url("ferres://FerroUI.Themes.Blood/Fonts/openmono-brand-700.woff2") format("woff2");
}
@font-face {
  font-family: "Open Mono";
  font-style: normal;
  font-weight: 400;
  font-display: swap;
  src: url("ferres://FerroUI.Themes.Blood/Fonts/openmono-regular-latin.woff2") format("woff2");
}
@font-face {
  font-family: "Open Mono";
  font-style: normal;
  font-weight: 500 700;
  font-display: swap;
  src: url("ferres://FerroUI.Themes.Blood/Fonts/openmono-bold-latin.woff2") format("woff2");
}
@font-face {
  font-family: "IBM Plex Mono";
  font-style: normal;
  font-weight: 400;
  font-display: swap;
  src: url("ferres://FerroUI.Themes.Blood/Fonts/ibm-plex-mono-400.woff2") format("woff2");
}
@font-face {
  font-family: "IBM Plex Mono";
  font-style: normal;
  font-weight: 500;
  font-display: swap;
  src: url("ferres://FerroUI.Themes.Blood/Fonts/ibm-plex-mono-500.woff2") format("woff2");
}
"#;

/// Registers the ten embedded `blood-lang.org` WOFF2 files with FerroUI's asset loader once per process.
pub fn register_font_assets() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        register_assets(
            ASSEMBLY_NAME,
            &[
                ("/Fonts/anton.woff2", include_bytes!("Fonts/anton.woff2")),
                ("/Fonts/openmono-cond-500.woff2", include_bytes!("Fonts/openmono-cond-500.woff2")),
                ("/Fonts/openmono-kinky-400.woff2", include_bytes!("Fonts/openmono-kinky-400.woff2")),
                ("/Fonts/openmono-kinky-400i.woff2", include_bytes!("Fonts/openmono-kinky-400i.woff2")),
                ("/Fonts/openmono-brand-500.woff2", include_bytes!("Fonts/openmono-brand-500.woff2")),
                ("/Fonts/openmono-brand-700.woff2", include_bytes!("Fonts/openmono-brand-700.woff2")),
                ("/Fonts/openmono-regular-latin.woff2", include_bytes!("Fonts/openmono-regular-latin.woff2")),
                ("/Fonts/openmono-bold-latin.woff2", include_bytes!("Fonts/openmono-bold-latin.woff2")),
                ("/Fonts/ibm-plex-mono-400.woff2", include_bytes!("Fonts/ibm-plex-mono-400.woff2")),
                ("/Fonts/ibm-plex-mono-500.woff2", include_bytes!("Fonts/ibm-plex-mono-500.woff2")),
            ],
        );
    });
}

/// Declares all Blood `@font-face` rules on `collection` (idempotently per family).
pub fn declare_blood_faces(collection: &WebFontCollection) -> Vec<FontFaceId> {
    register_font_assets();
    if collection
        .font_families()
        .iter()
        .any(|f| f.name().to_ascii_lowercase().contains("openmono kinky"))
    {
        return Vec::new();
    }
    collection.add_style_sheet(BLOOD_WEB_FONT_CSS)
}

/// Declares Blood's web font stylesheet on [`WebFontCollection::current`].
pub fn register_blood_fonts() -> Rc<WebFontCollection> {
    let collection = WebFontCollection::current();
    let _ = declare_blood_faces(&collection);
    collection
}

/// Starts decoding every Blood WOFF2 web font face on `collection` and pumps the UI dispatcher
/// briefly so all faces are decoded and ready on the very first rendered frame (preventing fallback
/// font flicker in desktop apps and guaranteeing deterministic web-font glyphs in headless captures).
pub fn preload_blood_fonts(collection: &WebFontCollection) {
    let requests: &[(&str, f32, FontStyleRequest)] = &[
        ("Anton", 400.0, FontStyleRequest::Normal),
        ("OpenMono Cond", 500.0, FontStyleRequest::Normal),
        ("OpenMono Kinky", 400.0, FontStyleRequest::Normal),
        ("OpenMono Kinky", 400.0, FontStyleRequest::Italic),
        ("OpenMono Kinky", 500.0, FontStyleRequest::Normal),
        ("OpenMono Kinky", 700.0, FontStyleRequest::Normal),
        ("Open Mono", 400.0, FontStyleRequest::Normal),
        ("Open Mono", 700.0, FontStyleRequest::Normal),
        ("IBM Plex Mono", 400.0, FontStyleRequest::Normal),
        ("IBM Plex Mono", 500.0, FontStyleRequest::Normal),
    ];
    for &(family, weight, style) in requests {
        let req = FontMatchRequest { weight, width: 100.0, style };
        let _ = collection.load(family, &req, "Blood 0123456789");
    }

    // `WebFontCollection` decodes WOFF2 + Brotli on worker threads and posts installation back
    // to the UI thread via `DispatcherTimer::run_once(Duration::ZERO, BACKGROUND)`. Pump the
    // dispatcher and pending slices until every face finishes (typically < 15 ms for 260 KiB).
    let deadline = Instant::now() + Duration::from_secs(3);
    let dispatcher = Dispatcher::ui_thread();
    while collection.status() == FontFaceSetLoadStatus::Loading && Instant::now() < deadline {
        collection.run_pending_work();
        dispatcher.run_jobs(None);
        if collection.status() != FontFaceSetLoadStatus::Loading {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    collection.run_pending_work();
    dispatcher.run_jobs(None);
}

/// Registers and eagerly decodes all Blood WOFF2 web fonts on [`WebFontCollection::current`].
pub fn register_and_preload_blood_fonts() -> Rc<WebFontCollection> {
    let collection = register_blood_fonts();
    preload_blood_fonts(&collection);
    collection
}

/// `AppBuilder` extension installing Blood's bundled `blood-lang.org` WOFF2 web fonts.
pub trait BloodAppBuilderExtension {
    /// Registers Blood's WOFF2 web fonts through `ferroui-fonts-web` and sets
    /// `OpenMono Kinky` (with `Open Mono` and `IBM Plex Mono` fallbacks) as the default font family.
    fn with_blood_fonts(&self) -> AppBuilder;
}

impl BloodAppBuilderExtension for AppBuilder {
    fn with_blood_fonts(&self) -> AppBuilder {
        register_font_assets();
        self.with_web_fonts(|collection| {
            let _ = declare_blood_faces(collection);
            preload_blood_fonts(collection);
        })
        .with(Rc::new(FontManagerOptions {
            default_family_name: Some(BLOOD_UI_FONT_FAMILY.into()),
            ..FontManagerOptions::default()
        }))
    }
}
