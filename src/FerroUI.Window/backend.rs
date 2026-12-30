//! OS windowing backend discovery, feature-gated initialization, and service resolution.

use crate::error::{Result, WindowError};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_windowing_contracts::input::platform::{IClipboard, IPlatformDragSource};
use ferroui_windowing_contracts::platform::{
    ICursorFactory, IPlatformFeedback, IPlatformIconLoader, IPlatformSettings, IScreenImpl, IWindowingPlatform,
};
use std::any::Any;
use std::rc::Rc;

/// Selects which underlying windowing backend an [`EventLoop`](crate::EventLoop) initializes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BackendKind {
    /// Automatically chooses the best enabled backend for the current OS and session.
    #[default]
    Auto,
    /// Linux Wayland native backend (`ferroui-wayland`).
    Wayland,
    /// Linux X11 backend (`ferroui-x11`).
    X11,
    /// Linux DRM/KMS / fbdev framebuffer backend (`ferroui-linuxframebuffer`).
    LinuxFramebuffer,
    /// macOS AppKit backend (`ferroui-native`).
    MacOS,
    /// Windows Win32 backend (`ferroui-win32`).
    Win32,
    /// iOS UIKit backend (`ferroui-ios`).
    Ios,
    /// Android JNI/NDK backend (`ferroui-android`).
    Android,
    /// WebAssembly / DOM browser backend (`ferroui-browser`).
    Browser,
    /// Deterministic software headless backend (`ferroui-headless`).
    Headless,
    /// Headless backend with VNC (RFB) server support (`ferroui-headless-vnc`).
    Vnc,
    /// Caller-supplied custom [`IWindowingPlatform`] implementation.
    Custom,
}

/// Configuration options passed to [`EventLoop::with_options`](crate::EventLoop::with_options).
#[derive(Clone, Debug)]
pub struct EventLoopOptions {
    /// Target backend selection (defaults to [`BackendKind::Auto`]).
    pub backend: BackendKind,
    /// When `backend == BackendKind::Auto` and no display server is reachable on Linux,
    /// fall back to [`BackendKind::Headless`] if the `headless` feature is enabled.
    pub allow_headless_fallback: bool,
    /// When using the headless backend, draw into an in-memory software framebuffer.
    pub headless_draw_bitmap: bool,
}

impl Default for EventLoopOptions {
    fn default() -> Self {
        Self {
            backend: BackendKind::Auto,
            allow_headless_fallback: true,
            headless_draw_bitmap: true,
        }
    }
}

/// Active initialized backend state owned by an [`EventLoop`](crate::EventLoop).
pub(crate) struct ActiveBackend {
    pub(crate) kind: BackendKind,
    pub(crate) platform: Rc<dyn IWindowingPlatform>,
    pub(crate) _keepalive: Option<Rc<dyn Any>>,
}

impl ActiveBackend {
    pub(crate) fn from_custom(platform: Rc<dyn IWindowingPlatform>, kind: BackendKind) -> Self {
        Self { kind, platform, _keepalive: None }
    }

    pub(crate) fn initialize(options: &EventLoopOptions) -> Result<Self> {
        match options.backend {
            BackendKind::Auto => Self::initialize_auto(options),
            BackendKind::Wayland => Self::initialize_wayland(),
            BackendKind::X11 => Self::initialize_x11(),
            BackendKind::MacOS => Self::initialize_macos(),
            BackendKind::Win32 => Self::initialize_win32(),
            BackendKind::Ios => Self::initialize_ios(),
            BackendKind::Android => Self::initialize_android(),
            BackendKind::Browser => Self::initialize_browser(),
            BackendKind::Headless => Self::initialize_headless(options),
            BackendKind::Vnc => Self::initialize_vnc(options),
            BackendKind::LinuxFramebuffer => Err(WindowError::Unsupported(
                "LinuxFramebuffer requires an explicit IOutputBackend; construct LinuxFramebufferPlatform::new(output) and pass it via EventLoop::with_platform",
            )),
            BackendKind::Custom => Err(WindowError::NoBackendAvailable(
                "BackendKind::Custom must be constructed via EventLoop::with_platform",
            )),
        }
    }

