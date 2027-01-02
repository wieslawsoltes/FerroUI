//! The Android platform: its options and the standalone initialization of its services.

/// Represents the rendering mode for platform graphics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AndroidRenderingMode {
    /// The framework is rendered into a framebuffer.
    Software = 1,

    /// Enables android EGL rendering.
    Egl = 2,

    /// Enables Vulkan rendering
    Vulkan = 3,

    /// Enables Dawn (WebGPU over Vulkan / OpenGLES) rendering on `ANativeWindow` (#2421).
    /// Requires the opt-in `dawn` feature; otherwise skipped during mode resolution.
    Dawn = 4,
}

impl AndroidRenderingMode {
    /// Parses a rendering mode name (case-insensitive).
    #[cfg(any(feature = "dawn", test))]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "software" => Some(Self::Software),
            "egl" | "opengl" | "opengles" | "gles" => Some(Self::Egl),
            "vulkan" => Some(Self::Vulkan),
            "dawn" | "webgpu" => Some(Self::Dawn),
            _ => None,
        }
    }
}

impl std::fmt::Display for AndroidRenderingMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Software => "Software",
            Self::Egl => "Egl",
            Self::Vulkan => "Vulkan",
            Self::Dawn => "Dawn",
        })
    }
}

/// The options of the Android platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AndroidPlatformOptions {
    /// Gets or sets the rendering modes with fallbacks.
    /// The first element in the array has the highest priority.
    /// The default value is: [`AndroidRenderingMode::Egl`], [`AndroidRenderingMode::Software`].
    ///
    /// If the application should work on as wide a range of devices as
    /// possible, at least add [`AndroidRenderingMode::Software`] as a
    /// fallback value. The platform fails to initialize when no value was
    /// matched.
    pub rendering_mode: Vec<AndroidRenderingMode>,

    /// The web domain of the application's site (for example `example.com`), given with the
    /// fields of a form to the autofill framework (`ViewStructure.setWebDomain`), so that the
    /// autofill service can offer the passwords saved for that site. Services share credentials
    /// between an application and a site that Digital Asset Links associate (the asset
    /// statements of the application and the site's `assetlinks.json`). `None` by default.
    pub autofill_web_domain: Option<String>,
}

impl Default for AndroidPlatformOptions {
    fn default() -> Self {
        Self {
            rendering_mode: vec![AndroidRenderingMode::Egl, AndroidRenderingMode::Software],
            autofill_web_domain: None,
        }
    }
}

/// The loop over the rendering modes (`InitializeGraphics`): the graphics
/// of the first mode that initializes, `None` for the software mode.
///
/// `try_create_egl` creates the platform graphics of EGL, `try_create_vulkan`
/// those of Vulkan (`VulkanSupport`, with the [`VulkanOptions`] an
/// application registered; docs/porting/android-platform.md, section 6).
///
/// [`VulkanOptions`]: ferroui_vulkan::VulkanOptions
///
/// # Panics
/// Panics, as the reference throws, when the list is empty and when none
/// of its modes could be applied.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn initialize_graphics_core<G>(
    opts: &AndroidPlatformOptions,
    try_create_egl: &mut dyn FnMut() -> Option<G>,
    try_create_vulkan: &mut dyn FnMut() -> Option<G>,
    try_create_dawn: &mut dyn FnMut() -> Option<G>,
) -> Option<G> {
    if opts.rendering_mode.is_empty() {
        panic!("AndroidPlatformOptions.rendering_mode must not be empty or null");
    }

    for rendering_mode in &opts.rendering_mode {
        match rendering_mode {
            AndroidRenderingMode::Software => return None,
            AndroidRenderingMode::Egl => {
                if let Some(egl) = try_create_egl() {
                    return Some(egl);
                }
            }
            AndroidRenderingMode::Vulkan => {
                if let Some(vulkan) = try_create_vulkan() {
                    return Some(vulkan);
                }
            }
            AndroidRenderingMode::Dawn => {
                if let Some(dawn) = try_create_dawn() {
                    return Some(dawn);
                }
            }
        }
    }

    panic!(
        "AndroidPlatformOptions.rendering_mode has a value of \"{}\", but no options were applied.",
        opts.rendering_mode.iter().map(|mode| format!("{mode:?}")).collect::<Vec<_>>().join(", ")
    );
}

