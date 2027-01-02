//! Immediate-mode 2D drawing [`Canvas`] over any backend [`IDrawingContextImpl`]
//! with a unified clip/transform/opacity/layer/blend state stack.

use crate::bitmap::Bitmap;
use crate::error::Result;
use crate::geom::Geometry;
use crate::paint::{pen_ref, Paint, PathBuilder, TextStyle};
use crate::renderer::Renderer;
use crate::text::ShapedRun;
use ferroui_geometry::{Matrix, Point, Rect, RoundedRect};
use ferroui_graphics_contracts::Color;
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use ferroui_rendering_contracts::media::immutable::ImmutableSolidColorBrush;
use ferroui_rendering_contracts::media::{GlyphTypeface, RenderOptions};
use ferroui_rendering_contracts::{
    IBitmapImpl, IDrawingContextImpl, IGeometryImpl, IGlyphRunImpl, IReadableBitmapImpl, IRenderTargetBitmapImpl,
    IWriteableBitmapImpl, SharedBitmapImpl, UiPrimitiveBatch,
};
use std::rc::Rc;
use std::sync::Arc;

/// Zero-overhead adapter allowing [`Canvas`] geometry methods to accept `&Geometry`,
/// `&dyn IGeometryImpl`, `&Arc<dyn IGeometryImpl>`, or `&Rc<dyn IGeometryImpl>`.
pub trait AsGeometryImpl {
    fn as_geometry_impl(&self) -> &dyn IGeometryImpl;
}

impl AsGeometryImpl for dyn IGeometryImpl + '_ {
    #[inline]
    fn as_geometry_impl(&self) -> &dyn IGeometryImpl {
        self
    }
}

impl AsGeometryImpl for Arc<dyn IGeometryImpl> {
    #[inline]
    fn as_geometry_impl(&self) -> &dyn IGeometryImpl {
        &**self
    }
}

impl AsGeometryImpl for Rc<dyn IGeometryImpl> {
    #[inline]
    fn as_geometry_impl(&self) -> &dyn IGeometryImpl {
        &**self
    }
}

impl AsGeometryImpl for Geometry {
    #[inline]
    fn as_geometry_impl(&self) -> &dyn IGeometryImpl {
        &**self
    }
}

/// Zero-overhead adapter allowing [`Canvas`] bitmap methods to accept `&Bitmap`,
/// `&dyn IBitmapImpl`, `&SharedBitmapImpl`, `&Arc<SharedBitmapImpl>`, `&dyn IRenderTargetBitmapImpl`,
/// or `&Arc<dyn IRenderTargetBitmapImpl>`.
pub trait AsBitmapImpl {
    fn as_bitmap_impl(&self) -> &dyn IBitmapImpl;
}

impl AsBitmapImpl for dyn IBitmapImpl + '_ {
    #[inline]
    fn as_bitmap_impl(&self) -> &dyn IBitmapImpl {
        self
    }
}

impl AsBitmapImpl for dyn IBitmapImpl + Send + Sync + '_ {
    #[inline]
    fn as_bitmap_impl(&self) -> &dyn IBitmapImpl {
        self
    }
}

impl AsBitmapImpl for dyn IReadableBitmapImpl + '_ {
    #[inline]
    fn as_bitmap_impl(&self) -> &dyn IBitmapImpl {
        self
    }
}

impl AsBitmapImpl for dyn IWriteableBitmapImpl + '_ {
    #[inline]
    fn as_bitmap_impl(&self) -> &dyn IBitmapImpl {
        self
    }
}

impl AsBitmapImpl for dyn IRenderTargetBitmapImpl + '_ {
    #[inline]
    fn as_bitmap_impl(&self) -> &dyn IBitmapImpl {
        self
    }
}

impl AsBitmapImpl for Arc<SharedBitmapImpl> {
    #[inline]
    fn as_bitmap_impl(&self) -> &dyn IBitmapImpl {
        &**self
    }
}

