//! FerroUI `AppBuilder` and UI integration glue for standalone rendering, text,
//! and windowing backends.
//!
//! Standalone backend crates (`ferroui-harfbuzz`, `ferroui-skia*`, `ferroui-vello`,
//! `ferroui-quartz`, `ferroui-direct2d`, etc.) have zero dependencies on `ferroui-base`
//! or `ferroui-controls`. This crate wires them into [`ferroui_controls::AppBuilder`]
//! and FerroUI's visual/control types.

#[cfg(feature = "harfbuzz")]
pub mod harfbuzz {
    use ferroui_controls::AppBuilder;
    use ferroui_harfbuzz::HarfBuzzPlatform;

    /// HarfBuzz application builder extensions.
    pub trait HarfBuzzApplicationExtensions {
        /// Enable the HarfBuzz text shaper.
        fn use_harfbuzz(&self) -> AppBuilder;
    }

    impl HarfBuzzApplicationExtensions for AppBuilder {
        fn use_harfbuzz(&self) -> AppBuilder {
            self.use_text_shaping_subsystem(HarfBuzzPlatform::initialize, "HarfBuzz")
        }
    }
}

#[cfg(feature = "harfbuzz")]
pub use harfbuzz::HarfBuzzApplicationExtensions;

#[cfg(feature = "skia-core")]
pub mod skia_core {
    use ferroui_base::media::{DrawingContext, PlatformDrawingContext};
    use ferroui_base::platform::IDrawingContextImpl;
    use ferroui_base::rendering::ImmediateRenderer;
    use ferroui_base::{Rect, Ref, Vector, Visual};
    use ferroui_skia_core::helpers::drawing_context_helper::wrap_skia_surface;
    use ferroui_skia_core::SkiaPlatform;
    use skia_safe::Surface;
    use std::future::{ready, Ready};

    /// Renders a visual onto the canvas of a Skia surface, the whole of it at
    /// the default DPI; see [`render_async_clipped`].
    pub fn render_async(surface: &Surface, visual: &Ref<Visual>) -> Ready<()> {
        render_async_clipped(surface, visual, visual.bounds(), SkiaPlatform::default_dpi())
    }

    /// Renders a visual onto the canvas of a Skia surface.
    pub fn render_async_clipped(
        surface: &Surface,
        visual: &Ref<Visual>,
        clip_rect: Rect,
        dpi: Vector,
    ) -> Ready<()> {
        let mut drawing_context_impl = wrap_skia_surface(surface, dpi);
        {
            let mut core = PlatformDrawingContext::borrowed(&mut drawing_context_impl);
            let mut drawing_context = DrawingContext::new(&mut core);
            ImmediateRenderer::render_clipped(&mut drawing_context, visual, clip_rect);
            drawing_context.dispose();
        }
        drawing_context_impl.dispose();
        ready(())
    }
}

#[cfg(feature = "skia")]
pub mod skia {
    pub use crate::skia_core::{render_async, render_async_clipped};
    use ferroui_base::{FerroLocator, LocatorExtensions};
    use ferroui_controls::AppBuilder;
    use ferroui_skia::{SkiaOptions, SkiaPlatform};

    /// Skia application builder extensions.
    pub trait SkiaApplicationExtensions {
        /// Enable the Skia renderer.
        ///
        /// The backend is initialized with the [`SkiaOptions`] registered with
        /// the builder, or the default options.
        fn use_skia(&self) -> AppBuilder;
    }

    impl SkiaApplicationExtensions for AppBuilder {
        fn use_skia(&self) -> AppBuilder {
            self.use_rendering_subsystem(
                || {
                    let options = FerroLocator::current().get_service::<SkiaOptions>();
                    SkiaPlatform::initialize_with_options(
                        options.as_deref().copied().unwrap_or_default(),
                    );
                },
                "Skia",
            )
        }
    }
}

#[cfg(feature = "skia")]
pub use skia::SkiaApplicationExtensions;

#[cfg(feature = "skia-ganesh")]
pub mod skia_ganesh {
    use ferroui_base::{FerroLocator, LocatorExtensions};
    use ferroui_controls::AppBuilder;
    use ferroui_skia_core::{SkiaOptions, SkiaPlatform};

    /// Application builder extension enabling Skia Ganesh rendering.
    pub trait SkiaGaneshApplicationExtensions {
        /// Registers compiled Skia Ganesh GPU factories and initializes [`SkiaPlatform`].
        fn use_skia_ganesh(&self) -> AppBuilder;
    }