#[cfg(target_os = "android")]
pub use imp::AndroidPlatform;

#[cfg(target_os = "android")]
mod imp {
    use super::{initialize_graphics_core, AndroidPlatformOptions};
    use crate::android_dispatcher_impl::AndroidDispatcherImpl;
    use crate::android_egl::AndroidEglPlatformGraphics;
    use crate::cursor_factory::CursorFactory;
    use crate::ferro_android_application::FerroAndroidApplication;
    use crate::platform::android_drag_source::AndroidDragSource;
    use crate::platform::android_platform_settings::ApplicationSettingsContext;
    use crate::platform::{AndroidActivatableLifetime, AndroidImageFetcher, AndroidPlatformSettings};
    use crate::choreographer_timer::ChoreographerTimer;
    use crate::stubs::{PlatformIconLoaderStub, WindowingPlatformStub};
    use ferroui_platform_core::threading::Dispatcher;
    use ferroui_platform_core::{FerroLocator, LocatorExtensions};
    use ferroui_rendering_contracts::media::imaging::{set_platform_image_fetcher, IImageFetcher};
    use ferroui_rendering_contracts::platform::{
        render_interface_supports_dawn, render_interface_supports_open_gl, render_interface_supports_vulkan,
        IPlatformGraphics,
    };
    use ferroui_rendering_contracts::rendering::{IRenderLoop, IRenderTimer, RenderLoop};
    use ferroui_windowing_contracts::input::platform::{
        IPlatformDragSource, KeyGestureFormatInfo, PlatformHotkeyConfiguration,
    };
    use ferroui_windowing_contracts::platform::{
        IActivatableLifetime, ICursorFactory, IPlatformAccessibilitySettings, IPlatformIconLoader, IPlatformSettings,
        IWindowingPlatform,
    };
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::sync::Arc;

    ferroui_platform_core::ferro_thread_local! {
        static OPTIONS: RefCell<Option<Rc<AndroidPlatformOptions>>> = const { RefCell::new(None) };
        static GRAPHICS: RefCell<Option<Arc<dyn IPlatformGraphics>>> = const { RefCell::new(None) };
        static SETTINGS: RefCell<Option<Rc<AndroidPlatformSettings>>> = const { RefCell::new(None) };
        static TIMER: RefCell<Option<Arc<ChoreographerTimer>>> = const { RefCell::new(None) };
        static WINDOWING_PLATFORM: RefCell<Option<Rc<dyn IWindowingPlatform>>> = const { RefCell::new(None) };
        static CURSOR_FACTORY: RefCell<Option<Rc<dyn ICursorFactory>>> = const { RefCell::new(None) };
        static ICON_LOADER: RefCell<Option<Rc<dyn IPlatformIconLoader>>> = const { RefCell::new(None) };
        static DRAG_SOURCE: RefCell<Option<Rc<dyn IPlatformDragSource>>> = const { RefCell::new(None) };
    }

    /// The standalone Android platform.
    pub struct AndroidPlatform;

    impl AndroidPlatform {
        /// The instance of the platform. Its members are functions of the
        /// type, so the value only names the platform.
        pub const INSTANCE: AndroidPlatform = AndroidPlatform;

        /// Explicitly constructs and initializes the standalone Android platform with `options`.
        pub fn new(options: AndroidPlatformOptions) -> Self {
            Self::initialize_with_options(options);
            Self
        }

        /// The options the platform was initialized with.
        pub fn options() -> Option<Rc<AndroidPlatformOptions>> {
            OPTIONS.with(|options| options.borrow().clone())
        }