impl AsBitmapImpl for Arc<dyn IRenderTargetBitmapImpl> {
    #[inline]
    fn as_bitmap_impl(&self) -> &dyn IBitmapImpl {
        &**self
    }
}

impl AsBitmapImpl for Bitmap {
    #[inline]
    fn as_bitmap_impl(&self) -> &dyn IBitmapImpl {
        self.as_impl()
    }
}

/// Zero-overhead adapter allowing [`Canvas::draw_glyph_run`] to accept `&ShapedRun`,
/// `&dyn IGlyphRunImpl`, `&Arc<dyn IGlyphRunImpl>`, or `&Rc<dyn IGlyphRunImpl>`.
pub trait AsGlyphRunImpl {
    fn as_glyph_run_impl(&self) -> &dyn IGlyphRunImpl;
}

impl AsGlyphRunImpl for dyn IGlyphRunImpl + '_ {
    #[inline]
    fn as_glyph_run_impl(&self) -> &dyn IGlyphRunImpl {
        self
    }
}

impl AsGlyphRunImpl for Arc<dyn IGlyphRunImpl> {
    #[inline]
    fn as_glyph_run_impl(&self) -> &dyn IGlyphRunImpl {
        &**self
    }
}

impl AsGlyphRunImpl for Rc<dyn IGlyphRunImpl> {
    #[inline]
    fn as_glyph_run_impl(&self) -> &dyn IGlyphRunImpl {
        &**self
    }
}

impl AsGlyphRunImpl for ShapedRun {
    #[inline]
    fn as_glyph_run_impl(&self) -> &dyn IGlyphRunImpl {
        &*self.glyph_run
    }
}

enum CanvasStateEntry {
    ClipRect,
    ClipRoundedRect,
    ClipGeometry,
    Transform(Matrix),
    Opacity,
    Layer,
    BlendLayer,
    RenderOptions,
}

/// Ergonomic immediate-mode 2D vector, image, primitive-batch, and shaped-text drawing canvas.
///
/// Wraps a backend [`IDrawingContextImpl`] (Vello, Skia, Quartz, Direct2D, ProGPU) and
/// provides both push/pop state stack operations ([`push_clip_rect`](Self::push_clip_rect),
/// [`push_transform`](Self::push_transform), [`push_opacity`](Self::push_opacity),
/// [`push_layer`](Self::push_layer), [`push_blend_mode`](Self::push_blend_mode),
/// [`pop`](Self::pop)) and scoped `with_*` helpers plus escape-hatch access via
/// [`raw_context`](Self::raw_context).
pub struct Canvas<'a> {
    ctx: &'a mut dyn IDrawingContextImpl,
    renderer: &'a Renderer,
    state_stack: Vec<CanvasStateEntry>,
    restore_transform: Option<Matrix>,
}

impl<'a> Canvas<'a> {
    pub(crate) fn new(ctx: &'a mut dyn IDrawingContextImpl, renderer: &'a Renderer) -> Self {
        Self { ctx, renderer, state_stack: Vec::new(), restore_transform: None }
    }

    /// Creates a [`Canvas`] with an initial HiDPI scale factor concatenated onto the
    /// underlying physical-pixel drawing context, restored automatically on drop without
    /// occupying a slot on the user-visible [`push_transform`](Self::push_transform)/[`pop`](Self::pop) stack.
    pub(crate) fn new_scaled(ctx: &'a mut dyn IDrawingContextImpl, renderer: &'a Renderer, scale_factor: f64) -> Self {
        let scale = if scale_factor.is_finite() && scale_factor > 0.0 { scale_factor } else { 1.0 };
        let restore_transform = if (scale - 1.0).abs() > 1e-6 {
            let prev = ctx.transform();
            ctx.set_transform(Matrix::create_scale(scale, scale) * prev);
            Some(prev)
        } else {
            None
        };
        Self { ctx, renderer, state_stack: Vec::new(), restore_transform }
    }

    /// Clears the entire target with `color`.
    pub fn clear(&mut self, color: Color) {
        self.ctx.clear(color);
    }

