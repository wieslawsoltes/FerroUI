//! Where cells are drawn: into a recording for the compositor, or at once into the drawing context
//! of a render backend.

use ferroui_compositor::drawing::RenderDataDrawingContext;
use ferroui_drawingml::drawing::{DrawTarget, ImmediateTarget, Layer, Scene, SceneRecorder};
use ferroui_geometry::{Matrix, Point, Rect, RoundedRect};
use ferroui_rendering_contracts::media::effects::IEffect;
use ferroui_rendering_contracts::media::imaging::Bitmap;
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_rendering_contracts::media::{BoxShadows, GlyphInfoList, GlyphRun, GlyphTypeface, IBrush, IPen};
use ferroui_rendering_contracts::platform::{IDrawingContextImpl, IGeometryImpl, IGlyphRunImpl, IPlatformRenderInterface};
use ferroui_rendering_contracts::utilities::ReadOnlyMemory;
use std::rc::Rc;
use std::sync::Arc;

/// The drawing commands that a worksheet needs. Every push has its pop, the latest first.
pub trait Canvas {
    fn fill(&mut self, brush: &Rc<dyn IBrush>, area: Rect);
    fn line(&mut self, pen: &Rc<dyn IPen>, from: Point, to: Point);
    fn geometry(&mut self, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>, geometry: &Arc<dyn IGeometryImpl>);
    /// Glyphs one after the other, with the pen of the first at `origin`.
    fn glyphs(&mut self, brush: &Rc<dyn IBrush>, typeface: &Rc<GlyphTypeface>, size: f64, origin: Point, glyphs: &[GlyphInfo]);
    fn scene(&mut self, scene: &Scene);
    fn push_clip(&mut self, area: Rect);
    fn push_transform(&mut self, matrix: Matrix);
    fn pop(&mut self);
}

/// Draws into a context of a render backend: a bitmap, a printed page, a frame of a window.
pub struct ImmediateCanvas<'a> {
    context: &'a mut dyn IDrawingContextImpl,
    render: &'a dyn IPlatformRenderInterface,
    /// The transform before a push, or `None` for a clip.
    pushed: Vec<Option<Matrix>>,
}

impl<'a> ImmediateCanvas<'a> {
    pub fn new(context: &'a mut dyn IDrawingContextImpl, render: &'a dyn IPlatformRenderInterface) -> Self {
        Self { context, render, pushed: Vec::new() }
    }
}

impl Canvas for ImmediateCanvas<'_> {
    fn fill(&mut self, brush: &Rc<dyn IBrush>, area: Rect) {
        self.context.draw_rectangle(Some(&**brush), None, RoundedRect::from_rect(area), &BoxShadows::default());
    }

    fn line(&mut self, pen: &Rc<dyn IPen>, from: Point, to: Point) {
        self.context.draw_line(Some(&**pen), from, to);
    }

    fn geometry(&mut self, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>, geometry: &Arc<dyn IGeometryImpl>) {
        self.context.draw_geometry(brush.map(|brush| &**brush), pen.map(|pen| &**pen), &**geometry);
    }

    fn glyphs(&mut self, brush: &Rc<dyn IBrush>, typeface: &Rc<GlyphTypeface>, size: f64, origin: Point, glyphs: &[GlyphInfo]) {
        let run = self.render.create_glyph_run(typeface, size, glyphs, origin);
        self.context.draw_glyph_run(Some(&**brush), &*run);
    }

    fn scene(&mut self, scene: &Scene) {
        scene.draw(&mut ImmediateTarget::new(self.context));
    }

    fn push_clip(&mut self, area: Rect) {
        self.context.push_clip(area);
        self.pushed.push(None);
    }

    fn push_transform(&mut self, matrix: Matrix) {
        let current = self.context.transform();
        self.pushed.push(Some(current));
        self.context.set_transform(matrix * current);
    }

    fn pop(&mut self) {
        match self.pushed.pop() {
            Some(Some(transform)) => self.context.set_transform(transform),
            Some(None) => self.context.pop_clip(),
            None => {}
        }
    }
}

/// Records for a visual of the compositor.
pub struct RecordingCanvas<'a> {
    context: &'a mut RenderDataDrawingContext,
    render: &'a dyn IPlatformRenderInterface,
}

impl<'a> RecordingCanvas<'a> {
    pub fn new(context: &'a mut RenderDataDrawingContext, render: &'a dyn IPlatformRenderInterface) -> Self {
        Self { context, render }
    }
}