        /// The platform graphics provider initialized for this platform (`None` for software mode).
        pub fn graphics() -> Option<Arc<dyn IPlatformGraphics>> {
            GRAPHICS.with(|graphics| graphics.borrow().clone())
        }

        /// The initialized Android platform settings.
        pub fn settings() -> Option<Rc<AndroidPlatformSettings>> {
            SETTINGS.with(|settings| settings.borrow().clone())
        }

        /// The choreographer render timer initialized for this platform.
        pub fn timer() -> Option<Arc<ChoreographerTimer>> {
            TIMER.with(|timer| timer.borrow().clone())
        }

        /// Returns the initialized Android windowing platform handle, if initialized.
        pub fn windowing_platform() -> Option<Rc<dyn IWindowingPlatform>> {
            WINDOWING_PLATFORM.with(|slot| slot.borrow().clone())
        }

        /// Returns the initialized Android cursor factory, if initialized.
        pub fn cursor_factory() -> Option<Rc<dyn ICursorFactory>> {
            CURSOR_FACTORY.with(|slot| slot.borrow().clone())
        }

        /// Returns the initialized Android icon loader, if initialized.
        pub fn icon_loader() -> Option<Rc<dyn IPlatformIconLoader>> {
            ICON_LOADER.with(|slot| slot.borrow().clone())
        }

        /// Returns the initialized Android drag source, if initialized.
        pub fn drag_source() -> Option<Rc<dyn IPlatformDragSource>> {
            DRAG_SOURCE.with(|slot| slot.borrow().clone())
        }

        /// Registers the services of the platform with the current service
        /// locator and installs the dispatcher of the main looper, reading
        /// [`AndroidPlatformOptions`] from the service locator (or defaults).
        ///
        /// # Panics
        /// Panics on another thread than the main thread of the
        /// application, and when the rendering modes of the options are
        /// empty or none of them applies.
        pub fn initialize() {
            let options = FerroLocator::current()
                .get_service::<AndroidPlatformOptions>()
                .map(|o| (*o).clone())
                .unwrap_or_default();
            Self::initialize_with_options(options);
        }

