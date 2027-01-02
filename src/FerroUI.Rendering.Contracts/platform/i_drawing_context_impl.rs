use super::{
    IBitmapImpl, IDrawingContextImplWithEffects, IDrawingContextImplWithFragments, IDrawingContextImplWithLayerEffects, IDrawingContextImplWithScene3D, IDrawingContextWithAcrylicLikeSupport, IGeometryImpl, IGlyphRunImpl,
    IPlatformRenderInterfaceRegion, LtrbPixelRect,
};
use crate::media::{BoxShadows, Color, IBrush, IPen, RenderOptions};
use crate::media::imaging::BitmapBlendingMode;
use crate::{Matrix, PixelSize, Point, Rect, RoundedRect};
use std::any::{Any, TypeId};
use std::rc::Rc;

/// Defines the interface through which drawing occurs: the backend end of a
/// drawing context.
pub trait IDrawingContextImpl {
    /// The current transform of the drawing context.
    fn transform(&self) -> Matrix;

    /// Sets the current transform of the drawing context.
    fn set_transform(&mut self, value: Matrix);

    /// Clears the render target to the specified color.
    fn clear(&mut self, color: Color);

    /// Composites color over the current clip, independently of transform.
    /// Drawing opacity and the requested blend apply; isolate destination-
    /// dependent modes in a layer. Clear keeps its replacement semantics.
    fn draw_color(&mut self, color: Color, blend: crate::media::imaging::BitmapBlendingMode);

    /// Draws a bitmap image.
    fn draw_bitmap(&mut self, source: &dyn IBitmapImpl, opacity: f64, source_rect: Rect, dest_rect: Rect);

    /// Draws a bitmap image through an opacity mask.
    fn draw_bitmap_with_mask(
        &mut self,
        source: &dyn IBitmapImpl,
        opacity_mask: &dyn IBrush,
        opacity_mask_rect: Rect,
        dest_rect: Rect,
    );

    /// Draws a line.
    fn draw_line(&mut self, pen: Option<&dyn IPen>, p1: Point, p2: Point);

    /// Draws a geometry.
    fn draw_geometry(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, geometry: &dyn IGeometryImpl);

    /// Draws a rectangle with the specified brush and pen.
    ///
    /// The brush and the pen can both be `None`. If the brush is `None`, no
    /// fill is performed. If the pen is `None`, no stroke is performed. If
    /// both are `None`, the call is a no-op.
    fn draw_rectangle(
        &mut self,
        brush: Option<&dyn IBrush>,
        pen: Option<&dyn IPen>,
        rect: RoundedRect,
        box_shadows: &BoxShadows,
    );

    /// Draws a region with the specified brush and pen.
    fn draw_region(
        &mut self,
        brush: Option<&dyn IBrush>,
        pen: Option<&dyn IPen>,
        region: &dyn IPlatformRenderInterfaceRegion,
    );

    /// Draws an ellipse with the specified brush and pen.
    fn draw_ellipse(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, rect: Rect);

    /// Draws a glyph run.
    fn draw_glyph_run(&mut self, foreground: Option<&dyn IBrush>, glyph_run: &dyn IGlyphRunImpl);

    /// Creates a new layer: an offscreen render target compatible with this
    /// drawing context that can be blitted back onto it.
    fn create_layer(&mut self, size: PixelSize) -> Rc<dyn IDrawingContextLayerImpl>;

    /// Creates a temporary surface whose bitmap draws retain its image storage
    /// after the surface is disposed. Backends with borrowed framebuffer layers
    /// must use an owned surface here instead of their blit-optimized layer.
    fn create_temporary_layer(&mut self, size: PixelSize) -> Rc<dyn IDrawingContextLayerImpl> {
        self.create_layer(size)
    }

    /// Lets a drawing-context adapter handle a native layer blit before the
    /// layer recovers its backend's concrete context type. A layer supporting
    /// adapters calls this from its `blit` implementation before downcasting.
    ///
    /// `true` means the adapter consumed the operation, including reporting an
    /// error through its own recording contract. `false` leaves the context
    /// unchanged and asks the layer to use its normal backend path. An adapter
    /// can validate a layer and delegate its blit to the wrapped context; it
    /// must not delegate back to itself.
    fn try_blit_layer(&mut self, _layer: &dyn IDrawingContextLayerImpl) -> bool {
        false
    }

    /// Whether the graph of an effect brush is evaluated in a scratch target of the size of the
    /// brush ([`create_temporary_layer`](Self::create_temporary_layer)) and drawn from it, rather
    /// than in layers pushed on this context. A backend whose pushed layers have the size of its
    /// whole target answers `true`: a small effect then costs targets of its own size, not of the
    /// size of the window. `false` by default: a backend whose layers are limited to their bounds
    /// and to the clip draws the graph in place, with no target of its own and no copy.
    fn prefers_bounded_effect_targets(&self) -> bool {
        false
    }

