//! The platform: its options, `use_ios`, and the registration of the
//! services of the platform.

use std::fmt;
use std::str::FromStr;

/// Represents the rendering mode for platform graphics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum IosRenderingMode {
    /// Enables EAGL rendering for iOS and tvOS. Not supported on Mac
    /// Catalyst.
    OpenGl = 1,

    /// Enables Metal rendering for all Apple targets.
    Metal,

    /// Enables Dawn (WebGPU over Metal) rendering on `CAMetalLayer` (#2419).
    /// Requires the opt-in `dawn` feature; otherwise skipped during mode resolution.
    Dawn,
}

impl IosRenderingMode {
    /// Parses a rendering mode name (case-insensitive).
    #[cfg(any(feature = "dawn", test))]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "opengl" | "gl" => Some(Self::OpenGl),
            "metal" => Some(Self::Metal),
            "dawn" | "webgpu" => Some(Self::Dawn),
            _ => None,
        }
    }
}

impl fmt::Display for IosRenderingMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            IosRenderingMode::OpenGl => "OpenGl",
            IosRenderingMode::Metal => "Metal",
            IosRenderingMode::Dawn => "Dawn",
        })
    }
}

/// The mode of a name, as `Display` writes it, in any case: what parsing
/// the name of a member of an enumeration does in the reference. An
/// addition of the port, for an application that reads the modes from its
/// environment.
impl FromStr for IosRenderingMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            name if name.eq_ignore_ascii_case("OpenGl") => Ok(IosRenderingMode::OpenGl),
            name if name.eq_ignore_ascii_case("Metal") => Ok(IosRenderingMode::Metal),
            name if name.eq_ignore_ascii_case("Dawn") => Ok(IosRenderingMode::Dawn),
            name => Err(format!("Requested value '{name}' was not found.")),
        }
    }
}

/// iOS backend options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IosPlatformOptions {
    /// The rendering modes with fallbacks. The first element has the
    /// highest priority. The default value is Metal, then OpenGL.
    ///
    /// The platform fails to start when no value could be applied.
    pub rendering_mode: Vec<IosRenderingMode>,

    /// Gets or sets whether rendering follows the display refresh rate, up to 120 Hz on ProMotion
    /// displays. The default value is true.
    ///
    /// On iPhone, rates above 60 Hz also need CADisableMinimumFrameDurationOnPhone set to true in
    /// the app's Info.plist. Set this to false to keep the system's default rate, for example if
    /// the app can't sustain high frame rates.
    pub enable_high_refresh_rate: bool,
}

impl Default for IosPlatformOptions {
    fn default() -> Self {
        Self { rendering_mode: vec![IosRenderingMode::Metal, IosRenderingMode::OpenGl], enable_high_refresh_rate: true }
    }
}

/// Walks the rendering modes of the options and returns the graphics of
/// the first one that can be created.
///
/// `try_create` answers for one mode. The errors are the messages the
/// platform fails with.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn initialize_graphics_with<T>(
    opts: &IosPlatformOptions,
    try_create: impl Fn(IosRenderingMode) -> Option<T>,
) -> Result<T, String> {
    if opts.rendering_mode.is_empty() {
        return Err("IosPlatformOptions.rendering_mode must not be empty or null".to_string());
    }

    for rendering_mode in &opts.rendering_mode {
        if let Some(graphics) = try_create(*rendering_mode) {
            return Ok(graphics);
        }
    }

    let modes: Vec<String> = opts.rendering_mode.iter().map(ToString::to_string).collect();
    Err(format!(
        "IosPlatformOptions.rendering_mode has a value of \"{}\", but no options were applied.",
        modes.join(", ")
    ))
}

#[cfg(target_os = "ios")]
pub use uikit::{register_memory_trim_hook, Platform};
/// Standalone iOS platform alias (`IosPlatform::new(options)`).
#[cfg(target_os = "ios")]
pub type IosPlatform = Platform;

