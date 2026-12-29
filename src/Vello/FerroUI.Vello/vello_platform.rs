use crate::platform_render_interface::PlatformRenderInterface;
use crate::vello_options::VelloOptions;
use crate::font_manager_impl::FontManagerImpl;
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface};
use ferroui_rendering_contracts::{FerroLocator, Vector};
use std::rc::Rc;

/// The options of the backend, for every thread.
static OPTIONS: std::sync::RwLock<Option<VelloOptions>> = std::sync::RwLock::new(None);

/// Vello platform initializer.
pub struct VelloPlatform;

impl VelloPlatform {
    /// Initializes the Vello platform with the default options.
    pub fn initialize() {
        Self::initialize_with_options(VelloOptions::default());
    }

    /// Constructs a standalone Vello render interface and font manager without touching [`FerroLocator`].
    pub fn create_standalone(options: VelloOptions) -> (Rc<dyn IPlatformRenderInterface>, Rc<dyn IFontManagerImpl>) {
        *OPTIONS.write().unwrap_or_else(|e| e.into_inner()) = Some(options);
        let render_interface: Rc<dyn IPlatformRenderInterface> = Rc::new(PlatformRenderInterface::new(options));
        let font_manager: Rc<dyn IFontManagerImpl> = Rc::new(FontManagerImpl::new());
        (render_interface, font_manager)
    }

    /// Initializes the Vello platform: registers the render interface and
    /// the font manager in the service locator.
    pub fn initialize_with_options(options: VelloOptions) {
        let (render_interface, font_manager) = Self::create_standalone(options);

        FerroLocator::current_mutable()
            .bind::<dyn IPlatformRenderInterface>()
            .to_constant(render_interface)
            .bind::<dyn IFontManagerImpl>()
            .to_constant(font_manager);
    }

    /// The options the backend was initialized with. Read by the thread
    /// that draws, which has no service locator of its own.
    pub fn options() -> Option<VelloOptions> {
        *OPTIONS.read().unwrap_or_else(|e| e.into_inner())
    }

    /// Default DPI.
    pub fn default_dpi() -> Vector {
        Vector::new(96.0, 96.0)
    }
}