    impl SkiaGaneshApplicationExtensions for AppBuilder {
        fn use_skia_ganesh(&self) -> AppBuilder {
            self.use_rendering_subsystem(
                || {
                    ferroui_skia_ganesh::register_factories();
                    let options = FerroLocator::current().get_service::<SkiaOptions>();
                    SkiaPlatform::initialize_with_options(
                        options.as_deref().copied().unwrap_or_default(),
                    );
                },
                "Skia (Ganesh)",
            )
        }
    }
}

#[cfg(feature = "skia-ganesh")]
pub use skia_ganesh::SkiaGaneshApplicationExtensions;

#[cfg(feature = "skia-graphite")]
pub mod skia_graphite {
    use ferroui_base::{FerroLocator, LocatorExtensions};
    use ferroui_controls::AppBuilder;
    use ferroui_skia_core::{SkiaOptions, SkiaPlatform};

    /// Application builder extension enabling Skia Graphite rendering.
    pub trait SkiaGraphiteApplicationExtensions {
        /// Registers compiled Skia Graphite GPU factories and initializes [`SkiaPlatform`].
        fn use_skia_graphite(&self) -> AppBuilder;
    }

    impl SkiaGraphiteApplicationExtensions for AppBuilder {
        fn use_skia_graphite(&self) -> AppBuilder {
            self.use_rendering_subsystem(
                || {
                    ferroui_skia_graphite::register_factories();
                    let options = FerroLocator::current().get_service::<SkiaOptions>();
                    SkiaPlatform::initialize_with_options(
                        options.as_deref().copied().unwrap_or_default(),
                    );
                },
                "Skia (Graphite)",
            )
        }
    }
}

#[cfg(feature = "skia-graphite")]
pub use skia_graphite::SkiaGraphiteApplicationExtensions;

#[cfg(feature = "skia-dawn")]
pub mod skia_dawn {
    use ferroui_base::{FerroLocator, LocatorExtensions};
    use ferroui_controls::AppBuilder;
    use ferroui_skia_core::{SkiaOptions, SkiaPlatform};

    /// Application builder extension enabling Skia Graphite Dawn rendering.
    pub trait SkiaDawnApplicationExtensions {
        /// Registers the Graphite Dawn GPU factory and initializes [`SkiaPlatform`].
        fn use_skia_dawn(&self) -> AppBuilder;
    }

    impl SkiaDawnApplicationExtensions for AppBuilder {
        fn use_skia_dawn(&self) -> AppBuilder {
            self.use_rendering_subsystem(
                || {
                    ferroui_skia_dawn::register_factories();
                    let options = FerroLocator::current().get_service::<SkiaOptions>();
                    SkiaPlatform::initialize_with_options(
                        options.as_deref().copied().unwrap_or_default(),
                    );
                },
                "Skia (Graphite Dawn)",
            )
        }
    }
}

#[cfg(feature = "skia-dawn")]
pub use skia_dawn::SkiaDawnApplicationExtensions;

#[cfg(feature = "vello")]
pub mod vello {
    use ferroui_base::{FerroLocator, LocatorExtensions};
    use ferroui_controls::AppBuilder;
    use ferroui_vello::{VelloOptions, VelloPlatform};

    /// Vello application builder extensions.
    pub trait VelloApplicationExtensions {
        /// Enable the Vello renderer.
        ///
        /// The backend is initialized with the [`VelloOptions`] registered with
        /// the builder, or the default options.
        fn use_vello(&self) -> AppBuilder;
    }

    impl VelloApplicationExtensions for AppBuilder {
        fn use_vello(&self) -> AppBuilder {
            self.use_rendering_subsystem(
                || {
                    let options = FerroLocator::current().get_service::<VelloOptions>();
                    VelloPlatform::initialize_with_options(
                        options.as_deref().copied().unwrap_or_default(),
                    );
                },
                "Vello",
            )
        }
    }
}

#[cfg(feature = "vello")]
pub use vello::VelloApplicationExtensions;

#[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
pub mod quartz {
    use ferroui_controls::AppBuilder;
    use ferroui_quartz::{is_quartz_supported, QuartzPlatform};

    /// Apple Quartz application builder extensions.
    pub trait QuartzApplicationExtensions {
        /// Enable the Apple Quartz renderer and CoreText shaper.
        fn use_quartz(&self) -> AppBuilder;
    }

    impl QuartzApplicationExtensions for AppBuilder {
        fn use_quartz(&self) -> AppBuilder {
            if !is_quartz_supported() {
                eprintln!("Quartz requires macOS 13+ or iOS 16+");
                return self.clone();
            }
            self.use_rendering_subsystem(QuartzPlatform::initialize, QuartzPlatform::subsystem_name())
                .use_text_shaping_subsystem(QuartzPlatform::initialize_text_shaping, "CoreText")
        }
    }
}

