//! Standalone multi-backend 2D rendering facade for FerroUI.
//!
//! Compiles completely free of `ferroui-controls`, providing zero-locator constructors
//! for whichever backend features are enabled (`skia`, `vello`, `quartz`, `direct2d`,
//! `harfbuzz`) over [`ferroui_rendering_contracts`].

pub use ferroui_geometry as geometry;
pub use ferroui_graphics_contracts as graphics;
pub use ferroui_rendering_contracts as contracts;

#[cfg(feature = "harfbuzz")]
pub use ferroui_harfbuzz as harfbuzz;
#[cfg(feature = "skia")]
pub use ferroui_skia as skia;
#[cfg(feature = "vello")]
pub use ferroui_vello as vello;
#[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
pub use ferroui_quartz as quartz;
#[cfg(all(feature = "direct2d", windows))]
pub use ferroui_direct2d as direct2d;

use ferroui_rendering_contracts::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use std::rc::Rc;

/// Standalone bundle of 2D render interface, font manager, and optional text shaper
/// created without registering into a global service locator.
pub struct StandaloneRenderBackend {
    pub render_interface: Rc<dyn IPlatformRenderInterface>,
    pub font_manager: Rc<dyn IFontManagerImpl>,
    pub text_shaper: Option<Rc<dyn ITextShaperImpl>>,
}

impl StandaloneRenderBackend {
    /// Creates a standalone Skia backend paired with HarfBuzz (when `harfbuzz` is enabled).
    #[cfg(feature = "skia")]
    pub fn skia(options: ferroui_skia::SkiaOptions) -> Self {
        let (render_interface, font_manager) = ferroui_skia::SkiaPlatform::create_standalone(options);
        #[cfg(feature = "harfbuzz")]
        let text_shaper = Some(ferroui_harfbuzz::HarfBuzzPlatform::create_standalone());
        #[cfg(not(feature = "harfbuzz"))]
        let text_shaper = None;
        Self { render_interface, font_manager, text_shaper }
    }

    /// Creates a standalone pure-Rust Vello backend paired with HarfBuzz (when `harfbuzz` is enabled).
    #[cfg(feature = "vello")]
    pub fn vello(options: ferroui_vello::VelloOptions) -> Self {
        let (render_interface, font_manager) = ferroui_vello::VelloPlatform::create_standalone(options);
        #[cfg(feature = "harfbuzz")]
        let text_shaper = Some(ferroui_harfbuzz::HarfBuzzPlatform::create_standalone());
        #[cfg(not(feature = "harfbuzz"))]
        let text_shaper = None;
        Self { render_interface, font_manager, text_shaper }
    }

    /// Creates a standalone Apple Quartz/CoreText backend.
    #[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
    pub fn quartz() -> Self {
        let (render_interface, font_manager, text_shaper) = ferroui_quartz::QuartzRenderInterface::create_standalone();
        Self { render_interface, font_manager, text_shaper: Some(text_shaper) }
    }

    /// Creates a standalone Windows Direct2D/DirectWrite backend.
    #[cfg(all(feature = "direct2d", windows))]
    pub fn direct2d() -> Self {
        let (render_interface, font_manager, text_shaper) = ferroui_direct2d::Direct2DRenderInterface::create_standalone();
        Self { render_interface, font_manager, text_shaper: Some(text_shaper) }
    }
}
