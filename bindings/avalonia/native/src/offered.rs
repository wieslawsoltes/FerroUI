//! What an application is given by its name: the window systems, the renderers, the themes and the fonts of the library.
//!
//! FerroUI starts with those that were offered before ([`crate::backend::ferro_avalonia_init_backend`]), and nothing else names one. The shared
//! library offers all it has when .NET asks for its table of functions ([`all`]). A program the library is linked into has no table: it calls the
//! function of each one it uses (`ferro_avalonia_offer_<kind>_<name>`), and the linker leaves out the others with all they need. Each of these
//! functions is there on every system; for what a library has not, it offers nothing.

use crate::backend::*;
use crate::beside::Controls;
use ferroui_base::platform::IPlatformRenderInterface;
use ferroui_base::TypeInfo;
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_controls::{AppBuilder, Application};
use ferroui_markup_xaml::xaml_il::runtime::compiled::register_theme_parts_if_absent;
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, Ordering};

/// What a window system may ask for.
pub(crate) struct Wanted {
    /// Whether nothing is drawn: a platform without a screen has a renderer that does nothing then.
    pub is_not_drawn: bool,
    /// The options of the platform without a screen, 0 for none.
    pub headless_options: FerroHandle,
}

/// A window system (`FERRO_WINDOWING_*`).
pub(crate) struct Windowing {
    pub number: i32,
    pub used_by: fn(AppBuilder, &Wanted) -> Result<AppBuilder, FerroStatus>,
}

/// A renderer (`FERRO_RENDERER_*`), with what shapes text for it.
pub(crate) struct Renderer {
    /// The numbers that ask for it.
    pub numbers: &'static [i32],
    pub used_by: fn(AppBuilder) -> AppBuilder,
    /// Makes one for another thread, which makes and reads bitmaps with it.
    pub on_thread: fn() -> Rc<dyn IPlatformRenderInterface>,
}

/// A theme (`FERRO_THEME_*`).
pub(crate) struct Theme {
    pub number: i32,
    /// Its class, and those of what only this theme has.
    pub classes: &'static [&'static TypeInfo],
    /// Has FerroUI know how they are made, also without the tables of types.
    entered: fn(),
}

impl Theme {
    /// Its class, which can be made from now on.
    pub(crate) fn class(&self) -> &'static TypeInfo {
        (self.entered)();
        self.classes[0]
    }

    /// One of its classes, by its name.
    pub(crate) fn class_named(&self, name: &[u8]) -> Option<&'static TypeInfo> {
        let class = self.classes.iter().copied().find(|class| class.name().as_bytes() == name)?;
        (self.entered)();
        Some(class)
    }
}

/// A theme that is applied as a whole: without the tables of types its constructor applies the units that are registered.
macro_rules! whole {
    ($number:expr, $theme:ident :: $class:ident) => {
        Theme {
            number: $number,
            classes: &[$theme::$class::TYPE],
            entered: || {
                TypeInfo::register_constructor::<$theme::$class>();
                register_theme_parts_if_absent($theme::compiled_xaml::THEME_CLASS, $theme::compiled_xaml::THEME_UNITS);
            },
        }
    };
}

/// Fonts an application brings with it: only one that asks for them has them ([`all`] offers none).
pub(crate) struct Fonts {
    pub used_by: fn(AppBuilder) -> AppBuilder,
}

/// Those of one kind that were offered, in that order. Nothing is taken away, and reading takes no lock: the values of properties ask here.
pub(crate) struct Offered<T: 'static>([AtomicPtr<T>; 8]);

impl<T> Offered<T> {
    const fn new() -> Self {
        Self([const { AtomicPtr::new(std::ptr::null_mut()) }; 8])
    }

    fn offer(&self, one: &'static T) {
        let here = self.0.iter().any(|place| {
            place.compare_exchange(std::ptr::null_mut(), std::ptr::from_ref(one).cast_mut(), Ordering::AcqRel, Ordering::Acquire).map_or_else(|known| std::ptr::eq(known, one), |_| true)
        });
        debug_assert!(here, "there are more of one kind than places");
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &'static T> + '_ {
        // SAFETY: only `offer` writes a place, once, with a reference that lives as long as the process.
        self.0.iter().map_while(|place| unsafe { place.load(Ordering::Acquire).as_ref() })
    }

    pub(crate) fn find(&self, is_wanted: impl Fn(&T) -> bool) -> Option<&'static T> {
        self.iter().find(|one| is_wanted(one))
    }
}