        /// Registers the standalone services of the Android platform with explicit `options`.
        pub fn initialize_with_options(options: AndroidPlatformOptions) {
            let options = Rc::new(options);
            OPTIONS.with(|slot| *slot.borrow_mut() = Some(options.clone()));

            Dispatcher::initialize_ui_thread_dispatcher(AndroidDispatcherImpl::new());
            let timer = Arc::new(ChoreographerTimer::new());
            TIMER.with(|slot| *slot.borrow_mut() = Some(timer.clone()));

            let windowing_platform: Rc<dyn IWindowingPlatform> = Rc::new(WindowingPlatformStub);
            let android_settings = AndroidPlatformSettings::new(
                FerroAndroidApplication::try_context()
                    .map(|context| Box::new(ApplicationSettingsContext::new(context)) as Box<_>),
            );
            SETTINGS.with(|slot| *slot.borrow_mut() = Some(android_settings.clone()));
            // The accessibility settings of the system, for text scaling and scroll bars (#1830).
            let accessibility_settings: Rc<dyn IPlatformAccessibilitySettings> = android_settings.clone();
            let platform_settings: Rc<dyn IPlatformSettings> = android_settings.clone();
            let render_timer: Arc<dyn IRenderTimer> = timer;
            let render_loop: Arc<dyn IRenderLoop> = RenderLoop::from_timer(render_timer);
            let activatable_lifetime = AndroidActivatableLifetime::new();
            let activatable: Rc<dyn IActivatableLifetime> = activatable_lifetime.clone();
            let drag_source: Rc<dyn IPlatformDragSource> = Rc::new(AndroidDragSource);
            let cursor_factory: Rc<dyn ICursorFactory> = Rc::new(CursorFactory::default());
            let icon_loader: Rc<dyn IPlatformIconLoader> = Rc::new(PlatformIconLoaderStub::default());
            WINDOWING_PLATFORM.with(|slot| *slot.borrow_mut() = Some(windowing_platform.clone()));
            CURSOR_FACTORY.with(|slot| *slot.borrow_mut() = Some(cursor_factory.clone()));
            ICON_LOADER.with(|slot| *slot.borrow_mut() = Some(icon_loader.clone()));
            DRAG_SOURCE.with(|slot| *slot.borrow_mut() = Some(drag_source.clone()));

            let locator = FerroLocator::current_mutable();
            locator
                .bind::<dyn ICursorFactory>()
                .to_constant(cursor_factory)
                .bind::<dyn IWindowingPlatform>()
                .to_constant(windowing_platform)
                .bind::<dyn IPlatformSettings>()
                .to_constant(platform_settings)
                .bind::<dyn IPlatformAccessibilitySettings>()
                .to_constant(accessibility_settings)
                .bind::<dyn IPlatformIconLoader>()
                .to_constant(icon_loader)
                .bind::<Arc<dyn IRenderLoop>>()
                .to_constant(Rc::new(render_loop))
                .bind_to_self_singleton::<PlatformHotkeyConfiguration>()
                .bind_to_self(Rc::new(KeyGestureFormatInfo::new(Some(HashMap::new()), "Cmd", "Ctrl", "Alt", "Shift")))
                .bind::<dyn IPlatformDragSource>()
                .to_constant(drag_source)
                .bind::<dyn IActivatableLifetime>()
                .to_constant(activatable)
                // With its concrete type, for the activities of this backend.
                .bind_to_self(activatable_lifetime);
            // The http and https images of `BitmapImage`, on HttpURLConnection: made by the first
            // image that is fetched, after a fetcher the application binds. A hook only the loading
            // of a bitmap image reads, so that an application that loads none keeps none of it
            // (docs/binary-size.md, section 4.36).
            set_platform_image_fetcher(|| Some(Rc::new(AndroidImageFetcher) as Rc<dyn IImageFetcher>));

            let graphics = Self::initialize_graphics(&options);
            GRAPHICS.with(|slot| *slot.borrow_mut() = graphics.clone());
            if let Some(graphics) = &graphics {
                locator.bind::<Arc<dyn IPlatformGraphics>>().to_constant(Rc::new(graphics.clone()));
            }
        }

        fn initialize_graphics(opts: &AndroidPlatformOptions) -> Option<Arc<dyn IPlatformGraphics>> {
            // Render backends that manage their own GPU device over the native SurfaceView
            // window (such as ProGPU) support none of the platform's OpenGL/Vulkan/Dawn
            // graphics providers; skipping initialization avoids attaching an unused EGL
            // producer to the ANativeWindow. Each mode is gated independently (#2403).
            let supports_open_gl = render_interface_supports_open_gl();
            let supports_vulkan = render_interface_supports_vulkan();
            let supports_dawn = render_interface_supports_dawn();
            if !supports_open_gl && !supports_vulkan && !supports_dawn {
                return None;
            }
            initialize_graphics_core(
                opts,
                &mut || {
                    if !supports_open_gl {
                        return None;
                    }
                    AndroidEglPlatformGraphics::try_create().map(|egl| Arc::new(egl) as Arc<dyn IPlatformGraphics>)
                },
                &mut || {
                    if !supports_vulkan {
                        return None;
                    }
                    Self::try_create_vulkan()
                },
                &mut || {
                    if !supports_dawn {
                        return None;
                    }
                    Self::try_create_dawn()
                },
            )
        }

        /// The platform graphics of Dawn (`AndroidRenderingMode::Dawn`, #2421).
        #[cfg(feature = "dawn")]
        fn try_create_dawn() -> Option<Arc<dyn IPlatformGraphics>> {
            crate::platform::dawn::AndroidDawnSupport::try_initialize(None, None, None)
                .map(|dawn| dawn as Arc<dyn IPlatformGraphics>)
        }