    fn initialize_auto(options: &EventLoopOptions) -> Result<Self> {
        // Reuse an already-registered IWindowingPlatform when the caller initialized one explicitly.
        #[cfg(target_os = "linux")]
        {
            if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                if let Ok(backend) = Self::initialize_wayland() {
                    return Ok(backend);
                }
            }
            if std::env::var_os("DISPLAY").is_some() {
                if let Ok(backend) = Self::initialize_x11() {
                    return Ok(backend);
                }
            }
            if options.allow_headless_fallback {
                if let Ok(backend) = Self::initialize_headless(options) {
                    return Ok(backend);
                }
            }
            return Err(WindowError::NoBackendAvailable(
                "no Wayland display, X11 display, or enabled headless fallback available on Linux",
            ));
        }

        #[cfg(target_os = "macos")]
        {
            if let Ok(backend) = Self::initialize_macos() {
                return Ok(backend);
            }
            if options.allow_headless_fallback {
                if let Ok(backend) = Self::initialize_headless(options) {
                    return Ok(backend);
                }
            }
            return Err(WindowError::NoBackendAvailable(
                "enable the `macos` or `headless` feature on macOS",
            ));
        }

        #[cfg(windows)]
        {
            if let Ok(backend) = Self::initialize_win32() {
                return Ok(backend);
            }
            if options.allow_headless_fallback {
                if let Ok(backend) = Self::initialize_headless(options) {
                    return Ok(backend);
                }
            }
            return Err(WindowError::NoBackendAvailable(
                "enable the `win32` or `headless` feature on Windows",
            ));
        }

        #[cfg(target_os = "ios")]
        {
            if let Ok(backend) = Self::initialize_ios() {
                return Ok(backend);
            }
            if options.allow_headless_fallback {
                if let Ok(backend) = Self::initialize_headless(options) {
                    return Ok(backend);
                }
            }
            return Err(WindowError::NoBackendAvailable(
                "enable the `ios` or `headless` feature on iOS",
            ));
        }

        #[cfg(target_os = "android")]
        {
            if let Ok(backend) = Self::initialize_android() {
                return Ok(backend);
            }
            if options.allow_headless_fallback {
                if let Ok(backend) = Self::initialize_headless(options) {
                    return Ok(backend);
                }
            }
            return Err(WindowError::NoBackendAvailable(
                "enable the `android` or `headless` feature on Android",
            ));
        }

        #[cfg(target_arch = "wasm32")]
        {
            if let Ok(backend) = Self::initialize_browser() {
                return Ok(backend);
            }
            if options.allow_headless_fallback {
                if let Ok(backend) = Self::initialize_headless(options) {
                    return Ok(backend);
                }
            }
            return Err(WindowError::NoBackendAvailable(
                "enable the `browser` or `headless` feature on wasm32",
            ));
        }

