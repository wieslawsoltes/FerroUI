//! What is drawn with a drawing context, kept as a scene of the drawing crate.

use ferroui_base::media::effects::IEffect;
use ferroui_base::media::{
    BoxShadows, BrushExtensions, DrawingContext, Geometry, GlyphRun, IBrush, IDrawingContextCore, IPen,
    RectangleGeometry, RenderOptions, TextOptions,
};
use ferroui_base::platform::{IGeometryImpl, IPlatformRenderInterface, SharedBitmapImpl};
use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
use ferroui_base::utilities::RefCounted;
use ferroui_base::{Matrix, Point, Rect, Ref, RoundedRect};
use ferroui_drawingml::drawing::{DrawCommand, Group, Layer, Scene};
use ferroui_rendering_contracts::media::imaging::{Bitmap, BitmapBlendingMode};
use std::rc::Rc;
use std::sync::Arc;

/// Makes a scene of what `draw` draws. Shadows of boxes and drawing operations that only a window
/// can do are left out.
pub(crate) fn record(render: &dyn IPlatformRenderInterface, draw: impl FnOnce(&mut DrawingContext<'_>)) -> Scene {
    let mut recorder = Recorder { render, scene: Scene::new(), around: Vec::new() };
    draw(&mut DrawingContext::new(&mut recorder));
    while !recorder.around.is_empty() {
        recorder.pop();
    }
    recorder.scene
}

struct Recorder<'a> {
    render: &'a dyn IPlatformRenderInterface,
    /// What is drawn into now.
    scene: Scene,
    /// The groups that are open, and what was drawn before each of them.
    around: Vec<(Group, Scene)>,
}

/// The brush without what can change. One that draws a picture is asked for it by the backend, and
/// nobody else has it.
fn fixed(brush: &Rc<dyn IBrush>) -> Rc<dyn IBrush> {
    match brush.as_scene_brush() {
        Some(_) => Rc::clone(brush),
        None => BrushExtensions::to_immutable(brush),
    }
}

impl Recorder<'_> {
    fn push(&mut self, group: Group) {
        self.around.push((group, std::mem::take(&mut self.scene)));
    }

    fn pop(&mut self) {
        let Some((group, before)) = self.around.pop() else { return };
        let content = Rc::new(std::mem::replace(&mut self.scene, before));
        self.scene.group(Group { content, ..group });
    }

    fn clip(&mut self, clip: Arc<dyn IGeometryImpl>) {
        self.push(Group { clip: Some(clip), ..Group::default() });
    }

    fn rounded(&self, rect: RoundedRect) -> Arc<dyn IGeometryImpl> {
        let radius = rect.radii_top_left;
        if radius.x <= 0.0 && radius.y <= 0.0 {
            return self.render.create_rectangle_geometry(rect.rect);
        }
        let geometry = RectangleGeometry::with_rect_and_radii(rect.rect, radius.x, radius.y);
        geometry.platform_impl().unwrap_or_else(|| self.render.create_rectangle_geometry(rect.rect))
    }
}

impl IDrawingContextCore for Recorder<'_> {
    fn draw_line_core(&mut self, pen: &Rc<dyn IPen>, p1: Point, p2: Point) {
        let line = self.render.create_line_geometry(p1, p2);
        self.draw_geometry_impl_core(None, Some(pen), &line);
    }

    fn draw_geometry_impl_core(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        geometry: &Arc<dyn IGeometryImpl>,
    ) {
        let pen = pen.map(|pen| {
            let pen: Rc<dyn IPen> = BrushExtensions::pen_to_immutable(pen);
            pen
        });
        self.scene.geometry(geometry, brush.map(fixed), pen);
    }

    fn draw_rectangle_core(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        rrect: RoundedRect,
        _box_shadows: &BoxShadows,
    ) {
        let geometry = self.rounded(rrect);
        self.draw_geometry_impl_core(brush, pen, &geometry);
    }

    fn draw_ellipse_core(&mut self, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>, rect: Rect) {
        let geometry = self.render.create_ellipse_geometry(rect);
        self.draw_geometry_impl_core(brush, pen, &geometry);
    }

    fn draw_bitmap(&mut self, source: &RefCounted<SharedBitmapImpl>, opacity: f64, source_rect: Rect, dest_rect: Rect) {
        let bitmap = Rc::new(Bitmap::from_impl(source.item().clone()));
        self.scene.push(DrawCommand::Image { bitmap, opacity, source: source_rect, target: dest_rect });
    }

    fn custom(&mut self, _custom: &Arc<dyn ICustomDrawOperation>) {}

    fn draw_glyph_run(&mut self, foreground: Option<&Rc<dyn IBrush>>, glyph_run: &Rc<GlyphRun>) {
        if let Some(brush) = foreground {
            self.scene.glyph_run(glyph_run, fixed(brush), self.render);
        }
    }

    fn push_clip_core(&mut self, rect: Rect) {
        self.clip(self.render.create_rectangle_geometry(rect));
    }

    fn push_rounded_clip_core(&mut self, rect: RoundedRect) {
        self.clip(self.rounded(rect));
    }

    fn push_geometry_clip_core(&mut self, clip: &Ref<Geometry>) {
        self.push(Group { clip: clip.platform_impl(), ..Group::default() });
    }

    fn push_opacity_core(&mut self, opacity: f64) {
        let layer = Layer { blend: BitmapBlendingMode::SourceOver, opacity };
        self.push(Group { layer: (opacity < 1.0).then_some(layer), ..Group::default() });
    }

    fn push_opacity_mask_core(&mut self, mask: &Rc<dyn IBrush>, bounds: Rect) {
        self.push(Group { mask: Some((fixed(mask), bounds)), ..Group::default() });
    }

    fn push_transform_core(&mut self, matrix: Matrix) {
        self.push(Group { transform: Some(matrix), ..Group::default() });
    }

    fn push_render_options_core(&mut self, _render_options: RenderOptions) {
        self.push(Group::default());
    }

    fn push_text_options_core(&mut self, _text_options: TextOptions) {
        self.push(Group::default());
    }

    fn push_effect_core(&mut self, effect: &Rc<dyn IEffect>, _bounds: Rect) {
        self.push(Group { effect: Some(Rc::clone(effect)), ..Group::default() });
    }

    fn try_push_compositing_layer_core(&mut self, blend: BitmapBlendingMode, opacity: f64, _bounds: Rect) -> bool {
        self.push(Group { layer: Some(Layer { blend, opacity }), ..Group::default() });
        true
    }

    fn pop_compositing_layer_core(&mut self) {
        self.pop();
    }

    fn pop_clip_core(&mut self) {
        self.pop();
    }

    fn pop_geometry_clip_core(&mut self) {
        self.pop();
    }

    fn pop_opacity_core(&mut self) {
        self.pop();
    }

    fn pop_opacity_mask_core(&mut self) {
        self.pop();
    }

    fn pop_transform_core(&mut self) {
        self.pop();
    }

    fn pop_render_options_core(&mut self) {
        self.pop();
    }

    fn pop_text_options_core(&mut self) {
        self.pop();
    }

    fn pop_effect_core(&mut self) {
        self.pop();
    }

    fn dispose_core(&mut self) {}
}