#[cfg(target_os = "ios")]
mod uikit {
    use super::{initialize_graphics_with, IosPlatformOptions, IosRenderingMode};
    use crate::activatable_lifetime::ActivatableLifetime;
    use crate::dispatcher_impl::DispatcherImpl;
    use crate::display_link_timer::DisplayLinkTimer;
    use crate::eagl::EaglPlatformGraphics;
    use crate::ferro_app_delegate::IFerroAppDelegate;
    use crate::image_fetcher::IosImageFetcher;
    use crate::ios_screens::IosScreens;
    use crate::metal::MetalPlatformGraphics;
    use crate::platform_settings::PlatformSettings;
    use crate::stubs::{CursorFactoryStub, PlatformIconLoaderStub, WindowingPlatformStub};
    use ferroui_graphics_contracts::platform::IPlatformGraphics;
    use ferroui_platform_core::rendering::{IRenderLoop, IRenderTimer, RenderLoop};
    use ferroui_platform_core::threading::Dispatcher;
    use ferroui_platform_core::{FerroLocator, LocatorExtensions};
    use ferroui_rendering_contracts::media::imaging::{set_platform_image_fetcher, IImageFetcher};
    use ferroui_rendering_contracts::platform::{
        render_interface_supports_dawn, render_interface_supports_open_gl, MemoryTrimLevel,
    };
    use ferroui_windowing_contracts::input::platform::{KeyGestureFormatInfo, PlatformHotkeyConfiguration};
    use ferroui_windowing_contracts::platform::{
        IActivatableLifetime, ICursorFactory, IPlatformAccessibilitySettings, IPlatformIconLoader, IPlatformSettings,
        IScreenImpl, IWindowingPlatform,
    };
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::{Arc, RwLock};

    static MEMORY_TRIM_HOOK: RwLock<Option<fn(MemoryTrimLevel)>> = RwLock::new(None);

    /// Registers a process-wide memory-trim callback invoked on UIKit memory warnings
    /// and background transitions (used by `ferroui-platform-integration` to forward
    /// to `Compositor::request_memory_trim`).
    pub fn register_memory_trim_hook(hook: Option<fn(MemoryTrimLevel)>) {
        if let Ok(mut slot) = MEMORY_TRIM_HOOK.write() {
            *slot = hook;
        }
    }

    #[derive(Default)]
    struct PlatformState {
        options: Option<Rc<IosPlatformOptions>>,
        graphics: Option<Arc<dyn IPlatformGraphics>>,
        /// The graphics again when they are those of EAGL: what the
        /// reference finds by testing the type of the graphics.
        eagl_graphics: Option<Arc<EaglPlatformGraphics>>,
        /// The rendering mode the graphics are of.
        rendering_mode: Option<IosRenderingMode>,
        timer: Option<Arc<DisplayLinkTimer>>,
        settings: Option<Rc<PlatformSettings>>,
        screens: Option<Rc<dyn IScreenImpl>>,
        windowing_platform: Option<Rc<dyn IWindowingPlatform>>,
        cursor_factory: Option<Rc<dyn ICursorFactory>>,
        icon_loader: Option<Rc<dyn IPlatformIconLoader>>,
    }

    ferroui_platform_core::ferro_thread_local! {
        /// The state of the platform: what the reference keeps in static
        /// fields. The platform is registered on the main thread, and its
        /// state is read there.
        static STATE: RefCell<PlatformState> = RefCell::new(PlatformState::default());
    }

    /// The standalone iOS platform.
    pub struct Platform;

    impl Platform {
        /// The options the platform was registered with.
        pub fn options() -> Option<Rc<IosPlatformOptions>> {
            STATE.with(|state| state.borrow().options.clone())
        }

        /// The graphics of the platform.
        pub fn graphics() -> Option<Arc<dyn IPlatformGraphics>> {
            STATE.with(|state| state.borrow().graphics.clone())
        }

        /// The graphics of the platform when they are those of OpenGL ES
        /// over EAGL.
        pub(crate) fn eagl_graphics() -> Option<Arc<EaglPlatformGraphics>> {
            STATE.with(|state| state.borrow().eagl_graphics.clone())
        }

        /// The rendering mode of the graphics of the platform: the first
        /// mode of the options that could be applied. An addition of the
        /// port, for an application that tests itself.
        pub fn rendering_mode() -> Option<IosRenderingMode> {
            STATE.with(|state| state.borrow().rendering_mode)
        }