pub(crate) static WINDOWING: Offered<Windowing> = Offered::new();
pub(crate) static RENDERERS: Offered<Renderer> = Offered::new();
pub(crate) static THEMES: Offered<Theme> = Offered::new();
pub(crate) static FONTS: Offered<Fonts> = Offered::new();
pub(crate) static CONTROLS: Offered<Controls> = Offered::new();

/// The functions that offer one each, and [`all`], which calls them.
macro_rules! offers {
    ($($(#[doc = $doc:literal])* #[cfg($here:meta)] $function:ident: $kind:ident = $one:expr;)*) => {
        $($(#[doc = $doc])*
        ///
        /// Offers nothing where this library is without it. Never fails. Any thread.
        #[no_mangle]
        pub extern "C" fn $function() {
            #[cfg($here)]
            {
                static ONE: $kind::Of = $one;
                $kind::LIST.offer(&ONE);
            }
        })*

        /// Offers all this library has.
        pub(crate) fn all() {
            $($function();)*
            ferro_avalonia_offer_controls_color_picker();
        }
    };
}

/// The kinds of [`offers`]: the type and the list of each.
macro_rules! kinds {
    ($($kind:ident: $type:ident in $list:ident;)*) => {
        $(#[allow(non_snake_case, unused_imports)]
        mod $kind {
            pub(super) use super::{$list as LIST, $type as Of};
        })*
    };
}

kinds! {
    system: Windowing in WINDOWING;
    renderer: Renderer in RENDERERS;
    theme: Theme in THEMES;
}

/// The windows of macOS. An application of .NET has its name after they are set up, as from its markup: the system shows each it is given.
#[cfg(all(target_os = "macos", feature = "macos-native"))]
fn macos_native(builder: AppBuilder, _: &Wanted) -> Result<AppBuilder, FerroStatus> {
    let builder = ferroui_native::FerroNativePlatformExtensions::use_ferro_native(&builder);
    Ok(builder.after_setup(|_| {
        if let Some(application) = Application::current() {
            application.property_changed_for(Application::name_property().id(), |_| ferroui_native::FerroNativePlatform::update_application_name()).detach();
        }
    }))
}

offers! {
    /// The platform without a screen.
    #[cfg(feature = "headless")]
    ferro_avalonia_offer_windowing_headless: system = Windowing { number: FERRO_WINDOWING_HEADLESS, used_by: headless };
    /// The windows of X11.
    #[cfg(all(target_os = "linux", feature = "x11"))]
    ferro_avalonia_offer_windowing_x11: system = Windowing {
        number: FERRO_WINDOWING_X11,
        used_by: |builder, _| Ok(ferroui_x11::FerroX11PlatformExtensions::use_x11(&builder)),
    };
    /// The windows of Wayland, or of X11 where there is no compositor.
    #[cfg(all(target_os = "linux", feature = "wayland"))]
    ferro_avalonia_offer_windowing_wayland: system = Windowing {
        number: FERRO_WINDOWING_WAYLAND,
        used_by: |builder, _| Ok(ferroui_wayland::FerroWaylandPlatformExtensions::use_wayland_with_fallback(&builder)),
    };
    /// The windows of Windows.
    #[cfg(all(windows, feature = "win32"))]
    ferro_avalonia_offer_windowing_win32: system = Windowing {
        number: FERRO_WINDOWING_WIN32,
        used_by: |builder, _| Ok(ferroui_win32::Win32ApplicationExtensions::use_win32(&builder)),
    };
    /// The windows of macOS.
    #[cfg(all(target_os = "macos", feature = "macos-native"))]
    ferro_avalonia_offer_windowing_macos_native: system = Windowing {
        number: FERRO_WINDOWING_MACOS_NATIVE,
        used_by: macos_native,
    };
    /// The views of Android.
    #[cfg(all(target_os = "android", feature = "android"))]
    ferro_avalonia_offer_windowing_android: system = Windowing {
        number: FERRO_WINDOWING_ANDROID,
        used_by: |builder, _| Ok(ferroui_android::AndroidApplicationExtensions::use_android(&builder)),
    };
    /// The views of iOS.
    #[cfg(all(target_os = "ios", feature = "ios"))]
    ferro_avalonia_offer_windowing_ios: system = Windowing {
        number: FERRO_WINDOWING_IOS,
        used_by: |builder, _| Ok(ferroui_ios::IosApplicationExtensions::use_ios(&builder)),
    };
    /// The canvas of a page.
    #[cfg(all(target_arch = "wasm32", feature = "browser"))]
    ferro_avalonia_offer_windowing_browser: system = Windowing {
        number: FERRO_WINDOWING_BROWSER,
        used_by: |builder, _| Ok(ferroui_browser::BrowserAppBuilder::use_browser(&builder)),
    };
    /// The frame buffer of Linux.
    #[cfg(all(target_os = "linux", feature = "linuxfb"))]
    ferro_avalonia_offer_windowing_linux_framebuffer: system = Windowing {
        number: FERRO_WINDOWING_LINUX_FRAMEBUFFER,
        used_by: linux_framebuffer,
    };
    /// Skia, on the GPU where there is one, with HarfBuzz.
    #[cfg(feature = "skia")]
    ferro_avalonia_offer_renderer_skia: renderer = Renderer {
        numbers: &[FERRO_RENDERER_SKIA],
        used_by: |builder| shaped(ferroui_skia::SkiaApplicationExtensions::use_skia(&builder)),
        on_thread: || ferroui_skia::SkiaPlatform::create_standalone(ferroui_skia::SkiaPlatform::options().unwrap_or_default()).0,
    };
    /// Vello, with HarfBuzz.
    #[cfg(feature = "vello")]
    ferro_avalonia_offer_renderer_vello: renderer = Renderer {
        numbers: &[FERRO_RENDERER_VELLO_CPU, FERRO_RENDERER_VELLO_HYBRID, FERRO_RENDERER_VELLO_GPU],
        used_by: |builder| shaped(ferroui_vello::VelloApplicationExtensions::use_vello(&builder)),
        on_thread: || ferroui_vello::VelloPlatform::create_standalone(ferroui_vello::VelloPlatform::options().unwrap_or_default()).0,
    };
    /// ProGPU, with HarfBuzz.
    #[cfg(feature = "progpu")]
    ferro_avalonia_offer_renderer_progpu: renderer = Renderer {
        numbers: &[FERRO_RENDERER_PROGPU],
        used_by: |builder| shaped(ferroui_progpu::ProGpuApplicationExtensions::use_progpu(&builder)),
        on_thread: || ferroui_progpu::create_standalone().0,
    };
    /// ProGPU in Rust, with HarfBuzz.
    #[cfg(feature = "progpu-rust")]
    ferro_avalonia_offer_renderer_progpu_rust: renderer = Renderer {
        numbers: &[FERRO_RENDERER_PROGPU_RUST],
        used_by: |builder| shaped(ferroui_progpu_rust::ProGpuRustApplicationExtensions::use_progpu_rust(&builder)),
        on_thread: || ferroui_progpu_rust::create_standalone().0,
    };
    /// Core Graphics, with the text of the system.
    #[cfg(all(any(target_os = "macos", target_os = "ios"), feature = "quartz"))]
    ferro_avalonia_offer_renderer_quartz: renderer = Renderer {
        numbers: &[FERRO_RENDERER_QUARTZ],
        used_by: |builder| ferroui_quartz::QuartzApplicationExtensions::use_quartz(&builder),
        on_thread: || ferroui_quartz::QuartzRenderInterface::create_standalone().0,
    };
    /// Direct2D, with the text of the system.
    #[cfg(all(windows, feature = "direct2d"))]
    ferro_avalonia_offer_renderer_direct2d: renderer = Renderer {
        numbers: &[FERRO_RENDERER_DIRECT2D],
        used_by: |builder| ferroui_direct2d::Direct2DApplicationExtensions::use_direct2d(&builder),
        on_thread: || ferroui_direct2d::Direct2DRenderInterface::create_standalone().0,
    };
    /// The Fluent theme, with its palettes. In a library without the tables of types it has the units of the classes that were named before it is
    /// made (`ferro_type_<class>`).
    #[cfg(feature = "themes-fluent")]
    ferro_avalonia_offer_theme_fluent: theme = Theme {
        number: FERRO_THEME_FLUENT,
        classes: &[ferroui_themes_fluent::FluentTheme::TYPE, ferroui_themes_fluent::ColorPaletteResources::TYPE],
        entered: || {
            TypeInfo::register_constructor::<ferroui_themes_fluent::FluentTheme>();
            TypeInfo::register_constructor::<ferroui_themes_fluent::ColorPaletteResources>();
        },
    };
    /// The Simple theme.
    #[cfg(feature = "themes-simple")]
    ferro_avalonia_offer_theme_simple: theme = whole!(FERRO_THEME_SIMPLE, ferroui_themes_simple::SimpleTheme);
    /// The theme of WinUI.
    #[cfg(feature = "themes-winui")]
    ferro_avalonia_offer_theme_winui: theme = whole!(FERRO_THEME_WINUI, ferroui_themes_winui::WinUITheme);
    /// The Material theme.
    #[cfg(feature = "themes-material")]
    ferro_avalonia_offer_theme_material: theme = whole!(FERRO_THEME_MATERIAL, ferroui_themes_material::MaterialTheme);
    /// The theme of macOS.
    #[cfg(feature = "themes-macos")]
    ferro_avalonia_offer_theme_macos: theme = whole!(FERRO_THEME_MACOS, ferroui_themes_macos::MacOSTheme);
}

/// Gives the application that is made next the font Inter, which the Fluent theme writes in where it is. Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_offer_fonts_inter() {
    #[cfg(feature = "fonts-inter")]
    {
        static INTER: Fonts = Fonts { used_by: |builder| ferroui_fonts_inter::AppBuilderExtension::with_inter_font(&builder) };
        FONTS.offer(&INTER);
    }
}

/// Offers the color picker: the assembly that has its classes in .NET does so when it is loaded, before one is made. Offers nothing where this
/// library is without it. Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_offer_controls_color_picker() {
    #[cfg(feature = "color-picker")]
    {
        static COLOR_PICKER: Controls = crate::managed_palette::CONTROLS;
        CONTROLS.offer(&COLOR_PICKER);
    }
}

/// The classes the program has are entered (`ferro_type_<class>`): a Fluent theme that is made from now on has what these need. Once, after the last of
/// them; with the tables of types it does nothing. Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_classes_entered() {
    ferroui_capi::register_theme_units();
}

