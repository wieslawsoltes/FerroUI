use crate::ensure_default_factories_registered;
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface};
use ferroui_rendering_contracts::Vector;
use ferroui_skia_core::SkiaOptions;
use std::rc::Rc;

/// Skia platform initializer.
pub struct SkiaPlatform;

impl SkiaPlatform {
    /// Initializes the Skia platform with the default options.
    pub fn initialize() {
        ensure_default_factories_registered();
        ferroui_skia_core::SkiaPlatform::initialize();
    }

    /// Constructs a standalone Skia render interface and font manager without touching the service locator.
    pub fn create_standalone(options: SkiaOptions) -> (Rc<dyn IPlatformRenderInterface>, Rc<dyn IFontManagerImpl>) {
        ensure_default_factories_registered();
        ferroui_skia_core::SkiaPlatform::create_standalone(options)
    }

    /// Initializes the Skia platform: registers the render interface in the service locator.
    pub fn initialize_with_options(options: SkiaOptions) {
        ensure_default_factories_registered();
        ferroui_skia_core::SkiaPlatform::initialize_with_options(options);
    }

    /// The options the backend was initialized with.
    pub fn options() -> Option<SkiaOptions> {
        ferroui_skia_core::SkiaPlatform::options()
    }

    /// Default DPI.
    pub fn default_dpi() -> Vector {
        ferroui_skia_core::SkiaPlatform::default_dpi()
    }

    /// Whether Skia Graphite is available in this build (#2404, #2423).
    pub fn is_graphite_available() -> bool {
        ensure_default_factories_registered();
        ferroui_skia_core::SkiaPlatform::is_graphite_available()
    }

    /// Whether Skia Ganesh is available in this build (#2404, #2423).
    pub fn is_ganesh_available() -> bool {
        ensure_default_factories_registered();
        ferroui_skia_core::SkiaPlatform::is_ganesh_available()
    }
}