        /// The render timer of the platform.
        pub fn timer() -> Option<Arc<DisplayLinkTimer>> {
            STATE.with(|state| state.borrow().timer.clone())
        }

        /// The settings of the platform, once the platform is registered.
        pub(crate) fn settings() -> Option<Rc<PlatformSettings>> {
            STATE.with(|state| {
                let mut state = state.borrow_mut();
                state.options.as_ref()?;
                Some(state.settings.get_or_insert_with(PlatformSettings::new).clone())
            })
        }

        /// Returns the iOS platform settings service, if initialized.
        pub fn platform_settings() -> Option<Rc<dyn IPlatformSettings>> {
            Self::settings().map(|settings| settings as Rc<dyn IPlatformSettings>)
        }

        /// Returns the iOS screens service, creating it lazily when needed without touching `FerroLocator`.
        pub fn screens() -> Rc<dyn IScreenImpl> {
            STATE.with(|state| {
                let mut state = state.borrow_mut();
                state
                    .screens
                    .get_or_insert_with(|| IosScreens::new() as Rc<dyn IScreenImpl>)
                    .clone()
            })
        }

        /// Returns the initialized iOS windowing platform stub, if registered.
        pub fn windowing_platform() -> Option<Rc<dyn IWindowingPlatform>> {
            STATE.with(|state| state.borrow().windowing_platform.clone())
        }

        /// Returns the initialized iOS cursor factory, if registered.
        pub fn cursor_factory() -> Option<Rc<dyn ICursorFactory>> {
            STATE.with(|state| state.borrow().cursor_factory.clone())
        }

        /// Returns the initialized iOS icon loader, if registered.
        pub fn icon_loader() -> Option<Rc<dyn IPlatformIconLoader>> {
            STATE.with(|state| state.borrow().icon_loader.clone())
        }

        /// Forwards a UIKit memory warning or background transition to the registered hook.
        pub(crate) fn notify_memory_trim(level: MemoryTrimLevel) {
            if let Ok(guard) = MEMORY_TRIM_HOOK.read() {
                if let Some(hook) = *guard {
                    hook(level);
                }
            }
        }

        /// Standalone entry point initializing the iOS platform with explicit options.
        pub fn new(options: IosPlatformOptions) -> Arc<dyn IPlatformGraphics> {
            Self::initialize(options)
        }

        /// Standalone entry point initializing the iOS platform with explicit options.
        pub fn initialize(options: IosPlatformOptions) -> Arc<dyn IPlatformGraphics> {
            FerroLocator::current_mutable().bind_to_self(Rc::new(options));
            Self::register_standalone(None)
        }