    /// Draws an axis-aligned rectangle with `paint`.
    pub fn draw_rect(&mut self, rect: Rect, paint: &Paint) {
        let pen = paint.build_pen();
        self.ctx
            .draw_rectangle(paint.fill_brush(), pen_ref(&pen), RoundedRect::from_rect(rect), paint.box_shadows());
    }

    /// Draws a rounded rectangle with uniform `radius` and `paint`.
    pub fn draw_round_rect(&mut self, rect: Rect, radius: f64, paint: &Paint) {
        let r = ferroui_geometry::Vector::new(radius, radius);
        self.draw_rounded_rect(RoundedRect::new(rect, r, r, r, r), paint);
    }

    /// Draws a [`RoundedRect`] with independent corner radii and `paint`.
    pub fn draw_rounded_rect(&mut self, rect: RoundedRect, paint: &Paint) {
        let pen = paint.build_pen();
        self.ctx
            .draw_rectangle(paint.fill_brush(), pen_ref(&pen), rect, paint.box_shadows());
    }

    /// Draws an ellipse inscribed in `bounds`.
    pub fn draw_ellipse(&mut self, bounds: Rect, paint: &Paint) {
        let pen = paint.build_pen();
        self.ctx.draw_ellipse(paint.fill_brush(), pen_ref(&pen), bounds);
    }

    /// Draws a circle centered at `center` with `radius`.
    pub fn draw_circle(&mut self, center: Point, radius: f64, paint: &Paint) {
        let bounds = Rect::new(center.x - radius, center.y - radius, radius * 2.0, radius * 2.0);
        self.draw_ellipse(bounds, paint);
    }

    /// Draws a straight line from `p1` to `p2` using `paint`'s stroke.
    pub fn draw_line(&mut self, p1: Point, p2: Point, paint: &Paint) {
        let pen = paint.build_pen();
        self.ctx.draw_line(pen_ref(&pen), p1, p2);
    }

    /// Draws a pre-built immutable [`Geometry`](crate::Geometry) or [`IGeometryImpl`].
    pub fn draw_geometry(&mut self, geometry: &(impl AsGeometryImpl + ?Sized), paint: &Paint) {
        let pen = paint.build_pen();
        self.ctx
            .draw_geometry(paint.fill_brush(), pen_ref(&pen), geometry.as_geometry_impl());
    }

    /// Builds a vector path via `PathBuilder` and draws it immediately with `paint`.
    pub fn draw_path(&mut self, build: impl FnOnce(&mut PathBuilder), paint: &Paint) {
        let geometry = self.renderer.build_path(build);
        self.draw_geometry(&*geometry, paint);
    }

    /// Draws a bitmap slice from `src_rect` into `dst_rect` with `opacity` (`0.0..=1.0`).
    pub fn draw_bitmap(&mut self, bitmap: &(impl AsBitmapImpl + ?Sized), opacity: f64, src_rect: Rect, dst_rect: Rect) {
        self.ctx.draw_bitmap(bitmap.as_bitmap_impl(), opacity, src_rect, dst_rect);
    }

    /// Draws a bitmap sub-rectangle `src_rect` (in bitmap pixels) into `dst_rect` (in canvas DIPs)
    /// with `opacity` (`0.0..=1.0`).
    pub fn draw_bitmap_rects(
        &mut self,
        bitmap: &(impl AsBitmapImpl + ?Sized),
        src_rect: Rect,
        dst_rect: Rect,
        opacity: f64,
    ) {
        self.ctx.draw_bitmap(bitmap.as_bitmap_impl(), opacity, src_rect, dst_rect);
    }

    /// Draws the entire `bitmap` into `dst_rect` with `opacity` (`0.0..=1.0`).
    pub fn draw_bitmap_at(&mut self, bitmap: &(impl AsBitmapImpl + ?Sized), dst_rect: Rect, opacity: f64) {
        let raw = bitmap.as_bitmap_impl();
        let px = raw.pixel_size();
        let src_rect = Rect::new(0.0, 0.0, px.width as f64, px.height as f64);
        self.ctx.draw_bitmap(raw, opacity, src_rect, dst_rect);
    }

