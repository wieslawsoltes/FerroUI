use super::{ISkiaGpuRenderSession, ISkiaGpuRenderTarget, ISkiaGrContext};
use crate::drawing_context_impl::CanvasSource;
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::IPlatformGraphicsContext;
use ferroui_rendering_contracts::reactive::IDisposable;
use ferroui_rendering_contracts::PixelSize;
use skia_safe::{Canvas, Surface, SurfaceProps};
use std::rc::Rc;

/// Custom Skia GPU instance.
///
/// A graphics context that already is a Skia GPU announces it through its
/// optional features: `try_get_feature(TypeId::of::<dyn ISkiaGpu>())` returns
/// an `Rc<dyn ISkiaGpu>`.
pub trait ISkiaGpu: IPlatformGraphicsContext {
    /// The platform graphics context the GPU renders with, if any.
    fn platform_graphics_context(&self) -> Option<Rc<dyn IPlatformGraphicsContext>>;

    /// Attempts to create a custom render target from the given surfaces.
    fn try_create_render_target(&self, surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>])
        -> Option<Rc<dyn ISkiaGpuRenderTarget>>;

    /// Whether a render target can be created from the given surfaces right
    /// now.
    fn is_ready_to_create_render_target(&self, surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>]) -> bool;

    /// Creates an offscreen render target surface.
    ///
    /// `session` is an optional current render session that might be affected
    /// by the surface creation; `surface_props` are the properties of the
    /// surface (the text rendering of the surface it is a layer of).
    fn try_create_surface(
        &self,
        size: PixelSize,
        session: Option<&Rc<dyn ISkiaGpuRenderSession>>,
        surface_props: &SurfaceProps,
    ) -> Option<Rc<dyn ISkiaSurface>>;

    /// The Skia GPU context, made current for as long as the result is not
    /// disposed.
    fn try_get_gr_context(&self) -> Option<ScopedGrContext>;

    /// Trims GPU caches and purgeable resources at `level`.
    fn trim_memory(&self, level: ferroui_rendering_contracts::platform::MemoryTrimLevel) {
        if let Some(gr) = self.try_get_gr_context() {
            gr.value().trim_memory(level);
            gr.dispose();
        }
    }

    /// Collects the public features this GPU exposes on [`crate::SkiaContext::public_features`].
    ///
    /// By default, adds [`IExternalObjectsRenderInterfaceContextFeature`] when advertised via
    /// [`IOptionalFeatureProvider::try_get_feature`]. Backends with extra public context features
    /// (such as OpenGL texture sharing) override this method.
    #[doc(hidden)]
    fn collect_public_features(
        &self,
        out: &mut std::collections::HashMap<std::any::TypeId, Rc<dyn std::any::Any>>,
    ) {
        let feature_type =
            std::any::TypeId::of::<dyn ferroui_rendering_contracts::platform::IExternalObjectsRenderInterfaceContextFeature>();
        if let Some(feature) = self.try_get_feature(feature_type) {
            out.insert(feature_type, feature);
        }
    }

    /// Renders a 3D scene on this GPU into an image drawable by `gr_context` (`#608`).
    ///
    /// Returns [`crate::scene3d::Scene3DGpuResult::OnCpu`] by default so GPUs without a 3D
    /// executor fall back to the CPU reference renderer cleanly.
    #[cfg(feature = "media3d")]
    #[doc(hidden)]
    fn draw_scene_3d(
        &self,
        _gr_context: &Rc<dyn ISkiaGrContext>,
        _scene: &std::sync::Arc<ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot>,
        _size: PixelSize,
        _scale: f64,
        _antialiased: bool,
        _origin: (i32, i32),
    ) -> crate::scene3d::Scene3DGpuResult {
        crate::scene3d::Scene3DGpuResult::OnCpu
    }
}

/// A Skia surface owned by a GPU, optionally with a faster way of copying it
/// to a canvas than drawing it.
pub trait ISkiaSurface {
    /// The Skia surface.
    fn surface(&self) -> Surface;

    /// Whether [`blit`](Self::blit) is supported.
    fn can_blit(&self) -> bool;

