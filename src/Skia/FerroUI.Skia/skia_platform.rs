use crate::platform_render_interface::PlatformRenderInterface;
use crate::skia_options::SkiaOptions;
use crate::font_manager_impl::FontManagerImpl;
use ferroui_base::platform::{IFontManagerImpl, IPlatformRenderInterface};
use ferroui_base::{FerroLocator, Vector};
use std::rc::Rc;

/// The options of the backend, for every thread.
static OPTIONS: std::sync::RwLock<Option<SkiaOptions>> = std::sync::RwLock::new(None);

/// Skia platform initializer.
pub struct SkiaPlatform;

impl SkiaPlatform {
    /// Initializes the Skia platform with the default options.
    pub fn initialize() {
        Self::initialize_with_options(SkiaOptions::default());
    }

    /// Constructs a standalone Skia render interface and font manager without touching [`FerroLocator`].
    pub fn create_standalone(options: SkiaOptions) -> (Rc<dyn IPlatformRenderInterface>, Rc<dyn IFontManagerImpl>) {
        *OPTIONS.write().unwrap_or_else(|e| e.into_inner()) = Some(options);
        let render_interface: Rc<dyn IPlatformRenderInterface> =
            Rc::new(PlatformRenderInterface::new(options.max_gpu_resource_size_bytes, options.use_stencil_buffers));
        let font_manager: Rc<dyn IFontManagerImpl> = Rc::new(FontManagerImpl::new());
        (render_interface, font_manager)
    }

    /// Initializes the Skia platform: registers the render interface in the
    /// service locator.
    pub fn initialize_with_options(options: SkiaOptions) {
        let (render_interface, font_manager) = Self::create_standalone(options);

        FerroLocator::current_mutable()
            .bind::<dyn IPlatformRenderInterface>()
            .to_constant(render_interface)
            .bind::<dyn IFontManagerImpl>()
            .to_constant(font_manager);
    }

    /// The options the backend was initialized with. Read by the thread
    /// that draws, which has no service locator of its own.
    pub fn options() -> Option<SkiaOptions> {
        *OPTIONS.read().unwrap_or_else(|e| e.into_inner())
    }

    /// Default DPI.
    pub fn default_dpi() -> Vector {
        Vector::new(96.0, 96.0)
    }

    /// Whether Skia Graphite is compiled into this build (#2404).
    pub fn is_graphite_available() -> bool {
        cfg!(ferro_skia_graphite)
    }

    /// Whether Skia Ganesh is compiled into this build (#2404).
    pub fn is_ganesh_available() -> bool {
        cfg!(any(
            ferro_skia_ganesh_gl,
            ferro_skia_vulkan,
            all(target_vendor = "apple", ferro_skia_apple_ganesh)
        ))
    }
}