impl Canvas for RecordingCanvas<'_> {
    fn fill(&mut self, brush: &Rc<dyn IBrush>, area: Rect) {
        self.context.draw_rectangle(Some(brush), None, RoundedRect::from_rect(area), &BoxShadows::default());
    }

    fn line(&mut self, pen: &Rc<dyn IPen>, from: Point, to: Point) {
        self.context.draw_line(pen, from, to);
    }

    fn geometry(&mut self, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>, geometry: &Arc<dyn IGeometryImpl>) {
        self.context.draw_geometry_impl(brush, pen, geometry);
    }

    fn glyphs(&mut self, brush: &Rc<dyn IBrush>, typeface: &Rc<GlyphTypeface>, size: f64, origin: Point, glyphs: &[GlyphInfo]) {
        let run = self.render.create_glyph_run(typeface, size, glyphs, origin);
        self.context.draw_glyph_run_impl(Some(brush), run);
    }

    fn scene(&mut self, scene: &Scene) {
        scene.draw(&mut RecordingTarget(self.context));
    }

    fn push_clip(&mut self, area: Rect) {
        self.context.push_clip(area);
    }

    fn push_transform(&mut self, matrix: Matrix) {
        self.context.push_transform(matrix);
    }

    fn pop(&mut self) {
        self.context.pop_scope();
    }
}

/// Keeps what is drawn as a scene, for a printer or a file with vector graphics.
pub struct SceneCanvas<'a> {
    recorder: SceneRecorder,
    render: &'a dyn IPlatformRenderInterface,
}

impl<'a> SceneCanvas<'a> {
    pub fn new(render: &'a dyn IPlatformRenderInterface) -> Self {
        Self { recorder: SceneRecorder::new(), render }
    }

    /// What was drawn.
    pub fn finish(self) -> Scene {
        self.recorder.finish()
    }
}

impl Canvas for SceneCanvas<'_> {
    fn fill(&mut self, brush: &Rc<dyn IBrush>, area: Rect) {
        self.recorder.draw_geometry(Some(brush), None, &self.render.create_rectangle_geometry(area));
    }

    fn line(&mut self, pen: &Rc<dyn IPen>, from: Point, to: Point) {
        self.recorder.draw_geometry(None, Some(pen), &self.render.create_line_geometry(from, to));
    }

    fn geometry(&mut self, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>, geometry: &Arc<dyn IGeometryImpl>) {
        self.recorder.draw_geometry(brush, pen, geometry);
    }

    fn glyphs(&mut self, brush: &Rc<dyn IBrush>, typeface: &Rc<GlyphTypeface>, size: f64, origin: Point, glyphs: &[GlyphInfo]) {
        let glyphs = GlyphInfoList::from(glyphs.to_vec());
        let source = GlyphRun::new(typeface.clone(), size, ReadOnlyMemory::empty(), glyphs, Some(origin), 0);
        let run = source.platform_impl_with(self.render);
        self.recorder.draw_glyph_run(brush, &run, &source);
    }

    fn scene(&mut self, scene: &Scene) {
        scene.draw(&mut self.recorder);
    }

    fn push_clip(&mut self, area: Rect) {
        self.recorder.push_clip(&self.render.create_rectangle_geometry(area));
    }

    fn push_transform(&mut self, matrix: Matrix) {
        self.recorder.push_transform(matrix);
    }

    fn pop(&mut self) {
        self.recorder.pop();
    }
}

/// Records the scene of a picture, a shape or a chart.
struct RecordingTarget<'a>(&'a mut RenderDataDrawingContext);

impl DrawTarget for RecordingTarget<'_> {
    fn draw_geometry(&mut self, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>, geometry: &Arc<dyn IGeometryImpl>) {
        self.0.draw_geometry_impl(brush, pen, geometry);
    }

    fn draw_image(&mut self, bitmap: &Rc<Bitmap>, opacity: f64, source: Rect, target: Rect) {
        self.0.draw_bitmap(bitmap.platform_impl(), opacity, source, target);
    }

    fn draw_glyphs(&mut self, brush: &Rc<dyn IBrush>, run: &Arc<dyn IGlyphRunImpl>) {
        self.0.draw_glyph_run_impl(Some(brush), run.clone());
    }

    fn push_transform(&mut self, transform: Matrix) {
        self.0.push_transform(transform);
    }

    fn push_clip(&mut self, clip: &Arc<dyn IGeometryImpl>) {
        self.0.push_geometry_impl_clip(clip);
    }

    fn push_opacity(&mut self, opacity: f64, _bounds: Rect) {
        self.0.push_opacity(opacity);
    }

    fn push_mask(&mut self, mask: &Rc<dyn IBrush>, bounds: Rect) {
        self.0.push_opacity_mask(mask, bounds);
    }

    fn push_effect(&mut self, effect: &Rc<dyn IEffect>, bounds: Rect) -> bool {
        self.0.push_effect(effect, bounds);
        true
    }

    fn push_layer(&mut self, layer: Layer, bounds: Rect) -> bool {
        self.0.try_push_compositing_layer(layer.blend, layer.opacity, bounds)
    }

    fn pop(&mut self) {
        self.0.pop_scope();
    }
}