    /// Pushes a clip rectangle.
    fn push_clip(&mut self, clip: Rect);

    /// Pushes a rounded clip rectangle.
    fn push_clip_rounded(&mut self, clip: RoundedRect);

    /// Pushes a clip region.
    fn push_clip_region(&mut self, region: &dyn IPlatformRenderInterfaceRegion);

    /// Pops the latest pushed clip rectangle or region.
    fn pop_clip(&mut self);

    /// Enforces rendering to happen on an intermediate surface.
    fn push_layer(&mut self, bounds: Rect);

    /// Pops the latest pushed intermediate surface layer.
    fn pop_layer(&mut self);

    /// Begins one isolated group for vectors, text and images, composed with
    /// `blend` and multiplied by `opacity` when popped. Bounds are in the
    /// current coordinate space and are an allocation hint, not a clip.
    /// Returning false leaves every drawing state unchanged.
    fn try_push_compositing_layer(&mut self, _blend: BitmapBlendingMode, _opacity: f64, _bounds: Rect) -> bool {
        false
    }

    /// Pops a successful try_push_compositing_layer and restores its state.
    fn pop_compositing_layer(&mut self) {
        crate::refuse!(NotSupported, return, "This rendering backend does not support isolated compositing layers");
    }

    /// Pushes an opacity value.
    fn push_opacity(&mut self, opacity: f64, bounds: Option<Rect>);

    /// Pops the latest pushed opacity value.
    fn pop_opacity(&mut self);

    /// Pushes an opacity mask.
    fn push_opacity_mask(&mut self, mask: &dyn IBrush, bounds: Rect);

    /// Pops the latest pushed opacity mask.
    fn pop_opacity_mask(&mut self);

    /// Pushes a clip geometry.
    fn push_geometry_clip(&mut self, clip: &dyn IGeometryImpl);

    /// Pops the latest pushed geometry clip.
    fn pop_geometry_clip(&mut self);

    /// Pushes render options.
    fn push_render_options(&mut self, render_options: RenderOptions);

    /// Pops the latest pushed render options.
    fn pop_render_options(&mut self);

    /// Pushes text options for the drawing context.
    fn push_text_options(&mut self, text_options: crate::media::TextOptions);

    /// Pops the latest text options.
    fn pop_text_options(&mut self);

    /// Attempts to get an optional feature from the drawing context
    /// implementation; see
    /// [`IOptionalFeatureProvider`](super::IOptionalFeatureProvider).
    fn get_feature(&mut self, feature_type: TypeId) -> Option<Rc<dyn Any>>;

    /// The context viewed as [`IDrawingContextImplWithEffects`], when the
    /// backend can apply bitmap effects. This replaces the interface cast
    /// (`impl as IDrawingContextImplWithEffects`): a backend that implements
    /// the trait overrides this to return itself.
    fn as_drawing_context_impl_with_effects(&mut self) -> Option<&mut dyn IDrawingContextImplWithEffects> {
        None
    }

    /// The context viewed as [`IDrawingContextImplWithLayerEffects`], when
    /// the backend can compose a layer with a blend mode or through a colour
    /// matrix. A backend that implements the trait overrides this to return
    /// itself.
    fn as_drawing_context_impl_with_layer_effects(&mut self) -> Option<&mut dyn IDrawingContextImplWithLayerEffects> {
        None
    }

    /// The context viewed as [`IDrawingContextImplWithFragments`], when the
    /// backend can keep what is drawn as fragments and draw them again. A
    /// backend that implements the trait overrides this to return itself.
    fn as_drawing_context_impl_with_fragments(&mut self) -> Option<&mut dyn IDrawingContextImplWithFragments> {
        None
    }

    /// The context viewed as [`IDrawingContextImplWithScene3D`], when the
    /// backend can draw 3D scenes (`DrawScene3D`, #608). A backend that
    /// implements the trait overrides this to return itself; without it a
    /// scene draws nothing and is counted
    /// ([`scenes_not_drawn`](crate::rendering::scene3d::scenes_not_drawn)).
    fn as_drawing_context_impl_with_scene_3d(&mut self) -> Option<&mut dyn IDrawingContextImplWithScene3D> {
        None
    }

