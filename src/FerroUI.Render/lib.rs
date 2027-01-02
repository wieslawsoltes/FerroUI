//! Standalone multi-backend 2D rendering facade for FerroUI.
//!
//! `ferroui-render` compiles completely free of `ferroui-base`, `ferroui-controls`,
//! and `ferroui-dialogs`, exposing an ergonomic immediate-mode 2D rendering API
//! ([`Renderer`], [`Surface`], [`Frame`], [`Canvas`], [`Paint`], [`TextStyle`],
//! [`PathBuilder`], [`OffscreenTarget`]) over whichever backends are enabled
//! (`vello-cpu`, `vello`, `skia`, `quartz`, `direct2d`, `harfbuzz`) plus optional
//! [`ferroui-window`](ferroui_window) integration (`feature = "window"`) and full
//! escape hatches to [`ferroui_rendering_contracts`] & [`ferroui_graphics_contracts`].

pub mod bitmap;
pub mod canvas;
pub mod error;
pub mod external_texture;
pub mod geom;
pub mod paint;
pub mod renderer;
pub mod target;
pub mod text;

pub use bitmap::Bitmap;
pub use canvas::{AsBitmapImpl, AsGeometryImpl, AsGlyphRunImpl, Canvas};
pub use error::{RenderError, Result};
pub use external_texture::{
    ExternalTextureDescriptor, ExternalTextureHandleKind, ExternalTextureLease,
    MAX_EXTERNAL_TEXTURE_SIDE,
};
pub use geom::Geometry;
pub use paint::{
    BrushSpec, ConicGradient, GradientStop, ImageBrush, LinearGradient, Paint, PathBuilder, Pen, RadialGradient,
    StrokeStyle, TextStyle,
};
pub use renderer::{RenderBackendKind, Renderer};
pub use target::{Frame, OffscreenTarget, PixelBuffer, Surface};
pub use text::{measure_and_shape, ShapedRun, TextLayoutMetrics};

pub use ferroui_geometry::{
    self as geometry, CornerRadius, Matrix, PixelPoint, PixelRect, PixelSize, Point, Rect, RelativePoint, RelativeRect,
    RelativeScalar, RelativeUnit, RoundedRect, Size, Thickness, Vector,
};
pub use ferroui_graphics_contracts::{
    self as graphics, platform::IPlatformGraphics, AlphaFormat, Color, Colors, PixelFormat,
};
pub use ferroui_platform_core as core;
pub use ferroui_rendering_contracts::{
    self as contracts,
    media::{
        imaging::BitmapBlendingMode,
        immutable::ImmutablePen,
        AlignmentX, AlignmentY, FillRule, FontStretch, FontStyle, FontWeight, GeometryCombineMode, GlyphTypeface,
        GradientSpreadMethod, IBrush, IImmutableBrush, IPen, PenLineCap, PenLineJoin, Stretch, SweepDirection,
        TileMode,
    },
    IBitmapImpl, IDrawingContextImpl, IFontManagerImpl, IGeometryImpl, IGlyphRunImpl, IPlatformRenderInterface,
    IPlatformRenderInterfaceContext, IRenderTarget, IRenderTargetBitmapImpl, ITextShaperImpl, PaddedBool32,
    SharedBitmapImpl, UiGlyphRunHeader, UiGlyphRunItem, UiPrimitiveBatch, UiQuad, UiShadow, UiSpriteHeader,
    UiSpriteItem, UI_PRIMITIVE_HAS_CLIP, UI_QUAD_HAS_BORDER, UI_QUAD_HAS_CLIP, UI_QUAD_HAS_FILL, UI_QUAD_IS_ROUNDED,
};