#[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
pub use quartz::QuartzApplicationExtensions;

#[cfg(all(feature = "direct2d", windows))]
pub mod direct2d {
    use ferroui_controls::AppBuilder;
    use ferroui_direct2d::Direct2DPlatform;

    /// Direct2D application builder extensions.
    pub trait Direct2DApplicationExtensions {
        /// Enable the Windows Direct2D renderer and DirectWrite shaper.
        fn use_direct2d(&self) -> AppBuilder;
    }

    impl Direct2DApplicationExtensions for AppBuilder {
        fn use_direct2d(&self) -> AppBuilder {
            self.use_rendering_subsystem(Direct2DPlatform::initialize, "Direct2D")
                .use_text_shaping_subsystem(Direct2DPlatform::initialize_text_shaping, "DirectWrite")
        }
    }

    #[cfg(feature = "direct2d-media-controls")]
    pub struct D3D11TextureImporter;

    #[cfg(feature = "direct2d-media-controls")]
    impl ferroui_media_controls::TextureFrameImporter for D3D11TextureImporter {
        fn import(
            &self,
            interop: &dyn ferroui_base::rendering::composition::ICompositionGpuInterop,
            frame: &ferroui_base::rendering::composition::frames::FrameLease,
        ) -> Result<ferroui_media_controls::ImportedTextureFrame, ferroui_media::MediaError> {
            use ferroui_base::platform::{
                PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
            };
            use ferroui_base::rendering::composition::frames::{
                DeviceIdentity, FrameFormat, GpuCompletion,
            };
            use ferroui_media::{MediaError, MediaErrorKind};

            let error = |s| MediaError::new(MediaErrorKind::Unsupported, s);
            let m = frame.metadata();
            if m.device != interop.device_luid().map(DeviceIdentity::Luid)
                || m.device_generation != interop.shared_context_generation()
            {
                return Err(error("D3D11 frame and renderer devices differ"));
            }
            let handle = ferroui_direct2d::lease_d3d11_texture_handle(frame)
                .ok_or_else(|| error("No leased D3D11 storage"))?;
            let image = interop.import_image(
                handle,
                PlatformGraphicsExternalImageProperties {
                    width: m.width as i32,
                    height: m.height as i32,
                    format: if m.format == FrameFormat::Rgba8 {
                        PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm
                    } else {
                        PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm
                    },
                    top_left_origin: m.top_left_origin,
                    memory_size: m.retained_bytes,
                    ..Default::default()
                },
            );
            let producer_ready = GpuCompletion::new();
            producer_ready.complete();
            Ok(ferroui_media_controls::ImportedTextureFrame {
                image,
                producer_ready,
            })
        }
    }
}

#[cfg(all(feature = "direct2d", windows))]
pub use direct2d::Direct2DApplicationExtensions;
#[cfg(all(feature = "direct2d-media-controls", windows))]
pub use direct2d::D3D11TextureImporter;

#[cfg(feature = "freedesktop-printing")]
pub mod freedesktop_printing;
#[cfg(all(feature = "freedesktop-printing", unix, not(target_os = "macos"), not(target_os = "ios")))]
pub use freedesktop_printing::{register_portal_print_provider, PortalPrintProvider, PortalPrintProviderFactory};

#[cfg(all(feature = "linuxframebuffer", target_os = "linux"))]
pub mod linuxframebuffer;
#[cfg(all(feature = "linuxframebuffer", target_os = "linux"))]
pub use linuxframebuffer::{
    initialize_linux_framebuffer, LinuxFramebufferLifetime, LinuxFramebufferPlatformExtensions,
};
#[cfg(all(feature = "linuxframebuffer-vulkan", target_os = "linux"))]
pub use linuxframebuffer::LinuxFramebufferVulkanExtensions;

#[cfg(all(feature = "x11", unix))]
pub mod x11;
#[cfg(all(feature = "x11", unix))]
pub use x11::{initialize_x11_platform, FerroX11PlatformExtensions, XEmbedPlug};

#[cfg(feature = "wayland")]
pub mod wayland;
#[cfg(feature = "wayland")]
pub use wayland::FerroWaylandPlatformExtensions;
#[cfg(all(feature = "wayland", target_os = "linux"))]
pub use wayland::{initialize_wayland_platform, try_initialize_wayland_platform};

#[cfg(all(feature = "win32", windows))]
pub mod win32;
#[cfg(all(feature = "win32", windows))]
pub use win32::{initialize_win32_platform, Win32ApplicationExtensions, WindowsMousePointer};

#[cfg(feature = "win32-printing")]
pub mod win32_printing;
#[cfg(all(feature = "win32-printing", windows))]
pub use win32_printing::{create_win32_print_provider, register_win32_print_provider, Win32PrintProviderFactory};