        #[allow(unreachable_code)]
        {
            if options.allow_headless_fallback {
                return Self::initialize_headless(options);
            }
            Err(WindowError::NoBackendAvailable("no platform backend enabled for this target"))
        }
    }

    fn initialize_wayland() -> Result<Self> {
        #[cfg(all(feature = "wayland", target_os = "linux"))]
        {
            #[allow(unused_mut)]
            let mut opts = ferroui_wayland::WaylandPlatformOptions::default();
            #[cfg(feature = "wayland-vulkan")]
            {
                opts.rendering_mode = vec![
                    ferroui_wayland::WaylandRenderingMode::Vulkan,
                    ferroui_wayland::WaylandRenderingMode::Egl,
                    ferroui_wayland::WaylandRenderingMode::Software,
                ];
            }
            let factory = ferroui_wayland::WaylandPlatform::new(opts)
                .map_err(|e| WindowError::BackendInitFailed(e.to_string()))?;
            let platform: Rc<dyn IWindowingPlatform> = factory.clone();
            Ok(Self { kind: BackendKind::Wayland, platform, _keepalive: Some(factory) })
        }
        #[cfg(not(all(feature = "wayland", target_os = "linux")))]
        {
            Err(WindowError::Unsupported("`wayland` backend requires Linux and feature `wayland`"))
        }
    }

    fn initialize_x11() -> Result<Self> {
        #[cfg(all(feature = "x11", target_os = "linux"))]
        {
            #[allow(unused_mut)]
            let mut opts = ferroui_x11::X11PlatformOptions::default();
            #[cfg(feature = "x11-vulkan")]
            {
                opts.rendering_mode = vec![
                    ferroui_x11::X11RenderingMode::Vulkan,
                    ferroui_x11::X11RenderingMode::Glx,
                    ferroui_x11::X11RenderingMode::Egl,
                    ferroui_x11::X11RenderingMode::Software,
                ];
            }
            let platform_impl = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                ferroui_x11::FerroX11Platform::initialize_standalone(opts)
            }))
            .map_err(|_| WindowError::BackendInitFailed("failed to initialize X11 display connection".to_string()))?;
            let platform: Rc<dyn IWindowingPlatform> = platform_impl.clone();
            Ok(Self { kind: BackendKind::X11, platform, _keepalive: Some(platform_impl) })
        }
        #[cfg(not(all(feature = "x11", target_os = "linux")))]
        {
            Err(WindowError::Unsupported("`x11` backend requires Linux and feature `x11`"))
        }
    }

    fn initialize_macos() -> Result<Self> {
        #[cfg(all(feature = "macos", target_os = "macos"))]
        {
            let native = ferroui_native::FerroNativePlatform::new(ferroui_native::FerroNativePlatformOptions::default());
            let platform: Rc<dyn IWindowingPlatform> = native.clone();
            Ok(Self { kind: BackendKind::MacOS, platform, _keepalive: Some(native) })
        }
        #[cfg(not(all(feature = "macos", target_os = "macos")))]
        {
            Err(WindowError::Unsupported("`macos` backend requires macOS and feature `macos`"))
        }
    }

    fn initialize_win32() -> Result<Self> {
        #[cfg(all(feature = "win32", windows))]
        {
            #[allow(unused_mut)]
            let mut opts = ferroui_win32::Win32PlatformOptions::default();
            #[cfg(all(feature = "win32-vulkan", not(feature = "win32-native-d3d11")))]
            {
                opts.rendering_mode = vec![
                    ferroui_win32::Win32RenderingMode::Vulkan,
                    ferroui_win32::Win32RenderingMode::AngleEgl,
                    ferroui_win32::Win32RenderingMode::Software,
                ];
            }
            let win32 = ferroui_win32::Win32Platform::new(opts);
            let platform: Rc<dyn IWindowingPlatform> = win32.clone();
            Ok(Self { kind: BackendKind::Win32, platform, _keepalive: Some(win32) })
        }
        #[cfg(not(all(feature = "win32", windows)))]
        {
            Err(WindowError::Unsupported("`win32` backend requires Windows and feature `win32`"))
        }
    }

    fn initialize_ios() -> Result<Self> {
        #[cfg(all(feature = "ios", target_os = "ios"))]
        {
            let platform = FerroLocator::current()
                .get_service::<dyn IWindowingPlatform>()
                .ok_or_else(|| {
                    WindowError::BackendInitFailed(
                        "iOS platform windowing service not yet registered; initialize ferroui_ios::IosPlatform in UIApplicationDelegate".to_string(),
                    )
                })?;
            Ok(Self { kind: BackendKind::Ios, platform, _keepalive: None })
        }
        #[cfg(not(all(feature = "ios", target_os = "ios")))]
        {
            Err(WindowError::Unsupported("`ios` backend requires iOS and feature `ios`"))
        }
    }

    fn initialize_android() -> Result<Self> {
        #[cfg(all(feature = "android", target_os = "android"))]
        {
            let _android = ferroui_android::AndroidPlatform::new(ferroui_android::AndroidPlatformOptions::default());
            let platform = FerroLocator::current().get_service::<dyn IWindowingPlatform>().ok_or_else(|| {
                WindowError::BackendInitFailed(
                    "Android windowing platform service was not registered".to_string(),
                )
            })?;
            Ok(Self { kind: BackendKind::Android, platform, _keepalive: None })
        }
        #[cfg(not(all(feature = "android", target_os = "android")))]
        {
            Err(WindowError::Unsupported("`android` backend requires Android and feature `android`"))
        }
    }

    fn initialize_browser() -> Result<Self> {
        #[cfg(all(feature = "browser", target_arch = "wasm32"))]
        {
            let browser = ferroui_browser::BrowserPlatform::new(ferroui_browser::BrowserPlatformOptions::default());
            let platform: Rc<dyn IWindowingPlatform> = browser.clone();
            Ok(Self { kind: BackendKind::Browser, platform, _keepalive: Some(browser) })
        }
        #[cfg(not(all(feature = "browser", target_arch = "wasm32")))]
        {
            Err(WindowError::Unsupported("`browser` backend requires wasm32 and feature `browser`"))
        }
    }

    fn initialize_headless(options: &EventLoopOptions) -> Result<Self> {
        #[cfg(feature = "headless")]
        {
            let mut opts = ferroui_headless::FerroHeadlessPlatformOptions::default();
            opts.use_headless_drawing = !options.headless_draw_bitmap;
            let headless = ferroui_headless::HeadlessPlatform::initialize_standalone(
                &ferroui_headless::SharedHeadlessOptions::new(opts),
            );
            let platform: Rc<dyn IWindowingPlatform> = headless.clone();
            Ok(Self { kind: BackendKind::Headless, platform, _keepalive: Some(headless) })
        }
        #[cfg(not(feature = "headless"))]
        {
            let _ = options;
            Err(WindowError::Unsupported("`headless` backend requires feature `headless`"))
        }
    }

    fn initialize_vnc(options: &EventLoopOptions) -> Result<Self> {
        #[cfg(feature = "vnc")]
        {
            let mut backend = Self::initialize_headless(options)?;
            backend.kind = BackendKind::Vnc;
            Ok(backend)
        }
        #[cfg(not(feature = "vnc"))]
        {
            let _ = options;
            Err(WindowError::Unsupported("`vnc` backend requires feature `vnc`"))
        }
    }

    pub(crate) fn screens(&self) -> Option<Rc<dyn IScreenImpl>> {
        FerroLocator::current().get_service::<dyn IScreenImpl>()
    }

    pub(crate) fn clipboard(&self) -> Option<Rc<dyn IClipboard>> {
        FerroLocator::current().get_service::<dyn IClipboard>()
    }

    pub(crate) fn cursor_factory(&self) -> Option<Rc<dyn ICursorFactory>> {
        FerroLocator::current().get_service::<dyn ICursorFactory>()
    }

    pub(crate) fn settings(&self) -> Option<Rc<dyn IPlatformSettings>> {
        FerroLocator::current().get_service::<dyn IPlatformSettings>()
    }

    pub(crate) fn drag_source(&self) -> Option<Rc<dyn IPlatformDragSource>> {
        FerroLocator::current().get_service::<dyn IPlatformDragSource>()
    }

    pub(crate) fn icon_loader(&self) -> Option<Rc<dyn IPlatformIconLoader>> {
        FerroLocator::current().get_service::<dyn IPlatformIconLoader>()
    }

    pub(crate) fn feedback(&self) -> Option<Rc<dyn IPlatformFeedback>> {
        FerroLocator::current().get_service::<dyn IPlatformFeedback>()
    }
}