    /// Draws a zero-copy [`ExternalTextureLease`](crate::ExternalTextureLease) directly into
    /// `dest` with `opacity` (`0.0..=1.0`) without any CPU `WriteableBitmap` staging or RGBA8 copy.
    pub fn draw_external_texture(
        &mut self,
        lease: &crate::external_texture::ExternalTextureLease,
        dest: Rect,
        opacity: f64,
    ) {
        self.draw_external_texture_rect(lease, lease.source_rect(), dest, opacity);
    }

    /// Draws a sub-rectangle `src_rect` (in texture pixels) of a zero-copy
    /// [`ExternalTextureLease`](crate::ExternalTextureLease) into `dest` with `opacity` (`0.0..=1.0`),
    /// honoring descriptor orientation (`rotation`, `mirrored`, `top_left_origin`), color-space,
    /// and HDR mastering metadata.
    pub fn draw_external_texture_rect(
        &mut self,
        lease: &crate::external_texture::ExternalTextureLease,
        src_rect: Rect,
        dest: Rect,
        opacity: f64,
    ) {
        if !lease.is_current()
            || !opacity.is_finite()
            || opacity <= 0.0
            || dest.width <= 0.0
            || dest.height <= 0.0
            || src_rect.width <= 0.0
            || src_rect.height <= 0.0
        {
            return;
        }
        let clamped_opacity = opacity.clamp(0.0, 1.0);
        let desc = lease.descriptor();
        let orient = desc.orientation_transform(dest);
        let prev_transform = orient.map(|(matrix, _)| {
            let prev = self.ctx.transform();
            self.ctx.set_transform(matrix * prev);
            prev
        });
        let draw_dest = orient.map(|(_, rect)| rect).unwrap_or(dest);

        // When a raw shared bitmap (without an attached FrameLease carrying backend-native
        // HDR/PQ metadata) specifies PQ HDR10 colorimetry and the backend supports compiled WGSL
        // effect graphs, forward the explicit HDR mastering luminance through the GPU graph
        // before falling back to direct `draw_bitmap`.
        let mut drew_via_hdr_graph = false;
        if lease.frame_lease().is_none()
            && matches!(
                desc.color,
                ferroui_graphics_contracts::frames::FrameColor::Bt2020PqLimited
                    | ferroui_graphics_contracts::frames::FrameColor::Bt2020PqFull
            )
            && src_rect == Rect::new(0.0, 0.0, desc.width as f64, desc.height as f64)
        {
            if let Some(wgsl_ctx) = self.ctx.as_drawing_context_impl_with_effect_graph() {
                use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
                    compile_wgsl_effect_graph, WgslEffectGraphBuilder, WgslEffectNode,
                    WgslPixelFormat, WgslSamplerMode,
                };
                let max_nits = desc
                    .hdr_mastering
                    .map(|m| m.max_cll_nits.max(200.0))
                    .unwrap_or(1000.0);
                let mut b = WgslEffectGraphBuilder::new(
                    "ExternalTextureHdrTonemap",
                    WgslPixelFormat::Rgba8Unorm,
                );
                let src = b.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
                let tonemapped =
                    b.add(|id| WgslEffectNode::pq_tonemap(id, src, 200.0, max_nits, false));
                if let Ok(compiled) = compile_wgsl_effect_graph(&b.build(tonemapped)) {
                    if wgsl_ctx.supports_compiled_effect_graph(&compiled) {
                        drew_via_hdr_graph = wgsl_ctx.draw_compiled_effect_graph(
                            draw_dest,
                            &compiled,
                            &[],
                            &[&**lease.shared_bitmap()],
                            clamped_opacity,
                        );
                    }
                }
            }
        }