#[cfg(feature = "macos")]
pub mod macos;
#[cfg(feature = "macos")]
pub use macos::{
    is_services_submenu_property, FerroNativePlatformExtensions, MacOSNativeMenuCommandsExt,
};
#[cfg(all(feature = "macos", target_os = "macos"))]
pub use macos::{initialize_macos_platform, update_macos_application_name};

#[cfg(feature = "macos-printing")]
pub mod macos_printing;
#[cfg(all(feature = "macos-printing", target_os = "macos"))]
pub use macos_printing::{register_macos_print_provider, MacPrintProvider, MacPrintProviderFactory};

#[cfg(feature = "ios")]
pub mod ios;
#[cfg(feature = "ios")]
pub use ios::FerroApplicationDelegate;
#[cfg(all(feature = "ios", target_os = "ios"))]
pub use ios::{
    create_hosted_ios_view, initialize_ios_platform, run_application, run_application_with, FerroViewExt,
    IosApplicationExtensions, SingleViewLifetime,
};

#[cfg(feature = "ios-printing")]
pub mod ios_printing;
#[cfg(all(feature = "ios-printing", target_os = "ios"))]
pub use ios_printing::{register_ios_print_provider, IosPrintProvider, IosPrintProviderFactory};

#[cfg(feature = "headless")]
pub mod headless;
#[cfg(feature = "headless")]
mod headless_session;
#[cfg(feature = "headless")]
pub use headless::{
    headless_compositor, initialize_headless_platform, is_headless_window, key_event as headless_key_event,
    last_frame as headless_last_frame, last_frame_number as headless_last_frame_number, release_headless_compositor,
    FerroHeadlessPlatformExtensions, FerroTestApplicationAttribute, FerroTestAssembly, FerroTestIsolationAttribute,
    FerroTestIsolationLevel, HeadlessUnitTestSession, HeadlessUnitTestTask, HeadlessWindowExtensions,
    SharedHeadlessOptionsExt,
};
#[cfg(all(target_os = "macos", feature = "headless-metal"))]
pub use headless::{initialize_headless_metal, FerroHeadlessMetalExtensions, MetalFramePresentation};
#[cfg(feature = "headless-vulkan")]
pub use headless::{initialize_headless_vulkan, FerroHeadlessVulkanExtensions};
#[cfg(feature = "headless")]
pub use headless::stand_in as headless_stand_in;

#[cfg(feature = "headless-vnc")]
pub mod headless_vnc;
#[cfg(feature = "headless-vnc")]
pub use headless_vnc::{HeadlessVncFramebufferSource, HeadlessVncPlatformExtensions};

#[cfg(feature = "browser")]
pub mod browser;
#[cfg(feature = "browser")]
pub use browser::{
    browser_keyboard, default_browser_platform_options, default_browser_renderer, pre_setup_browser,
    register_browser_platform, register_progpu_renderer, BrowserAccessibilityExt, BrowserAppBuilder,
    BrowserElementBridgeExt, BrowserRendererExt, BrowserSingleViewLifetime, FerroView as BrowserFerroView,
};

#[cfg(feature = "browser-autofill")]
pub mod browser_autofill;
#[cfg(feature = "browser-autofill")]
pub use browser_autofill::{register_browser_autofill, BrowserAutofill};

#[cfg(feature = "browser-printing")]
pub mod browser_printing;
#[cfg(feature = "browser-printing")]
mod browser_svg_page;
#[cfg(feature = "browser-printing")]
pub use browser_printing::{register_browser_print_provider, BrowserPrintProvider, BROWSER_PRINTER_ID};

#[cfg(all(target_arch = "wasm32", feature = "browser-live-inspector"))]
pub mod browser_live_inspector;

#[cfg(feature = "android")]
pub mod android;
#[cfg(feature = "android")]
pub use android::ApplicationLifetime as AndroidApplicationLifetime;
#[cfg(all(feature = "android", target_os = "android"))]
pub use android::{
    current_android_lifetime, initialize_android_platform, on_load as android_on_load, AndroidApplicationExtensions,
    FerroAndroidApplicationExt, FerroViewExt as AndroidFerroViewExt,
};

#[cfg(feature = "android-printing")]
pub mod android_printing;
#[cfg(all(feature = "android-printing", target_os = "android"))]
pub use android_printing::{register_android_print_provider, AndroidPrintProvider};

#[cfg(all(target_os = "android", feature = "android-live-inspector"))]
pub mod android_live_inspector;

#[cfg(all(test, feature = "skia-core"))]
mod skia_drawing_context_helper_tests;
