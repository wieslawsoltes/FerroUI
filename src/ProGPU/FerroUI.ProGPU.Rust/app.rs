//! Entry point of the pure-Rust ProGPU backend in the FerroUI application builder.

use crate::direct_ot_shaper::DirectOpenTypeTextShaper;
use crate::font_manager::ProGpuFontManager;
use crate::platform::ProGpuPlatformRenderInterface;
use crate::text_shaper::ProGpuTextShaper;
use ferroui_base::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use ferroui_base::FerroLocator;
#[cfg(feature = "app-builder")]
use ferroui_controls::AppBuilder;
use std::rc::Rc;

/// Constructs standalone pure-Rust ProGPU render interface, font manager, and text shaper without touching [`FerroLocator`].
pub fn create_standalone() -> (Rc<dyn IPlatformRenderInterface>, Rc<dyn IFontManagerImpl>, Rc<dyn ITextShaperImpl>) {
    let use_direct_ot = std::env::var("FERROUI_TEXT_SHAPER")
        .ok()
        .is_some_and(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "direct-ot" | "direct_ot" | "directot"
            )
        });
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
///
/// Honors `FERROUI_TEXT_SHAPER=direct-ot` to select the pure-Rust [`DirectOpenTypeTextShaper`].
pub fn initialize_text_shaping() {
    let use_direct_ot = std::env::var("FERROUI_TEXT_SHAPER")
        .ok()
        .is_some_and(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "direct-ot" | "direct_ot" | "directot"
            )
        });
    let text_shaper: Rc<dyn ITextShaperImpl> = if use_direct_ot {
        Rc::new(DirectOpenTypeTextShaper::new())
    } else {
        Rc::new(ProGpuTextShaper::new())
    };
    FerroLocator::current_mutable()
        .bind::<dyn ITextShaperImpl>()
        .to_constant(text_shaper);
}

/// Registers the pure-Rust [`DirectOpenTypeTextShaper`] in the service locator.
pub fn initialize_direct_ot_text_shaping() {
    let text_shaper: Rc<dyn ITextShaperImpl> = Rc::new(DirectOpenTypeTextShaper::new());
    FerroLocator::current_mutable()
        .bind::<dyn ITextShaperImpl>()
        .to_constant(text_shaper);
}

/// Pure-Rust ProGPU backend extension on [`AppBuilder`].
#[cfg(feature = "app-builder")]
pub trait ProGpuRustApplicationExtensions {
    /// Draws the application with the pure-Rust `ProGPU.Rust` backend (`wgpu 30` + `NativeEngine`)
    /// and shapes text with `ProGPU.Rust`'s pure-Rust OpenType font catalog and shaper.
    fn use_progpu_rust(&self) -> AppBuilder;

    /// Draws the application with the pure-Rust `ProGPU.Rust` backend and shapes text using
    /// [`DirectOpenTypeTextShaper`] (with automatic fallback to [`ProGpuTextShaper`]).
    fn use_progpu_rust_direct_ot(&self) -> AppBuilder;
}

#[cfg(feature = "app-builder")]
impl ProGpuRustApplicationExtensions for AppBuilder {
    fn use_progpu_rust(&self) -> AppBuilder {
        self.use_rendering_subsystem(initialize, "ProGPU.Rust")
            .use_text_shaping_subsystem(initialize_text_shaping, "ProGPU.Rust")
    }

    fn use_progpu_rust_direct_ot(&self) -> AppBuilder {
        self.use_rendering_subsystem(initialize, "ProGPU.Rust")
            .use_text_shaping_subsystem(initialize_direct_ot_text_shaping, "ProGPU.Rust-DirectOT")
    }
}