        /// Registers the standalone iOS platform services without requiring `ferroui-controls`
        /// or a specific renderer backend.
        ///
        /// # Panics
        /// Panics when none of the rendering modes of the options can be applied.
        pub fn register_standalone(app_delegate: Option<Rc<dyn IFerroAppDelegate>>) -> Arc<dyn IPlatformGraphics> {
            let options =
                FerroLocator::current().get_service::<IosPlatformOptions>().unwrap_or_default();

            let (graphics, eagl_graphics, rendering_mode) = Self::initialize_graphics(&options);
            // The timer reads the options of the platform.
            STATE.with(|state| state.borrow_mut().options = Some(options.clone()));
            let timer = match Self::timer() {
                Some(timer) => timer,
                None => DisplayLinkTimer::new(),
            };

            STATE.with(|state| {
                let mut state = state.borrow_mut();
                state.options = Some(options);
                state.graphics = Some(graphics.clone());
                state.eagl_graphics = eagl_graphics;
                state.rendering_mode = Some(rendering_mode);
                state.timer = Some(timer.clone());
            });

            Dispatcher::initialize_ui_thread_dispatcher(DispatcherImpl::instance());

            let cursor_factory: Rc<dyn ICursorFactory> = Rc::new(CursorFactoryStub);
            let windowing_platform: Rc<dyn IWindowingPlatform> = Rc::new(WindowingPlatformStub);
            let icon_loader: Rc<dyn IPlatformIconLoader> = Rc::new(PlatformIconLoaderStub);
            let render_timer: Arc<dyn IRenderTimer> = timer;
            let render_loop: Arc<dyn IRenderLoop> = RenderLoop::from_timer(render_timer);

            STATE.with(|state| {
                let mut state = state.borrow_mut();
                state.windowing_platform = Some(windowing_platform.clone());
                state.cursor_factory = Some(cursor_factory.clone());
                state.icon_loader = Some(icon_loader.clone());
            });

            let locator = FerroLocator::current_mutable();
            locator
                .bind::<Arc<dyn IPlatformGraphics>>()
                .to_constant(Rc::new(graphics.clone()))
                .bind::<dyn ICursorFactory>()
                .to_constant(cursor_factory)
                .bind::<dyn IWindowingPlatform>()
                .to_constant(windowing_platform)
                .bind::<dyn IPlatformSettings>()
                .to_lazy(|| Platform::settings().map(|settings| settings as Rc<dyn IPlatformSettings>))
                .bind::<dyn IPlatformAccessibilitySettings>()
                .to_lazy(|| Platform::settings().map(|settings| settings as Rc<dyn IPlatformAccessibilitySettings>))
                .bind::<dyn IPlatformIconLoader>()
                .to_constant(icon_loader)
                .bind::<dyn IScreenImpl>()
                .to_lazy(|| Some(Platform::screens()))
                .bind_to_self(Rc::new(PlatformHotkeyConfiguration::apple()))
                .bind_to_self(Rc::new(KeyGestureFormatInfo::apple()))
                .bind::<Arc<dyn IRenderLoop>>()
                .to_constant(Rc::new(render_loop));

            // The session of the `http:` and `https:` images, made by the first one (#1906).
            set_platform_image_fetcher(|| Some(Rc::new(IosImageFetcher::new()) as Rc<dyn IImageFetcher>));

            if let Some(app_delegate) = app_delegate {
                let lifetime: Rc<dyn IActivatableLifetime> = ActivatableLifetime::new(&*app_delegate);
                locator.bind::<dyn IActivatableLifetime>().to_constant(lifetime);
            }

            // Observe iOS memory warnings & background transitions globally so embedded `FerroView`
            // apps (without `FerroAppDelegate`) still reclaim GPU/text caches under memory pressure.
            static MEMORY_OBSERVERS: std::sync::OnceLock<()> = std::sync::OnceLock::new();
            MEMORY_OBSERVERS.get_or_init(|| {
                use block2::RcBlock;
                use objc2_foundation::{NSNotification, NSNotificationCenter};
                use objc2_ui_kit::{
                    UIApplicationDidEnterBackgroundNotification, UIApplicationDidReceiveMemoryWarningNotification,
                };
                let center = NSNotificationCenter::defaultCenter();
                // SAFETY: notification name constants come from UIKit; the blocks live for the
                // process lifetime and only invoke the thread-safe memory trim hook.
                unsafe {
                    let mem_block = RcBlock::new(|_note: std::ptr::NonNull<NSNotification>| {
                        Platform::notify_memory_trim(MemoryTrimLevel::Critical);
                    });
                    let _ = center.addObserverForName_object_queue_usingBlock(
                        Some(UIApplicationDidReceiveMemoryWarningNotification),
                        None,
                        None,
                        &mem_block,
                    );
                    let bg_block = RcBlock::new(|_note: std::ptr::NonNull<NSNotification>| {
                        Platform::notify_memory_trim(MemoryTrimLevel::Background);
                    });
                    let _ = center.addObserverForName_object_queue_usingBlock(
                        Some(UIApplicationDidEnterBackgroundNotification),
                        None,
                        None,
                        &bg_block,
                    );
                }
            });

            graphics
        }

