//! The entry of the backend in the application builder.

use crate::direct_ot_shaper::DirectOpenTypeTextShaper;
use crate::font_manager::ProGpuFontManager;
use crate::platform::ProGpuPlatformRenderInterface;
use crate::text_shaper::ProGpuTextShaper;
use ferroui_base::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use ferroui_base::FerroLocator;
#[cfg(feature = "app-builder")]
use ferroui_controls::AppBuilder;
use std::rc::Rc;

/// Constructs standalone ProGPU render interface, font manager, and text shaper without touching [`FerroLocator`].
pub fn create_standalone() -> (Rc<dyn IPlatformRenderInterface>, Rc<dyn IFontManagerImpl>, Rc<dyn ITextShaperImpl>) {
    let use_direct_ot = std::env::var("FERROUI_TEXT_SHAPER")
        .ok()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "direct-ot" | "direct_ot" | "directot"));
    let text_shaper: Rc<dyn ITextShaperImpl> = if use_direct_ot {
        Rc::new(DirectOpenTypeTextShaper::new())
    } else {
        Rc::new(ProGpuTextShaper::new())
    };
    (
        Rc::new(ProGpuPlatformRenderInterface::new()),
        Rc::new(ProGpuFontManager::new()),
        text_shaper,
    )
}

/// Registers the render interface and the font manager of the backend in the service locator.
pub fn initialize() {
    let render_interface: Rc<dyn IPlatformRenderInterface> = Rc::new(ProGpuPlatformRenderInterface::new());
    let font_manager: Rc<dyn IFontManagerImpl> = Rc::new(ProGpuFontManager::new());
    FerroLocator::current_mutable()
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(render_interface)
        .bind::<dyn IFontManagerImpl>()
        .to_constant(font_manager);
}

/// Registers the text shaper of the backend in the service locator.
///
/// Honors `FERROUI_TEXT_SHAPER=direct-ot` to select the pure-Rust [`DirectOpenTypeTextShaper`].
pub fn initialize_text_shaping() {
    let use_direct_ot = std::env::var("FERROUI_TEXT_SHAPER")
        .ok()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "direct-ot" | "direct_ot" | "directot"));
    let text_shaper: Rc<dyn ITextShaperImpl> = if use_direct_ot {
        Rc::new(DirectOpenTypeTextShaper::new())
    } else {
        Rc::new(ProGpuTextShaper::new())
    };
    FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(text_shaper);
}

/// Registers the pure-Rust [`DirectOpenTypeTextShaper`] in the service locator.
pub fn initialize_direct_ot_text_shaping() {
    let text_shaper: Rc<dyn ITextShaperImpl> = Rc::new(DirectOpenTypeTextShaper::new());
    FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(text_shaper);
}

/// The ProGPU backend in the application builder.
#[cfg(feature = "app-builder")]
pub trait ProGpuApplicationExtensions {
    /// Draws the application with the ProGPU backend and lays its text out with the text stack
    /// of the engine: the catalog of the system fonts, the faces and the OpenType shaper. An
    /// application has one render backend and one text shaper: these or others, the last ones
    /// chosen (a text shaper named after this call replaces the one of the engine).
    fn use_progpu(&self) -> AppBuilder;

    /// Draws the application with the ProGPU backend and shapes text using the pure-Rust
    /// [`DirectOpenTypeTextShaper`] (with automatic fallback to [`ProGpuTextShaper`] for complex
    /// scripts).
    fn use_progpu_direct_ot(&self) -> AppBuilder;
}

#[cfg(feature = "app-builder")]
impl ProGpuApplicationExtensions for AppBuilder {
    fn use_progpu(&self) -> AppBuilder {
        self.use_rendering_subsystem(initialize, "ProGPU").use_text_shaping_subsystem(initialize_text_shaping, "ProGPU")
    }

    fn use_progpu_direct_ot(&self) -> AppBuilder {
        self.use_rendering_subsystem(initialize, "ProGPU")
            .use_text_shaping_subsystem(initialize_direct_ot_text_shaping, "ProGPU-DirectOT")
    }
}
