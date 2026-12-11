//! The headless API (docs/c-abi.md, section 25; #2042): an application without a window server,
//! rendered deterministically, driven step by step by a test.
//!
//! [`ferro_headless_init`] sets the framework up on the calling thread on the headless platform,
//! as [`ferro_app_init_hosted`](crate::ferro_app_init_hosted) does on the platform of the system:
//! no loop runs, the test drives the thread. Everything that reaches the pixels is fixed, so the
//! same steps give the same pixels on macOS, Windows and Linux:
//!
//! - Skia rasterises on the CPU, one pixel per unit unless a window is scaled;
//! - the embedded Inter family is the default font, and text is drawn as the outlines of its glyphs
//!   (the integer coordinates of the font on every platform) by Skia's own rasteriser, never as the
//!   glyph masks of the font scaler of the system (`ferroui_skia::set_text_as_outlines`);
//! - text is antialiased in grey, unhinted, with a fixed contrast and gamma and the baseline on the
//!   pixel grid;
//! - the theme variant and the accent colour are the ones given, never the system's;
//! - the clock is manual: frames render when the test asks, and animations and the time of input
//!   events follow a time the test advances.
//!
//! `FERROUI_HEADLESS=1` with [`ferro_app_run`](crate::ferro_app_run) takes the same setup with the
//! light theme and the default accent, under the loop and the clock of the machine.
//!
//! The calls are a group of their own (`headless`, docs/c-abi.md, section 17): a library for one
//! application has them only when its manifest asks for the group, and a library built without
//! the feature `headless` answers them with [`FERRO_NOT_SUPPORTED`].

use crate::error::{status, Error, Result};
use crate::thread;
use crate::{FerroStatus, FERRO_INVALID_ARGUMENT};

/// [`ferro_headless_init`]: the light theme variant.
pub const FERRO_THEME_LIGHT: i32 = 0;
/// [`ferro_headless_init`]: the dark theme variant.
pub const FERRO_THEME_DARK: i32 = 1;
/// [`ferro_headless_init`]: the accent colour of the headless platform when `0` is given,
/// `0xFF0078D7` (ARGB).
pub const FERRO_HEADLESS_ACCENT: i64 = 0xFF00_78D7;

/// Sets the framework up on the calling thread on the headless platform, for tests and for
/// rendering without a window server: makes it the UI thread ([`ferro_init`](crate::ferro_init)),
/// sets the application up with the Fluent theme in the variant `theme` ([`FERRO_THEME_LIGHT`] or
/// [`FERRO_THEME_DARK`]) and the accent colour `accent` (`0xAARRGGBB`; `0` is
/// [`FERRO_HEADLESS_ACCENT`]), and returns. No loop runs: the caller creates windows, shows them
/// ([`ferro_show`](crate::ferro_show)), runs the queued work ([`ferro_run_jobs`](crate::ferro_run_jobs)),
/// renders frames and advances the clock with the calls of the headless API.
///
/// Rendering is deterministic (docs/c-abi.md, section 25.2): the same steps give the same pixels
/// on every machine. Once per process, and not after [`ferro_app_run`](crate::ferro_app_run) or
/// [`ferro_app_init_hosted`](crate::ferro_app_init_hosted) ([`FERRO_INVALID_STATE`](crate::FERRO_INVALID_STATE)).
/// [`FERRO_NOT_SUPPORTED`](crate::FERRO_NOT_SUPPORTED) in a library built without the feature
/// `headless`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_headless_init(theme: i32, accent: i64) -> FerroStatus {
    status(|| {
        if theme != FERRO_THEME_LIGHT && theme != FERRO_THEME_DARK {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{theme} is not a theme variant")));
        }
        if !(0..=0xFFFF_FFFF).contains(&accent) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{accent:#x} is not a colour (0xAARRGGBB)")));
        }
        let accent = if accent == 0 { FERRO_HEADLESS_ACCENT } else { accent };
        thread::init()?;
        imp::init(theme, accent)
    })
}

#[cfg(all(feature = "headless", not(target_os = "android")))]
pub(crate) use imp::deterministic_builder;