        /// Without the opt-in `dawn` feature, skip Dawn cleanly so EGL/Software fallback applies.
        #[cfg(not(feature = "dawn"))]
        fn try_create_dawn() -> Option<Arc<dyn IPlatformGraphics>> {
            use ferroui_platform_core::logging::{LogEventLevel, Logger};

            if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "Dawn") {
                logger.log(
                    None,
                    "The Dawn rendering mode needs the feature `dawn` of ferroui-android; the mode is passed over",
                );
            }
            None
        }

        /// The platform graphics of Vulkan, with the options an application
        /// registered.
        #[cfg(feature = "vulkan")]
        fn try_create_vulkan() -> Option<Arc<dyn IPlatformGraphics>> {
            use crate::platform::vulkan::VulkanSupport;
            use ferroui_vulkan::VulkanOptions;

            let vulkan_options = FerroLocator::current().get_service::<VulkanOptions>().map(|options| (*options).clone());
            VulkanSupport::try_initialize(vulkan_options).map(|vulkan| vulkan as Arc<dyn IPlatformGraphics>)
        }

        /// Without the feature `vulkan` the mode is passed over, and says why.
        #[cfg(not(feature = "vulkan"))]
        fn try_create_vulkan() -> Option<Arc<dyn IPlatformGraphics>> {
            use ferroui_platform_core::logging::{LogEventLevel, Logger};

            if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "Vulkan") {
                logger.log(
                    None,
                    "The Vulkan rendering mode needs the feature `vulkan` of ferroui-android; the mode is passed over",
                );
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests of the platform.
    use super::*;

    fn options(rendering_mode: Vec<AndroidRenderingMode>) -> AndroidPlatformOptions {
        AndroidPlatformOptions { rendering_mode, ..AndroidPlatformOptions::default() }
    }

    #[test]
    fn the_default_order_is_egl_then_software() {
        assert_eq!(
            AndroidPlatformOptions::default().rendering_mode,
            vec![AndroidRenderingMode::Egl, AndroidRenderingMode::Software]
        );
        assert_eq!(AndroidRenderingMode::Software as i32, 1);
        assert_eq!(AndroidRenderingMode::Egl as i32, 2);
        assert_eq!(AndroidRenderingMode::Vulkan as i32, 3);
        assert_eq!(AndroidRenderingMode::Dawn as i32, 4);
        assert_eq!(AndroidRenderingMode::parse("dawn"), Some(AndroidRenderingMode::Dawn));
        assert_eq!(AndroidRenderingMode::parse("webgpu"), Some(AndroidRenderingMode::Dawn));
        assert_eq!(AndroidRenderingMode::Dawn.to_string(), "Dawn");
    }

    #[test]
    fn the_default_order_takes_egl_when_it_initializes() {
        let mut asked = 0;
        let graphics = initialize_graphics_core(
            &AndroidPlatformOptions::default(),
            &mut || {
                asked += 1;
                Some(7)
            },
            &mut || panic!("Vulkan is not in the default order"),
            &mut || panic!("Dawn is not in the default order"),
        );
        assert_eq!(graphics, Some(7));
        assert_eq!(asked, 1);
    }

    #[test]
    fn the_default_order_ends_at_software_when_egl_does_not_initialize() {
        let mut asked = 0;
        let graphics = initialize_graphics_core::<i32>(
            &AndroidPlatformOptions::default(),
            &mut || {
                asked += 1;
                None
            },
            &mut || panic!("Vulkan is not in the default order"),
            &mut || panic!("Dawn is not in the default order"),
        );
        assert_eq!(graphics, None);
        assert_eq!(asked, 1);
    }

    #[test]
    fn software_first_does_not_ask_for_egl() {
        let graphics = initialize_graphics_core::<i32>(
            &options(vec![AndroidRenderingMode::Software, AndroidRenderingMode::Egl]),
            &mut || panic!("EGL must not be asked for"),
            &mut || panic!("Vulkan must not be asked for"),
            &mut || panic!("Dawn must not be asked for"),
        );
        assert_eq!(graphics, None);
    }

    #[test]
    #[should_panic(expected = "must not be empty or null")]
    fn an_empty_list_fails() {
        initialize_graphics_core::<i32>(&options(vec![]), &mut || None, &mut || None, &mut || None);
    }

    #[test]
    #[should_panic(expected = "has a value of \"Egl, Vulkan\", but no options were applied.")]
    fn a_list_in_which_nothing_applies_fails() {
        initialize_graphics_core::<i32>(
            &options(vec![AndroidRenderingMode::Egl, AndroidRenderingMode::Vulkan]),
            &mut || None,
            &mut || None,
            &mut || None,
        );
    }

    #[test]
    fn vulkan_is_taken_when_it_is_named_and_initializes() {
        let asked = std::cell::RefCell::new(Vec::new());
        let graphics = initialize_graphics_core(
            &options(vec![AndroidRenderingMode::Vulkan, AndroidRenderingMode::Egl, AndroidRenderingMode::Software]),
            &mut || {
                asked.borrow_mut().push("egl");
                Some(2)
            },
            &mut || {
                asked.borrow_mut().push("vulkan");
                Some(3)
            },
            &mut || panic!("Dawn is not in the list"),
        );
        assert_eq!(graphics, Some(3));
        assert_eq!(*asked.borrow(), vec!["vulkan"]);
    }

    #[test]
    fn vulkan_that_does_not_initialize_is_passed_over() {
        let asked = std::cell::RefCell::new(Vec::new());
        let graphics = initialize_graphics_core(
            &options(vec![AndroidRenderingMode::Vulkan, AndroidRenderingMode::Egl]),
            &mut || {
                asked.borrow_mut().push("egl");
                Some(2)
            },
            &mut || {
                asked.borrow_mut().push("vulkan");
                None
            },
            &mut || panic!("Dawn is not in the list"),
        );
        assert_eq!(graphics, Some(2));
        assert_eq!(*asked.borrow(), vec!["vulkan", "egl"]);
    }

    #[test]
    fn pure_vulkan_mode_succeeds_without_egl_capability() {
        let supports_open_gl = false;
        let supports_vulkan = true;
        let asked = std::cell::RefCell::new(Vec::new());
        let graphics = initialize_graphics_core(
            &options(vec![AndroidRenderingMode::Egl, AndroidRenderingMode::Vulkan, AndroidRenderingMode::Software]),
            &mut || {
                if !supports_open_gl {
                    return None;
                }
                asked.borrow_mut().push("egl");
                Some(2)
            },
            &mut || {
                if !supports_vulkan {
                    return None;
                }
                asked.borrow_mut().push("vulkan");
                Some(3)
            },
            &mut || panic!("Dawn is not in the list"),
        );
        assert_eq!(graphics, Some(3));
        assert_eq!(*asked.borrow(), vec!["vulkan"]);
    }

    #[test]
    fn dawn_is_selected_when_available_and_falls_back_to_egl_and_software() {
        let asked = std::cell::RefCell::new(Vec::new());
        let selected = initialize_graphics_core(
            &options(vec![AndroidRenderingMode::Dawn, AndroidRenderingMode::Egl, AndroidRenderingMode::Software]),
            &mut || {
                asked.borrow_mut().push("egl");
                Some(2)
            },
            &mut || panic!("Vulkan is not in the list"),
            &mut || {
                asked.borrow_mut().push("dawn");
                Some(4)
            },
        );
        assert_eq!(selected, Some(4));
        assert_eq!(*asked.borrow(), vec!["dawn"]);

        asked.borrow_mut().clear();
        let fallback = initialize_graphics_core(
            &options(vec![AndroidRenderingMode::Dawn, AndroidRenderingMode::Egl, AndroidRenderingMode::Software]),
            &mut || {
                asked.borrow_mut().push("egl");
                Some(2)
            },
            &mut || panic!("Vulkan is not in the list"),
            &mut || {
                asked.borrow_mut().push("dawn");
                None
            },
        );
        assert_eq!(fallback, Some(2));
        assert_eq!(*asked.borrow(), vec!["dawn", "egl"]);
    }
}
