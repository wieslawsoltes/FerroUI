//! Immediate-mode 2D drawing [`Canvas`] over any backend [`IDrawingContextImpl`].

use crate::error::Result;
use crate::paint::{pen_ref, Paint, PathBuilder, TextStyle};
use crate::renderer::Renderer;
use ferroui_geometry::{Matrix, Point, Rect, RoundedRect};
use ferroui_graphics_contracts::Color;
use ferroui_rendering_contracts::media::immutable::ImmutableSolidColorBrush;
use ferroui_rendering_contracts::media::GlyphTypeface;
use ferroui_rendering_contracts::{IBitmapImpl, IDrawingContextImpl, IGeometryImpl};
use std::rc::Rc;

/// Ergonomic immediate-mode 2D vector, image, and shaped-text drawing canvas.
///
/// Wraps a backend [`IDrawingContextImpl`] (Vello, Skia, Quartz, Direct2D) and
/// provides escape-hatch access via [`raw_context`](Self::raw_context).
pub struct Canvas<'a> {
    ctx: &'a mut dyn IDrawingContextImpl,
    renderer: &'a Renderer,
}

impl<'a> Canvas<'a> {
    pub(crate) fn new(ctx: &'a mut dyn IDrawingContextImpl, renderer: &'a Renderer) -> Self {
        Self { ctx, renderer }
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

    /// Draws a pre-built immutable [`IGeometryImpl`].
    pub fn draw_geometry(&mut self, geometry: &dyn IGeometryImpl, paint: &Paint) {
        let pen = paint.build_pen();
        self.ctx.draw_geometry(paint.fill_brush(), pen_ref(&pen), geometry);
    }

    /// Builds a vector path via `PathBuilder` and draws it immediately with `paint`.
    pub fn draw_path(&mut self, build: impl FnOnce(&mut PathBuilder), paint: &Paint) {
        let geometry = self.renderer.build_path(build);
        self.draw_geometry(&*geometry, paint);
    }

    /// Draws a bitmap slice from `src_rect` into `dst_rect` with `opacity` (`0.0..=1.0`).
    pub fn draw_bitmap(&mut self, bitmap: &dyn IBitmapImpl, opacity: f64, src_rect: Rect, dst_rect: Rect) {
        self.ctx.draw_bitmap(bitmap, opacity, src_rect, dst_rect);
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
        let saved = self.ctx.transform();
        self.concat_transform(matrix);
        let result = f(self);
        self.ctx.set_transform(saved);
        result
    }

    /// Executes `f` clipped to `rect`, then pops the clip.
    pub fn with_clip<R>(&mut self, rect: Rect, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        self.ctx.push_clip(rect);
        let result = f(self);
        self.ctx.pop_clip();
        result
    }

    /// Executes `f` clipped to `rect`, then pops the rounded clip.
    pub fn with_rounded_clip<R>(&mut self, rect: RoundedRect, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        self.ctx.push_clip_rounded(rect);
        let result = f(self);
        self.ctx.pop_clip();
        result
    }

    /// Executes `f` with multiplied `opacity` (`0.0..=1.0`), then restores opacity.
    pub fn with_opacity<R>(&mut self, opacity: f64, bounds: Option<Rect>, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        self.ctx.push_opacity(opacity, bounds);
        let result = f(self);
        self.ctx.pop_opacity();
        result
    }

    /// Executes `f` inside an offscreen layer covering `bounds`, then composites and pops it.
    pub fn with_layer<R>(&mut self, bounds: Rect, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        self.ctx.push_layer(bounds);
        let result = f(self);
        self.ctx.pop_layer();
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
