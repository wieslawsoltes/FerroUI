//! Entry point of the pure-Rust ProGPU backend in the FerroUI application builder.

use crate::font_manager::ProGpuFontManager;
use crate::platform::ProGpuPlatformRenderInterface;
use crate::text_shaper::ProGpuTextShaper;
use ferroui_base::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use ferroui_base::FerroLocator;
use ferroui_controls::AppBuilder;
use std::rc::Rc;

/// Registers the pure-Rust ProGPU render interface and font manager in the service locator.
pub fn initialize() {
    let render_interface: Rc<dyn IPlatformRenderInterface> =
        Rc::new(ProGpuPlatformRenderInterface::new());
    let font_manager: Rc<dyn IFontManagerImpl> = Rc::new(ProGpuFontManager::new());
    FerroLocator::current_mutable()
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(render_interface)
        .bind::<dyn IFontManagerImpl>()
        .to_constant(font_manager);
}

/// Registers the pure-Rust ProGPU OpenType text shaper in the service locator.
pub fn initialize_text_shaping() {
    let text_shaper: Rc<dyn ITextShaperImpl> = Rc::new(ProGpuTextShaper::new());
    FerroLocator::current_mutable()
        .bind::<dyn ITextShaperImpl>()
        .to_constant(text_shaper);
}

/// Pure-Rust ProGPU backend extension on [`AppBuilder`].
pub trait ProGpuRustApplicationExtensions {
    /// Draws the application with the pure-Rust `ProGPU.Rust` backend (`wgpu 30` + `NativeEngine`)
    /// and shapes text with `ProGPU.Rust`'s pure-Rust OpenType font catalog and shaper.
    fn use_progpu_rust(&self) -> AppBuilder;
}

impl ProGpuRustApplicationExtensions for AppBuilder {
    fn use_progpu_rust(&self) -> AppBuilder {
        self.use_rendering_subsystem(initialize, "ProGPU.Rust")
            .use_text_shaping_subsystem(initialize_text_shaping, "ProGPU.Rust")
    }
}