    /// The context viewed as [`IDrawingContextWithAcrylicLikeSupport`], when
    /// the backend can draw acrylic-like materials. This replaces the
    /// interface cast: a backend that implements the trait overrides this to
    /// return itself.
    fn as_drawing_context_with_acrylic_like_support(
        &mut self,
    ) -> Option<&mut dyn IDrawingContextWithAcrylicLikeSupport> {
        None
    }

    /// The context viewed as [`IDrawingContextImplWithEffectGraph`], when the backend can
    /// execute pass-fused multi-pass WGSL effect graphs and macOS 26 Liquid Glass natively
    /// in a single GPU command encoder. Legacy backends return `None`.
    fn as_drawing_context_impl_with_effect_graph(
        &mut self,
    ) -> Option<&mut dyn super::IDrawingContextImplWithEffectGraph> {
        None
    }

    /// Draws coalesced, draw-order-sorted UI primitive batches produced by the compositor's
    /// spatial `BoundsOrderIndex` pass (Modernization Track 4).
    ///
    /// Backends that support instanced UI pipelines override this to submit contiguous batches
    /// directly without per-item virtual dispatch; the default replays every primitive through
    /// the standard `IDrawingContextImpl` methods with pixel-identical output.
    fn draw_primitive_batches(&mut self, batches: &[crate::rendering::UiPrimitiveBatch<'_>]) {
        crate::rendering::replay_primitive_batches_default(self, batches);
    }

    /// Whether this drawing context opts into compositor-side [`UiPrimitiveBatch`] coalescing
    /// via [`draw_primitive_batches`](Self::draw_primitive_batches).
    fn prefers_primitive_batches(&self) -> bool {
        false
    }

    /// Horizontal Y-strip pixel row ranges `[top, bottom)` when the drawing context records into
    /// per-band partitioned streams (e.g., Skia Graphite pipelined layers, #1364).
    /// Returns `None` for non-banded contexts.
    fn band_y_bounds(&self) -> Option<&[(i32, i32)]> {
        None
    }

    /// Sets the active 8-bit band visibility bitmask (bit `k` set if the current visual's
    /// screen-space Y-bounds intersect band `k`) so banded recorders skip out-of-band draws (#1364).
    fn set_active_band_mask(&mut self, _mask: u8) {}

    /// Lets the backend recover its concrete type.
    fn as_any_mut(&mut self) -> &mut dyn Any;

    /// Finishes drawing and releases the context (presenting the frame where
    /// the context was created by a render target).
    fn dispose(&mut self);
}

/// A rectangle of a layer in which the pixels move ([`IDrawingContextLayerImpl::move_pixels`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovedPixels {
    pub area: LtrbPixelRect,
    /// How far they move, to the right and down.
    pub by: (i32, i32),
}

impl MovedPixels {
    /// The part of the rectangle that has its pixels from inside of the rectangle.
    pub fn kept(&self) -> Option<LtrbPixelRect> {
        let (area, (x, y)) = (self.area, self.by);
        let kept = LtrbPixelRect::new(
            area.left.max(area.left.saturating_add(x)),
            area.top.max(area.top.saturating_add(y)),
            area.right.min(area.right.saturating_add(x)),
            area.bottom.min(area.bottom.saturating_add(y)),
        );
        (kept.left < kept.right && kept.top < kept.bottom).then_some(kept)
    }
}

/// An offscreen surface that can be drawn into and blitted onto a compatible
/// drawing context.
pub trait IDrawingContextLayerImpl: IBitmapImpl {
    /// Does optimized blit with source OVER overlay mode.
    /// Implementations that downcast the destination should first offer the
    /// operation to [`IDrawingContextImpl::try_blit_layer`], allowing recording
    /// and validation adapters to inspect the source before a native escape.
    fn blit(&self, context: &mut dyn IDrawingContextImpl);

    /// Whether the layer can be blitted with [`blit`](Self::blit).
    fn can_blit(&self) -> bool;

    /// Draws the layer onto `context` replacing what the context has (the `Src` blend mode),
    /// when the layer covers all of it and the backend can: the pixels of a clear to transparent
    /// and a [`blit`](Self::blit) after it, without the clear and without reading the
    /// destination. Returns `false`, having drawn nothing, when it cannot; the caller then clears
    /// and blits.
    fn blit_replacing(&self, context: &mut dyn IDrawingContextImpl) -> bool {
        let _ = context;
        false
    }

    /// Tells the layer which rows of pixels the next frame drawn on it can change, from `top` to
    /// `bottom` (exclusive): the frame draws nothing outside them, and the layer keeps its pixels
    /// there. `None`: any row. A layer that draws its frames in parts (the bands of a pipelined
    /// layer) leaves out the parts outside the rows; any other layer ignores it.
    fn set_frame_dirty_rows(&self, rows: Option<(i32, i32)>) {
        let _ = rows;
    }