#[cfg(feature = "harfbuzz")]
pub use ferroui_harfbuzz as harfbuzz;
#[cfg(feature = "progpu")]
pub use ferroui_progpu as progpu;
#[cfg(feature = "skia")]
pub use ferroui_skia as skia;
#[cfg(feature = "vello-cpu")]
pub use ferroui_vello as vello;
#[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
pub use ferroui_quartz as quartz;
#[cfg(all(feature = "direct2d", windows))]
pub use ferroui_direct2d as direct2d;
#[cfg(feature = "window")]
pub use ferroui_window as window;

use std::rc::Rc;

/// Standalone bundle of 2D render interface, font manager, and optional text shaper
/// created without registering into a global service locator.
pub struct StandaloneRenderBackend {
    pub render_interface: Rc<dyn IPlatformRenderInterface>,
    pub font_manager: Rc<dyn IFontManagerImpl>,
    pub text_shaper: Option<Rc<dyn ITextShaperImpl>>,
}

impl StandaloneRenderBackend {
    /// Creates a standalone hardware-accelerated ProGPU backend.
    #[cfg(feature = "progpu")]
    pub fn progpu() -> Self {
        let (render_interface, font_manager, text_shaper) = ferroui_progpu::create_standalone();
        Self { render_interface, font_manager, text_shaper: Some(text_shaper) }
    }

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
    #[cfg(feature = "vello-cpu")]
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
        let (render_interface, font_manager, text_shaper) =
            ferroui_direct2d::Direct2DRenderInterface::create_standalone();
        Self { render_interface, font_manager, text_shaper: Some(text_shaper) }
    }

    /// Converts this raw backend bundle into a high-level [`Renderer`].
    pub fn into_renderer(self, kind: RenderBackendKind) -> Renderer {
        Renderer::from_parts(kind, self.render_interface, self.font_manager, self.text_shaper, None)
    }
}

#[cfg(all(test, feature = "vello-cpu"))]
mod tests {
    use super::*;

    #[test]
    fn offscreen_vector_and_text_render_to_valid_png_and_pixels() {
        let renderer = Renderer::vello_cpu();
        assert_eq!(renderer.backend_kind(), RenderBackendKind::VelloCpu);

        let target = renderer.create_offscreen(256, 128);
        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0x12, 0x1A, 0x2A));
            canvas.draw_round_rect(
                Rect::new(16.0, 16.0, 224.0, 96.0),
                12.0,
                &Paint::fill_rgb(0x28, 0x44, 0x70).with_stroke(Color::from_rgb(0x66, 0xCC, 0xFF), 2.5),
            );
            canvas.draw_circle(Point::new(64.0, 64.0), 24.0, &Paint::fill_rgb(0xFF, 0x99, 0x22));
            canvas.draw_path(
                |path| {
                    path.move_to(Point::new(110.0, 92.0))
                        .line_to(Point::new(145.0, 36.0))
                        .line_to(Point::new(180.0, 92.0))
                        .close();
                },
                &Paint::fill_rgb(0x33, 0xDD, 0x88),
            );

            // Attempt HarfBuzz text rendering when a system font is installed.
            #[cfg(feature = "harfbuzz")]
            {
                let _ = canvas.draw_text(
                    "FerroUI",
                    Point::new(112.0, 68.0),
                    &TextStyle::new(20.0, Color::from_rgb(0xFF, 0xFF, 0xFF)),
                );
            }
        });

        let pixels = target.read_pixels();
        assert_eq!(pixels.width, 256);
        assert_eq!(pixels.height, 128);
        assert!(!pixels.pixels.is_empty());

        // Corner background pixel should be dark navy; circle center should be bright orange.
        let bg = pixels.rgba_pixel(2, 2).expect("bg pixel");
        let circle = pixels.rgba_pixel(64, 64).expect("circle pixel");
        assert_ne!(bg, circle, "rendered shapes should differ from clear color");
        assert!(circle[0] > 200, "circle red channel expected > 200, got {circle:?}");

        // Encode as PNG and verify signature.
        let png_bytes = target.encode_png().expect("encode_png");
        assert!(png_bytes.len() > 100, "PNG output should be non-empty");
        assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");
    }
}