    /// Copies the surface to the canvas.
    fn blit(&self, canvas: &Canvas);

    /// [`blit`](Self::blit) with the `Src` blend mode onto a canvas the surface covers (the
    /// caller checked), replacing its pixels. Returns `false`, having drawn nothing, when the
    /// surface does not blit that way.
    fn blit_replacing(&self, canvas: &Canvas) -> bool {
        let _ = canvas;
        false
    }

    /// Moves pixels of the surface before the next frame is drawn on it
    /// (`IDrawingContextLayerImpl::move_pixels`), on the GPU. `false`, having moved nothing, by
    /// default.
    fn move_pixels(&self, moves: &[ferroui_rendering_contracts::platform::MovedPixels]) -> bool {
        let _ = moves;
        false
    }

    /// The rows of pixels the next frame drawn on the surface can change
    /// (`IDrawingContextLayerImpl::set_frame_dirty_rows`); a surface that draws its frames whole
    /// ignores it.
    fn set_frame_dirty_rows(&self, rows: Option<(i32, i32)>) {
        let _ = rows;
    }

    /// Records a pipelined frame one band at a time (`IDrawingContextLayerImpl::record_in_bands`,
    /// #1364), invoking `record` with `(left, top, right, bottom)` pixel bounds and a recorder
    /// `CanvasSource` for each dirty band. Returns `true` when the surface handled the frame;
    /// `false` falls back to `begin_recorded_frame` / direct drawing.
    fn record_in_bands(
        &self,
        dirty_rows: Option<(i32, i32)>,
        record: &mut dyn FnMut((i32, i32, i32, i32), CanvasSource),
    ) -> bool {
        let _ = (dirty_rows, record);
        false
    }

    /// Begins a frame that the drawing context records as a picture, which the surface draws
    /// by itself when the drawing context is disposed, instead of a frame drawn on the canvas
    /// of [`surface`](Self::surface). `None` (the default): the frame is drawn on that canvas,
    /// and [`end_drawn_frame`](Self::end_drawn_frame) is called when its drawing context is
    /// disposed. A surface may answer differently from one frame to the next.
    fn begin_recorded_frame(&self) -> Option<CanvasSource> {
        None
    }

    /// The drawing context of a frame drawn on the canvas of [`surface`](Self::surface) was
    /// disposed: a call of `surface` from now on is a read of the surface, not the frame's.
    fn end_drawn_frame(&self) {}

    /// Whether the surface holds a frame that was drawn and that its
    /// [`blit`](Self::blit) does not show yet
    /// (`IDrawingContextLayerImpl::has_pending_frame`). `false` by default.
    fn has_pending_frame(&self) -> bool {
        false
    }

    /// Makes [`blit`](Self::blit) show every frame that was drawn
    /// (`IDrawingContextLayerImpl::complete_pending_frame`). Nothing by default.
    fn complete_pending_frame(&self) {}

    /// Whether the next frame of the surface is better drawn before the rendering session of
    /// the frame begins (`IDrawingContextLayerImpl::draws_ahead_of_target`). `false` by
    /// default.
    fn draws_ahead_of_target(&self) -> bool {
        false
    }

    /// Releases the surface.
    fn dispose(&self);
}

/// A Skia GPU context together with what has to be undone when the caller is
/// done with it (typically restoring the previously current platform
/// context).
pub struct ScopedGrContext {
    value: Rc<dyn ISkiaGrContext>,
    on_dispose: Option<Rc<dyn IDisposable>>,
}

impl ScopedGrContext {
    /// Creates a scoped context. `on_dispose` is disposed with the scope.
    pub fn new(value: Rc<dyn ISkiaGrContext>, on_dispose: Option<Rc<dyn IDisposable>>) -> Self {
        Self { value, on_dispose }
    }

    /// The Skia GPU context.
    pub fn value(&self) -> &Rc<dyn ISkiaGrContext> {
        &self.value
    }

    /// Ends the scope.
    pub fn dispose(mut self) {
        if let Some(on_dispose) = self.on_dispose.take() {
            on_dispose.dispose();
        }
    }
}