    /// Records a frame one band at a time when the layer pipelines its frames across multiple
    /// bands (#1364), so each band worker replays only the commands that touch its rows without
    /// building a picture R-tree on the render thread.
    ///
    /// `dirty_rows` bounds the rows the frame can change (as in [`set_frame_dirty_rows`]).
    /// `draw_band` is invoked once per dirty band with that band's pixel rectangle and a drawing
    /// context recording into that band's picture. Returns `true` when the layer handled the
    /// frame; `false` (the default) tells the caller to fall back to [`set_frame_dirty_rows`]
    /// and [`create_drawing_context`].
    fn record_in_bands(
        &self,
        dirty_rows: Option<(i32, i32)>,
        draw_band: &mut dyn FnMut(crate::platform::LtrbRect, &mut dyn IDrawingContextImpl),
    ) -> bool {
        let _ = (dirty_rows, draw_band);
        false
    }

    /// Moves pixels of the layer to another place in it, before the next frame is drawn into it.
    /// The rectangles of `moves` do not overlap. What of a rectangle has no pixels from inside of
    /// it afterwards is up to the layer: the frame draws it. Returns `false`, having moved nothing,
    /// when the layer cannot; `move_pixels(&[])` asks whether it can.
    ///
    /// The pixels stay on the GPU where the layer is there: a layer that would have to read them
    /// back says `false`. By default a layer moves none (desktop-performance.md, section 9.152).
    ///
    /// Not from upstream, which draws what moved again.
    fn move_pixels(&self, moves: &[MovedPixels]) -> bool {
        let _ = moves;
        false
    }

    /// Whether the layer's contents have been lost.
    fn is_corrupted(&self) -> bool;

    /// Creates a drawing context that draws into the layer.
    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl>;

    /// Whether the layer holds a frame back: the frame drawn into it last
    /// is not what [`blit`](Self::blit) shows yet, because the layer draws
    /// a frame while the one before it is presented
    /// (desktop-performance.md, section 9.33). The owner of such a layer
    /// presents once more when no further frame follows, after
    /// [`complete_pending_frame`](Self::complete_pending_frame).
    ///
    /// Not from upstream, where a layer is always drawn before it is
    /// blitted.
    fn has_pending_frame(&self) -> bool {
        false
    }

    /// Whether the next frame of the layer is better drawn before the
    /// drawing context of the render target it is blitted onto is created
    /// (`IRenderTarget::prepare_frame_ahead`; desktop-performance.md,
    /// section 9.51): the layer needs no drawing context of the target to
    /// be drawn, and it holds its frames back, so that drawing it first
    /// delays no frame. `false` by default.
    ///
    /// Not from upstream.
    fn draws_ahead_of_target(&self) -> bool {
        false
    }

    /// Completes the frame the layer holds back, so that the next
    /// [`blit`](Self::blit) shows it. For a tick that draws nothing into
    /// the layer: a tick that draws completes the frame before it by
    /// itself.
    fn complete_pending_frame(&self) {}

    /// The contents of the layer as a bitmap that can leave the render
    /// thread. A layer itself stays on the thread that created it.
    fn create_shared_snapshot(&self) -> std::sync::Arc<crate::platform::SharedBitmapImpl>;

    /// The layer as one that may be bound to the render context it was
    /// created with, if it is one.
    fn as_layer_with_render_context_affinity(&self) -> Option<&dyn IDrawingContextLayerWithRenderContextAffinityImpl> {
        None
    }

    /// Compares this layer's rendered frame against `reference` directly on the GPU when the
    /// backend supports GPU comparison (skipping full-frame readback when the frames match;
    /// #2368). Returns `Some(true)` if every pixel matches within `tolerance` (`0..=255`),
    /// `Some(false)` if at least one pixel differs, or `None` when GPU comparison is unavailable.
    #[cfg(any(test, feature = "testing", feature = "frame-capture"))]
    fn compare_frame_matches_on_gpu(
        &self,
        _reference: &crate::platform::SharedBitmapImpl,
        _tolerance: u8,
    ) -> Option<bool> {
        None
    }
}

/// A layer that may only be usable with the render context it was created
/// with.
pub trait IDrawingContextLayerWithRenderContextAffinityImpl: IDrawingContextLayerImpl {
    /// Whether the layer is bound to its render context.
    fn has_render_context_affinity(&self) -> bool;

    /// Creates a snapshot of the layer that is usable with any context.
    fn create_non_affined_snapshot(&self) -> std::sync::Arc<crate::platform::SharedBitmapImpl>;
}