/// Offers what an application gets that leaves the choice to FerroUI: the window system of this system, on Linux the two that are chosen from by what
/// runs, and the renderer of [`ferro_avalonia_offer_renderer_auto`]. Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_offer_windowing_auto() {
    ferro_avalonia_offer_renderer_auto();
    ferro_avalonia_offer_windowing_win32();
    ferro_avalonia_offer_windowing_macos_native();
    ferro_avalonia_offer_windowing_android();
    ferro_avalonia_offer_windowing_ios();
    ferro_avalonia_offer_windowing_browser();
    ferro_avalonia_offer_windowing_x11();
    ferro_avalonia_offer_windowing_wayland();
}

/// Offers the renderer an application gets that asks for none: the first this library has of Skia, the one of the system, Vello and ProGPU. Never
/// fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_offer_renderer_auto() {
    if cfg!(feature = "skia") {
        ferro_avalonia_offer_renderer_skia();
    } else if cfg!(all(windows, feature = "direct2d")) {
        ferro_avalonia_offer_renderer_direct2d();
    } else if cfg!(all(any(target_os = "macos", target_os = "ios"), feature = "quartz")) {
        ferro_avalonia_offer_renderer_quartz();
    } else if cfg!(feature = "vello") {
        ferro_avalonia_offer_renderer_vello();
    } else {
        ferro_avalonia_offer_renderer_progpu_rust();
    }
}