/// The headless platform.
#[cfg(all(feature = "headless", not(target_os = "android")))]
mod imp {
    use super::FERRO_THEME_DARK;
    use crate::error::{Error, Result};
    use ferroui_base::media::{
        BaselinePixelAlignment, Color, FontManagerOptions, TextHintingMode, TextRenderingMode,
    };
    use ferroui_base::platform::{DefaultPlatformSettings, IPlatformSettings, PlatformColorValues, PlatformThemeVariant};
    use ferroui_base::styling::ThemeVariant;
    use ferroui_base::FerroLocator;
    use ferroui_controls::{AppBuilder, Application};
    use ferroui_fonts_inter::AppBuilderExtension;
    use ferroui_headless::{FerroHeadlessPlatform, FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
    use ferroui_skia::{SkiaApplicationExtensions, TextRenderingOverride};
    use std::rc::Rc;

    /// The builder of a deterministic headless application (docs/c-abi.md, section 25.2): Skia on
    /// the CPU, the embedded Inter family as the default font, text drawn as outlines, unhinted,
    /// antialiased in grey with a fixed contrast and gamma, and the theme variant and accent given
    /// (`theme` is a checked `FERRO_THEME_*`, `accent` a checked `0xAARRGGBB`).
    pub(crate) fn deterministic_builder(builder: &AppBuilder, theme: i32, accent: i64) -> AppBuilder {
        // Text: the outlines of the glyphs filled by Skia, not the masks of the font scaler of the
        // system, and the same edging, hinting, contrast, gamma and baseline on every surface.
        ferroui_skia::set_text_as_outlines(true);
        ferroui_skia::set_text_rendering_override(TextRenderingOverride {
            text_contrast: Some(0.0),
            text_gamma: Some(1.0),
            text_rendering_mode: Some(TextRenderingMode::Antialias),
            text_hinting_mode: Some(TextHintingMode::None),
            baseline_pixel_alignment: Some(BaselinePixelAlignment::Aligned),
        });

        let dark = theme == FERRO_THEME_DARK;
        let colors = PlatformColorValues::new()
            .with_theme_variant(if dark { PlatformThemeVariant::Dark } else { PlatformThemeVariant::Light })
            .with_accent_color1(Color::from_uint32(accent as u32));
        builder
            .use_skia()
            .use_headless(FerroHeadlessPlatformOptions {
                use_headless_drawing: false,
                ..FerroHeadlessPlatformOptions::default()
            })
            .with_inter_font()
            .with(Rc::new(FontManagerOptions {
                default_family_name: Some("fonts:Inter#Inter".into()),
                ..FontManagerOptions::default()
            }))
            // The colours of the platform are the ones given, never the system's.
            .after_platform_services_setup(move |_| {
                let settings = Rc::new(DefaultPlatformSettings::new());
                settings.set_color_values(colors);
                let settings: Rc<dyn IPlatformSettings> = settings;
                FerroLocator::current_mutable().bind::<dyn IPlatformSettings>().to_constant(settings);
            })
            .after_setup(move |builder| {
                if let Some(application) = builder.instance() {
                    let variant = if dark { ThemeVariant::dark() } else { ThemeVariant::light() };
                    application.set_requested_theme_variant(Some(variant));
                }
            })
    }

    /// `ferro_headless_init` on the UI thread: the host-driven mode on the headless platform, with
    /// the manual clock.
    pub(super) fn init(theme: i32, accent: i64) -> Result<()> {
        crate::app::begin_headless()?;
        // Before the platform starts its render timer: frames render when the test asks.
        FerroHeadlessPlatform::use_manual_time();
        let builder = deterministic_builder(&AppBuilder::configure::<Application>(), theme, accent).setup_without_starting();
        let Some(application) = builder.instance() else {
            crate::app::abort_hosted();
            return Err(Error::new(crate::FERRO_ERROR, "the application was not set up"));
        };
        application.styles().add(crate::app::theme().as_style());
        Ok(())
    }
}

/// A library built without the feature `headless`.
#[cfg(not(all(feature = "headless", not(target_os = "android"))))]
mod imp {
    use crate::error::{Error, Result};

    pub(super) fn init(_theme: i32, _accent: i64) -> Result<()> {
        Err(Error::new(crate::FERRO_NOT_SUPPORTED, "this library is built without the feature `headless`"))
    }
}

/// The checks of the calls that need the headless mode.
#[allow(dead_code)]
pub(crate) fn check_headless() -> Result<()> {
    thread::check()?;
    if !crate::app::is_headless() {
        return Err(Error::new(
            crate::FERRO_INVALID_STATE,
            "the application is not headless: call ferro_headless_init (or run with FERROUI_HEADLESS=1)",
        ));
    }
    Ok(())
}
