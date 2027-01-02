//! Render data: the recorded form of what a visual draws, its resources,
//! and the operations on it (replay, bounds, hit testing).

mod composition_painted_brush;
mod composition_render_data;
mod composition_render_data_scene_brush_content;
mod compositor_resource_helpers;
mod i_composition_render_resource;
mod i_render_data_geometry;
mod i_render_data_visitor;
mod immediate_render_data_scene_brush_content;
pub(crate) use ferroui_rendering_contracts::rendering::composition::drawing::recording_block;
mod render_data_drawing_context;
mod render_data_opcode;
mod render_data_payloads;
mod render_data_reader;
mod render_data_resources;
mod render_data_stream;
mod render_data_stream_bounds;
mod render_data_stream_hit_test;
mod render_data_stream_replay;
mod render_data_writer;
pub use ferroui_rendering_contracts::rendering::composition::drawing::render_op_arena;
mod server_composition_render_data;
mod server_composition_simple_pen;
mod server_resource_helper_extensions;

pub use composition_painted_brush::CompositionPaintedBrush;
#[cfg(any(test, feature = "testing"))]
pub use composition_painted_brush::{draw_with_painted_brushes, PaintedShape};
pub(crate) use composition_painted_brush::{
    can_isolate_brush, install_painted_brush_hooks, is_bounded_effect_context, is_painted_composition_brush,
    painted_brush_of, try_painted_brush_of,
};
#[cfg(not(any(test, feature = "testing")))]
pub(crate) use composition_painted_brush::{draw_with_painted_brushes, PaintedShape};
pub use composition_render_data::CompositionRenderData;
pub use composition_render_data_scene_brush_content::{
    CompositionRenderDataSceneBrushContent, CompositionRenderDataSceneBrushContentProperties,
};
pub use compositor_resource_helpers::{CompositorRefCountableResource, CompositorResourceHolder};
pub use i_composition_render_resource::ICompositionRenderResource;
pub use i_render_data_geometry::IRenderDataGeometry;
pub use i_render_data_visitor::IRenderDataVisitor;
pub use immediate_render_data_scene_brush_content::ImmediateRenderDataSceneBrushContent;
pub use render_data_drawing_context::{RecordedDrawing, RenderDataDrawingContext};
#[cfg(any(test, feature = "testing"))]
pub use render_data_drawing_context::RecordedResource;
pub use render_data_resources::{RenderDataResource, RenderDataResources, NULL_HANDLE};
pub use render_data_opcode::RenderDataOpcode;
pub use render_data_payloads::{
    DrawBitmapPayload, DrawCustomPayload, DrawEllipsePayload, DrawGeometryPayload, DrawGlyphRunPayload,
    DrawLinePayload, DrawRectanglePayload, DrawScene3DPayload, IRenderDataPayload, PushClipPayload,
    PushCompositingLayerPayload, PushEffectPayload, PushGeometryClipPayload, PushOpacityMaskPayload,
    PushOpacityPayload, PushRenderOptionsPayload, PushTextOptionsPayload, PushTransformPayload,
};
pub use render_data_reader::RenderDataReader;
pub(crate) use render_data_stream::may_have_places_below_surface;
pub use render_data_stream::{has_application_drawings, note_application_drawing, RenderDataStream};
pub use render_data_stream_bounds::{BoundsScope, BoundsVisitor};
pub use render_data_stream_hit_test::{HitTestScope, HitTestVisitor};
pub(crate) use render_data_stream_hit_test::transform_geometry_impl;
pub use render_data_stream_replay::{ReplayScope, ReplayVisitor};
pub use render_data_writer::RenderDataWriter;
pub use render_op_arena::{RenderOpArena, RenderOpArenaStats, RenderSlice};
pub use server_composition_render_data::ServerCompositionRenderData;
pub use server_resource_helper_extensions::{brush_get_server_resource, transform_get_server};
#[cfg(any(test, feature = "testing"))]
pub use server_resource_helper_extensions::{brush_get_server, pen_get_client, pen_get_server};
pub use server_composition_simple_pen::ServerCompositionSimplePen;