/// The renderer with HarfBuzz for its text.
#[cfg(any(feature = "skia", feature = "vello", feature = "progpu", feature = "progpu-rust"))]
fn shaped(builder: AppBuilder) -> AppBuilder {
    ferroui_harfbuzz::HarfBuzzApplicationExtensions::use_harfbuzz(&builder)
}

#[cfg(feature = "headless")]
fn headless(builder: AppBuilder, wanted: &Wanted) -> Result<AppBuilder, FerroStatus> {
    use ferroui_headless::{FerroHeadlessPlatformOptions, SharedHeadlessOptions};
    if wanted.is_not_drawn {
        ON_THREAD.get_or_init(|| ferroui_headless::headless_render_interface);
    }
    let options = if wanted.headless_options == 0 {
        SharedHeadlessOptions::new(FerroHeadlessPlatformOptions { use_headless_drawing: wanted.is_not_drawn, ..FerroHeadlessPlatformOptions::default() })
    } else {
        crate::members_headless::options(wanted.headless_options).map_err(|fault| ferroui_capi::shim::run(|| Err(fault)))?
    };
    Ok(options.used_by(&builder))
}

#[cfg(all(target_os = "linux", feature = "linuxfb"))]
fn linux_framebuffer(builder: AppBuilder, _: &Wanted) -> Result<AppBuilder, FerroStatus> {
    use ferroui_linuxframebuffer::{output::FbdevOutput, LinuxFramebufferLifetime, LinuxFramebufferPlatformExtensions};
    use std::cell::RefCell;
    ferroui_base::ferro_thread_local! {
        static LIFETIME: RefCell<Option<Rc<LinuxFramebufferLifetime>>> = const { RefCell::new(None) };
    }
    let Ok(output) = FbdevOutput::with_format(None, None) else {
        return Err(crate::managed::not_supported("there is no frame buffer to show the application in"));
    };
    let lifetime = builder.use_linux_framebuffer(output, None);
    LIFETIME.with(|slot| *slot.borrow_mut() = Some(lifetime));
    Ok(builder)
}
