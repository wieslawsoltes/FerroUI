//! Draws the scenes of DrawingML into the drawing context of a control, which the compositor records.

use ferroui_base::media::{imaging::Bitmap, GlyphRun};
use ferroui_base::media::{DrawingContext, IBrush, IEffect, IPen, PlatformGeometry, PushedState};
use ferroui_base::platform::{IGeometryImpl, IGlyphRunImpl};
use ferroui_base::{Matrix, Rect};
use ferroui_drawingml::drawing::{DrawTarget, Layer};
use std::rc::Rc;
use std::sync::Arc;

/// Draws a [`Scene`](ferroui_drawingml::drawing::Scene) into the drawing context of a control. The
/// compositor records what is drawn, so a scene is drawn again only when the control is.
pub struct SceneTarget<'a, 'b> {
    context: &'a mut DrawingContext<'b>,
    pushed: Vec<PushedState>,
}

impl<'a, 'b> SceneTarget<'a, 'b> {
    pub fn new(context: &'a mut DrawingContext<'b>) -> Self {
        Self { context, pushed: Vec::new() }
    }
}

impl DrawTarget for SceneTarget<'_, '_> {
    fn draw_geometry(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        geometry: &Arc<dyn IGeometryImpl>,
    ) {
        self.context.draw_geometry_impl(brush, pen, geometry);
    }

    fn draw_image(&mut self, bitmap: &Rc<Bitmap>, opacity: f64, source: Rect, target: Rect) {
        self.context.draw_bitmap(bitmap.platform_impl(), opacity, source, target);
    }

    fn draw_glyphs(&mut self, brush: &Rc<dyn IBrush>, run: &Arc<dyn IGlyphRunImpl>) {
        self.context.draw_glyph_run(Some(brush), &GlyphRun::from_platform_impl(Arc::clone(run)));
    }

    fn draw_glyph_run(&mut self, brush: &Rc<dyn IBrush>, _run: &Arc<dyn IGlyphRunImpl>, source: &Rc<GlyphRun>) {
        self.context.draw_glyph_run(Some(brush), source);
    }

    fn push_transform(&mut self, transform: Matrix) {
        self.pushed.push(self.context.push_transform(transform));
    }

    fn push_clip(&mut self, clip: &Arc<dyn IGeometryImpl>) {
        self.pushed.push(self.context.push_geometry_clip(&PlatformGeometry::new(Arc::clone(clip)).upcast()));
    }

    fn push_opacity(&mut self, opacity: f64, _bounds: Rect) {
        self.pushed.push(self.context.push_opacity(opacity));
    }

    fn push_mask(&mut self, mask: &Rc<dyn IBrush>, bounds: Rect) {
        self.pushed.push(self.context.push_opacity_mask(mask, bounds));
    }

    fn push_effect(&mut self, effect: &Rc<dyn IEffect>, bounds: Rect) -> bool {
        self.pushed.push(self.context.push_effect(effect, bounds));
        true
    }

    fn push_layer(&mut self, layer: Layer, bounds: Rect) -> bool {
        let pushed = self.context.try_push_compositing_layer(layer.blend, layer.opacity, bounds);
        let is_pushed = pushed.is_some();
        self.pushed.extend(pushed);
        is_pushed
    }

    fn pop(&mut self) {
        if let Some(state) = self.pushed.pop() {
            self.context.pop(state);
        }
    }
}
