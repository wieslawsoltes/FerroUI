use crate::media::{BoxShadows, IBrush, IPen, RenderOptions, TextOptions};
use crate::media::imaging::BitmapBlendingMode;
use crate::platform::{IGeometryImpl, IGlyphRunImpl};
use ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot;
use ferroui_rendering_contracts::rendering::scene_graph::ICustomDrawOperation;
use crate::{Matrix, Point, Rect, RoundedRect};
use std::sync::Arc;

/// Walks the operations of a render data stream. A push returns a scope
/// value that is handed back to `on_pop` when the matching pop is reached.
pub trait IRenderDataVisitor {
    type Scope;

    /// Whether the walk should end early.
    fn stop_visiting(&self) -> bool;

    fn on_draw_line(&mut self, server_pen: Option<&dyn IPen>, client_pen: Option<&dyn IPen>, p1: Point, p2: Point);
    fn on_draw_rectangle(
        &mut self,
        server_brush: Option<&dyn IBrush>,
        server_pen: Option<&dyn IPen>,
        client_pen: Option<&dyn IPen>,
        rect: RoundedRect,
        box_shadows: &BoxShadows,
    );
    fn on_draw_ellipse(
        &mut self,
        server_brush: Option<&dyn IBrush>,
        server_pen: Option<&dyn IPen>,
        client_pen: Option<&dyn IPen>,
        rect: Rect,
    );
    fn on_draw_geometry(
        &mut self,
        server_brush: Option<&dyn IBrush>,
        server_pen: Option<&dyn IPen>,
        client_pen: Option<&dyn IPen>,
        geometry: Option<&Arc<dyn IGeometryImpl>>,
    );
    fn on_draw_glyph_run(&mut self, server_brush: Option<&dyn IBrush>, glyph_run: Option<&std::sync::Arc<dyn IGlyphRunImpl>>);
    fn on_draw_bitmap(&mut self, bitmap: Option<&std::sync::Arc<crate::platform::SharedBitmapImpl>>, opacity: f64, source_rect: Rect, dest_rect: Rect);
    fn on_draw_custom(&mut self, operation: Option<&std::sync::Arc<dyn ICustomDrawOperation>>);

    /// A 3D scene drawn over `bounds` (#608). The default ignores it, which
    /// is what the hit test does until the 3D hit testing of step D10 of the
    /// port (a viewport is hit where a model is, not over its whole area); the
    /// replay and the bounds override it.
    fn on_draw_scene_3d(&mut self, _scene: Option<&Arc<Scene3DSnapshot>>, _bounds: Rect) {}

    fn on_push_clip(&mut self, clip: RoundedRect) -> Self::Scope;
    fn on_push_geometry_clip(&mut self, geometry: Option<&Arc<dyn IGeometryImpl>>) -> Self::Scope;
    fn on_push_opacity(&mut self, opacity: f64) -> Self::Scope;
    fn on_push_opacity_mask(&mut self, brush: Option<&dyn IBrush>, bounds: Rect) -> Self::Scope;
    fn on_push_transform(&mut self, matrix: Matrix) -> Self::Scope;
    fn on_push_render_options(&mut self, options: RenderOptions) -> Self::Scope;
    fn on_push_text_options(&mut self, options: TextOptions) -> Self::Scope;
    fn on_push_effect(&mut self, effect: Option<&std::sync::Arc<dyn crate::media::IImmutableEffect>>, bounds: Rect) -> Self::Scope;

    /// A blend group changes neither geometric bounds nor hit geometry. The
    /// default retains that behavior for existing analytical visitors; replay
    /// visitors override it to preserve isolation and the requested blend.
    fn on_push_compositing_layer(&mut self, _blend: BitmapBlendingMode, opacity: f64, _bounds: Rect) -> Self::Scope {
        self.on_push_opacity(opacity)
    }

    fn on_pop(&mut self, scope: Self::Scope);
}