        if !drew_via_hdr_graph {
            self.ctx
                .draw_bitmap(&**lease.shared_bitmap(), clamped_opacity, src_rect, draw_dest);
        }

        if let Some(prev) = prev_transform {
            self.ctx.set_transform(prev);
        }
    }

    /// Draws a pre-shaped backend [`IGlyphRunImpl`] or [`ShapedRun`] using `paint`'s fill brush.
    pub fn draw_glyph_run(&mut self, glyph_run: &(impl AsGlyphRunImpl + ?Sized), paint: &Paint) {
        self.ctx.draw_glyph_run(paint.fill_brush(), glyph_run.as_glyph_run_impl());
    }

    /// Draws a pre-shaped [`ShapedRun`] at its baked baseline origin using `paint`'s fill brush.
    pub fn draw_shaped_run(&mut self, run: &ShapedRun, paint: &Paint) {
        self.ctx.draw_glyph_run(paint.fill_brush(), &*run.glyph_run);
    }

    /// Draws a pre-shaped [`ShapedRun`] translated to `origin` using `paint`'s fill brush.
    pub fn draw_shaped_run_at(&mut self, run: &ShapedRun, origin: Point, paint: &Paint) {
        self.with_transform(Matrix::create_translation(origin.x, origin.y), |c| {
            c.draw_glyph_run(&*run.glyph_run, paint);
        });
    }

    /// Submits a single coalesced [`UiPrimitiveBatch`] directly to the backend drawing context.
    pub fn draw_primitive_batch(&mut self, batch: &UiPrimitiveBatch<'_>) {
        self.ctx.draw_primitive_batches(std::slice::from_ref(batch));
    }

    /// Submits a slice of coalesced [`UiPrimitiveBatch`]es directly to the backend drawing context.
    pub fn draw_primitive_batches(&mut self, batches: &[UiPrimitiveBatch<'_>]) {
        self.ctx.draw_primitive_batches(batches);
    }

    /// Shapes `text` with the active text shaper (HarfBuzz / CoreText / DirectWrite)
    /// using the font resolved from `style` and draws it at baseline `origin`.
    pub fn draw_text(&mut self, text: &str, origin: Point, style: &TextStyle) -> Result<()> {
        let typeface = self.renderer.resolve_typeface(
            style.font_family.as_deref(),
            style.style,
            style.weight,
            style.stretch,
        )?;
        self.draw_text_with_typeface(text, origin, &typeface, style)
    }

    /// Shapes and draws `text` using an explicitly loaded [`GlyphTypeface`] at baseline `origin`.
    pub fn draw_text_with_typeface(
        &mut self,
        text: &str,
        origin: Point,
        typeface: &Rc<GlyphTypeface>,
        style: &TextStyle,
    ) -> Result<()> {
        let glyph_run = self.renderer.shape_glyph_run(text, typeface, style.font_size, origin, style.letter_spacing)?;
        let brush = ImmutableSolidColorBrush::new(style.color);
        self.ctx.draw_glyph_run(Some(&brush), &*glyph_run);
        Ok(())
    }

    // --- State Stack Operations -------------------------------------------------------

    /// Pushes an axis-aligned clip rectangle; balance with [`pop`](Self::pop).
    pub fn push_clip_rect(&mut self, rect: Rect) {
        self.ctx.push_clip(rect);
        self.state_stack.push(CanvasStateEntry::ClipRect);
    }

    /// Pushes a rounded clip rectangle; balance with [`pop`](Self::pop).
    pub fn push_clip_rounded_rect(&mut self, rect: RoundedRect) {
        self.ctx.push_clip_rounded(rect);
        self.state_stack.push(CanvasStateEntry::ClipRoundedRect);
    }

    /// Pushes an arbitrary vector geometry clip; balance with [`pop`](Self::pop).
    pub fn push_clip_geometry(&mut self, geometry: &(impl AsGeometryImpl + ?Sized)) {
        self.ctx.push_geometry_clip(geometry.as_geometry_impl());
        self.state_stack.push(CanvasStateEntry::ClipGeometry);
    }

    /// Concatenates `matrix` onto the current 2D affine transform; balance with [`pop`](Self::pop).
    pub fn push_transform(&mut self, matrix: Matrix) {
        let prev = self.ctx.transform();
        self.concat_transform(matrix);
        self.state_stack.push(CanvasStateEntry::Transform(prev));
    }

    /// Pushes an opacity multiplier (`0.0..=1.0`); balance with [`pop`](Self::pop).
    pub fn push_opacity(&mut self, opacity: f64, bounds: Option<Rect>) {
        self.ctx.push_opacity(opacity, bounds);
        self.state_stack.push(CanvasStateEntry::Opacity);
    }

    /// Pushes an offscreen compositing layer covering `bounds`; balance with [`pop`](Self::pop).
    pub fn push_layer(&mut self, bounds: Rect) {
        self.ctx.push_layer(bounds);
        self.state_stack.push(CanvasStateEntry::Layer);
    }

    /// Pushes a bitmap blending mode via [`RenderOptions`]; balance with [`pop`](Self::pop).
    pub fn push_blend_mode(&mut self, mode: BitmapBlendingMode) {
        self.ctx
            .push_render_options(RenderOptions { bitmap_blending_mode: mode, ..RenderOptions::default() });
        self.state_stack.push(CanvasStateEntry::RenderOptions);
    }

    /// Pushes an isolated blend layer over `bounds` when the backend implements
    /// `IDrawingContextImplWithLayerEffects`, falling back to `push_render_options` otherwise;
    /// balance with [`pop`](Self::pop).
    pub fn push_blend_layer(&mut self, bounds: Rect, mode: BitmapBlendingMode) {
        if let Some(layer_effects) = self.ctx.as_drawing_context_impl_with_layer_effects() {
            layer_effects.push_blend_layer(bounds, mode);
            self.state_stack.push(CanvasStateEntry::BlendLayer);
        } else {
            self.push_blend_mode(mode);
        }
    }

    /// Pops the most recently pushed clip, transform, opacity, layer, or blend state.
    ///
    /// Returns `true` if a state entry was popped, or `false` when the stack is empty.
    pub fn pop(&mut self) -> bool {
        let Some(entry) = self.state_stack.pop() else {
            return false;
        };
        match entry {
            CanvasStateEntry::ClipRect | CanvasStateEntry::ClipRoundedRect => self.ctx.pop_clip(),
            CanvasStateEntry::ClipGeometry => self.ctx.pop_geometry_clip(),
            CanvasStateEntry::Transform(prev) => self.ctx.set_transform(prev),
            CanvasStateEntry::Opacity => self.ctx.pop_opacity(),
            CanvasStateEntry::Layer => self.ctx.pop_layer(),
            CanvasStateEntry::BlendLayer => {
                if let Some(layer_effects) = self.ctx.as_drawing_context_impl_with_layer_effects() {
                    layer_effects.pop_blend_layer();
                }
            }
            CanvasStateEntry::RenderOptions => self.ctx.pop_render_options(),
        }
        true
    }

    /// Returns the number of currently active pushed state entries on this canvas.
    pub fn state_depth(&self) -> usize {
        self.state_stack.len()
    }

    // --- Direct Transform & Scoped Helpers --------------------------------------------

    /// Returns the current 2D affine transform matrix.
    pub fn transform(&self) -> Matrix {
        self.ctx.transform()
    }

    /// Replaces the current 2D affine transform matrix.
    pub fn set_transform(&mut self, matrix: Matrix) {
        self.ctx.set_transform(matrix);
    }

    /// Pre-multiplies `matrix` onto the current transform.
    pub fn concat_transform(&mut self, matrix: Matrix) {
        let current = self.ctx.transform();
        self.ctx.set_transform(matrix * current);
    }

    /// Translates the current transform by `(dx, dy)`.
    pub fn translate(&mut self, dx: f64, dy: f64) {
        self.concat_transform(Matrix::create_translation(dx, dy));
    }

    /// Scales the current transform by `(sx, sy)`.
    pub fn scale(&mut self, sx: f64, sy: f64) {
        self.concat_transform(Matrix::create_scale(sx, sy));
    }

    /// Rotates the current transform by `radians`.
    pub fn rotate(&mut self, radians: f64) {
        self.concat_transform(Matrix::create_rotation(radians));
    }

    /// Executes `f` with `matrix` concatenated onto the transform, then restores the previous transform.
    pub fn with_transform<R>(&mut self, matrix: Matrix, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        let depth = self.state_stack.len();
        self.push_transform(matrix);
        let result = f(self);
        while self.state_stack.len() > depth {
            self.pop();
        }
        result
    }

    /// Executes `f` clipped to `rect`, then pops the clip.
    pub fn with_clip<R>(&mut self, rect: Rect, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        let depth = self.state_stack.len();
        self.push_clip_rect(rect);
        let result = f(self);
        while self.state_stack.len() > depth {
            self.pop();
        }
        result
    }

    /// Executes `f` clipped to `rect`, then pops the rounded clip.
    pub fn with_rounded_clip<R>(&mut self, rect: RoundedRect, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        let depth = self.state_stack.len();
        self.push_clip_rounded_rect(rect);
        let result = f(self);
        while self.state_stack.len() > depth {
            self.pop();
        }
        result
    }

    /// Executes `f` clipped to `geometry`, then pops the geometry clip.
    pub fn with_clip_geometry<R>(
        &mut self,
        geometry: &(impl AsGeometryImpl + ?Sized),
        f: impl FnOnce(&mut Canvas<'_>) -> R,
    ) -> R {
        let depth = self.state_stack.len();
        self.push_clip_geometry(geometry);
        let result = f(self);
        while self.state_stack.len() > depth {
            self.pop();
        }
        result
    }

    /// Executes `f` with multiplied `opacity` (`0.0..=1.0`), then restores opacity.
    pub fn with_opacity<R>(&mut self, opacity: f64, bounds: Option<Rect>, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        let depth = self.state_stack.len();
        self.push_opacity(opacity, bounds);
        let result = f(self);
        while self.state_stack.len() > depth {
            self.pop();
        }
        result
    }

    /// Executes `f` inside an offscreen layer covering `bounds`, then composites and pops it.
    pub fn with_layer<R>(&mut self, bounds: Rect, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        let depth = self.state_stack.len();
        self.push_layer(bounds);
        let result = f(self);
        while self.state_stack.len() > depth {
            self.pop();
        }
        result
    }

    /// Executes `f` with `mode` applied via [`push_blend_mode`](Self::push_blend_mode), then restores it.
    pub fn with_blend_mode<R>(&mut self, mode: BitmapBlendingMode, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        let depth = self.state_stack.len();
        self.push_blend_mode(mode);
        let result = f(self);
        while self.state_stack.len() > depth {
            self.pop();
        }
        result
    }

    /// Executes `f` inside an isolated blend layer over `bounds`, then composites and pops it.
    pub fn with_blend_layer<R>(
        &mut self,
        bounds: Rect,
        mode: BitmapBlendingMode,
        f: impl FnOnce(&mut Canvas<'_>) -> R,
    ) -> R {
        let depth = self.state_stack.len();
        self.push_blend_layer(bounds, mode);
        let result = f(self);
        while self.state_stack.len() > depth {
            self.pop();
        }
        result
    }

    /// Escape hatch returning direct mutable access to the underlying [`IDrawingContextImpl`].
    pub fn raw_context(&mut self) -> &mut dyn IDrawingContextImpl {
        self.ctx
    }

    /// Returns the owning [`Renderer`].
    pub fn renderer(&self) -> &Renderer {
        self.renderer
    }
}

impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        while self.pop() {}
        if let Some(prev) = self.restore_transform.take() {
            self.ctx.set_transform(prev);
        }
    }
}