        /// The graphics of the first mode of the options that can be
        /// created, the graphics of EAGL again when they are those, and the
        /// mode.
        fn initialize_graphics(
            opts: &IosPlatformOptions,
        ) -> (Arc<dyn IPlatformGraphics>, Option<Arc<EaglPlatformGraphics>>, IosRenderingMode) {
            let graphics = initialize_graphics_with(opts, |rendering_mode| match rendering_mode {
                IosRenderingMode::OpenGl if !render_interface_supports_open_gl() => None,
                IosRenderingMode::OpenGl => EaglPlatformGraphics::try_create().map(|eagl_graphics| {
                    let graphics: Arc<dyn IPlatformGraphics> = eagl_graphics.clone();
                    (graphics, Some(eagl_graphics), rendering_mode)
                }),
                IosRenderingMode::Metal => MetalPlatformGraphics::try_create().map(|metal_graphics| {
                    let graphics: Arc<dyn IPlatformGraphics> = metal_graphics;
                    (graphics, None, rendering_mode)
                }),
                IosRenderingMode::Dawn if !render_interface_supports_dawn() => None,
                IosRenderingMode::Dawn => {
                    #[cfg(feature = "dawn")]
                    {
                        crate::dawn::IosDawnSupport::try_initialize(None, None, None).map(|dawn_graphics| {
                            let graphics: Arc<dyn IPlatformGraphics> = dawn_graphics;
                            (graphics, None, rendering_mode)
                        })
                    }
                    #[cfg(not(feature = "dawn"))]
                    {
                        None
                    }
                }
            });
            match graphics {
                Ok(graphics) => graphics,
                Err(message) => panic!("{message}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests of this file.
    use super::*;

    #[test]
    fn the_default_options_are_those_of_the_reference() {
        let options = IosPlatformOptions::default();
        assert_eq!(options.rendering_mode, vec![IosRenderingMode::Metal, IosRenderingMode::OpenGl]);
    }

    #[test]
    fn the_modes_have_the_values_of_the_reference() {
        assert_eq!(1, IosRenderingMode::OpenGl as i32);
        assert_eq!(2, IosRenderingMode::Metal as i32);
        assert_eq!(3, IosRenderingMode::Dawn as i32);
    }

    #[test]
    fn the_first_mode_that_can_be_created_is_used() {
        let options = IosPlatformOptions {
            rendering_mode: vec![IosRenderingMode::OpenGl, IosRenderingMode::Metal],
            ..IosPlatformOptions::default()
        };
        let graphics =
            initialize_graphics_with(&options, |mode| (mode == IosRenderingMode::Metal).then_some("metal"));
        assert_eq!(Ok("metal"), graphics);

        let graphics = initialize_graphics_with(&IosPlatformOptions::default(), |mode| Some(mode.to_string()));
        assert_eq!(Ok("Metal".to_string()), graphics);
    }

    #[test]
    fn a_mode_is_parsed_from_its_name_in_any_case() {
        assert_eq!(Ok(IosRenderingMode::OpenGl), "OpenGl".parse());
        assert_eq!(Ok(IosRenderingMode::OpenGl), " opengl ".parse());
        assert_eq!(Ok(IosRenderingMode::Metal), "METAL".parse());
        assert_eq!(Ok(IosRenderingMode::Dawn), "dawn".parse());
        assert_eq!(Some(IosRenderingMode::Dawn), IosRenderingMode::parse("webgpu"));
        assert_eq!(Err("Requested value 'Vulkan' was not found.".to_string()), "Vulkan".parse::<IosRenderingMode>());
        for mode in [IosRenderingMode::OpenGl, IosRenderingMode::Metal, IosRenderingMode::Dawn] {
            assert_eq!(Ok(mode), mode.to_string().parse());
        }
    }

    #[test]
    fn no_mode_is_an_error() {
        let options = IosPlatformOptions { rendering_mode: Vec::new(), ..IosPlatformOptions::default() };
        let graphics = initialize_graphics_with(&options, |_| Some(()));
        assert_eq!(Err("IosPlatformOptions.rendering_mode must not be empty or null".to_string()), graphics);
    }

    #[test]
    fn modes_of_which_none_applies_are_an_error_that_names_them() {
        let graphics = initialize_graphics_with(&IosPlatformOptions::default(), |_| None::<()>);
        assert_eq!(
            Err("IosPlatformOptions.rendering_mode has a value of \"Metal, OpenGl\", but no options were applied."
                .to_string()),
            graphics
        );
    }
}
