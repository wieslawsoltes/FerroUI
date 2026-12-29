//! Tests of render data that are not from upstream: glyph runs and text
//! options in the stream, recording through the drawing context, and the
//! path of render data through a batch to the server. The upstream suites
//! of the stream (`Rendering/SceneGraph/*Tests.cs`) are ported in
//! `rendering/scene_graph/`.

use crate::rendering::composition::drawing::*;
use crate::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use crate::media::imaging::BitmapBlendingMode;
use crate::media::{
    BoxShadows, Colors, DrawingContext, Geometry, IBrush, IDashStyle, IPen, ImmediateDrawingContext, IntersectionResult,
    MediaContext, Pen, PenLineCap, PenLineJoin, RectangleGeometry, SolidColorBrush,
};
use crate::media::text_formatting::testing::{paragraph_properties, run_properties, utf16, TextTestScope};
use crate::media::text_formatting::{ITextSource, TextLayout};
use crate::media::{
    BaselinePixelAlignment, FormattedText, GlyphRun, TextHintingMode, TextOptions, TextRenderingMode, TextTrimming,
    TextWrapping, Typeface,
};
use crate::platform::{IDrawingContextImpl, IGlyphRunImpl};
use crate::rendering::composition::transport::{BatchStreamData, BatchStreamReader, BatchStreamWriter};
use crate::rendering::composition::Compositor;
use crate::rendering::scene_graph::ICustomDrawOperation;
use crate::rendering::testing::recorded_opcodes;
use crate::rendering::testing::{
    DrawingLog, ManualRenderLoop, MockDrawingContextImpl, MockGlyphRunImpl,
    MockPlatformRenderInterface,
};
use crate::threading::Dispatcher;
use crate::*;
use std::cell::Cell;
use std::rc::Rc;

fn brush() -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(Colors::RED))
}

fn b(brush: &Rc<dyn IBrush>) -> Option<RenderDataResource> {
    Some(RenderDataResource::Brush(brush.clone()))
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> RoundedRect {
    RoundedRect::from_rect(Rect::new(x, y, w, h))
}

/// A glyph run of the default test font at an em size of 12.
fn glyph_run(text: &str) -> Rc<GlyphRun> {
    let glyph_typeface = Typeface::default_typeface().glyph_typeface();
    let glyphs: Vec<u16> =
        text.chars().map(|c| glyph_typeface.character_to_glyph_map().get_glyph(c as i32)).collect();
    GlyphRun::from_glyph_indices(glyph_typeface, 12.0, utf16(text), &glyphs, None, 0)
}

fn tile_brush() -> Rc<dyn crate::media::ITileBrush> {
    Rc::new(crate::media::immutable::ImmutableImageBrush::from_bitmap(None))
}

fn replay(stream: &RenderDataStream) -> Vec<String> {
    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.log_transforms = false;
    stream.replay(&mut context);
    log.entries()
}

use crate::rendering::scene_graph::scene_graph_test_support::Counter;

struct TestOperation {
    bounds: Rect,
    rendered: Counter,
    disposed: Counter,
}

impl TestOperation {
    fn new(bounds: Rect) -> std::sync::Arc<TestOperation> {
        std::sync::Arc::new(TestOperation { bounds, rendered: Counter::default(), disposed: Counter::default() })
    }
}

impl ICustomDrawOperation for TestOperation {
    fn bounds(&self) -> Rect {
        self.bounds
    }
    fn hit_test(&self, p: Point) -> bool {
        self.bounds.contains(p)
    }
    fn render(&self, _context: &mut ImmediateDrawingContext<'_>) {
        self.rendered.set(self.rendered.get() + 1);
    }
    fn equals(&self, other: &dyn ICustomDrawOperation) -> bool {
        std::ptr::addr_eq(self as *const Self, other as *const dyn ICustomDrawOperation)
    }
    fn dispose(&self) {
        self.disposed.set(self.disposed.get() + 1);
    }
}

// --- replay ---------------------------------------------------------------

#[test]
fn replay_forwards_glyph_run_and_skips_a_missing_one() {
    let glyph_run: std::sync::Arc<dyn IGlyphRunImpl> = MockGlyphRunImpl::new(Rect::new(1.0, 2.0, 30.0, 12.0));
    let mut stream = RenderDataStream::new();
    stream.draw_glyph_run(b(&brush()), Some(glyph_run.clone()));
    stream.draw_glyph_run(b(&brush()), None);
    assert_eq!(replay(&stream), ["DrawGlyphRun Red 1, 2, 30, 12"]);

    // The stream holds a reference to the platform glyph run until it is
    // disposed.
    assert_eq!(std::sync::Arc::strong_count(&glyph_run), 2);
    stream.dispose_resources();
    stream.dispose();
    assert_eq!(std::sync::Arc::strong_count(&glyph_run), 1);
}

#[test]
fn resources_are_interned_by_reference() {
    let (b1, b2) = (brush(), brush());
    let mut stream = RenderDataStream::new();
    for _ in 0..3 {
        stream.draw_ellipse(b(&b1), None, None, Rect::new(0.0, 0.0, 1.0, 1.0));
    }
    stream.draw_ellipse(b(&b2), None, None, Rect::new(0.0, 0.0, 1.0, 1.0));
    assert_eq!(stream.resource_count(), 2);
    let mut resources = RenderDataResources::default();
    assert_eq!(resources.intern(None), NULL_HANDLE);
    assert!(resources.get(NULL_HANDLE).is_none());
}

// --- bounds ---------------------------------------------------------------

#[test]
fn glyph_run_bounds_are_its_platform_bounds_inside_text_options_and_transforms() {
    let glyph_run: std::sync::Arc<dyn IGlyphRunImpl> = MockGlyphRunImpl::new(Rect::new(1.0, 2.0, 30.0, 12.0));
    let mut stream = RenderDataStream::new();
    stream.draw_glyph_run(b(&brush()), Some(glyph_run.clone()));
    assert_eq!(stream.calculate_bounds(), Some(Rect::new(1.0, 2.0, 30.0, 12.0)));

    let mut stream = RenderDataStream::new();
    stream.draw_rectangle(b(&brush()), None, None, rect(0.0, 0.0, 5.0, 5.0), &BoxShadows::default());
    stream.push_text_options(TextOptions::default());
    stream.push_transform(Matrix::create_translation(100.0, 50.0));
    stream.draw_glyph_run(b(&brush()), Some(glyph_run));
    stream.pop();
    stream.pop();
    assert_eq!(stream.calculate_bounds(), Some(Rect::new(0.0, 0.0, 131.0, 64.0)));

    // A missing glyph run contributes the empty rectangle at the origin.
    let mut stream = RenderDataStream::new();
    stream.draw_glyph_run(b(&brush()), None);
    assert_eq!(stream.calculate_bounds(), Some(Rect::default()));

    // An empty text options scope contributes nothing.
    let mut stream = RenderDataStream::new();
    stream.push_text_options(TextOptions::default());
    stream.pop();
    assert_eq!(stream.calculate_bounds(), None);
}

// --- hit testing ----------------------------------------------------------

#[test]
fn glyph_run_is_hit_inside_its_bounds_also_inside_a_text_options_scope() {
    let glyph_run: std::sync::Arc<dyn IGlyphRunImpl> = MockGlyphRunImpl::new(Rect::new(10.0, 10.0, 30.0, 12.0));
    let mut stream = RenderDataStream::new();
    stream.push_text_options(TextOptions::default());
    stream.draw_glyph_run(b(&brush()), Some(glyph_run.clone()));
    stream.draw_glyph_run(b(&brush()), None);
    stream.pop();
    assert!(stream.hit_test(Point::new(10.0, 10.0)));
    assert!(stream.hit_test(Point::new(39.0, 21.0)));
    // The right and bottom edges are excluded.
    assert!(!stream.hit_test(Point::new(40.0, 15.0)));
    assert!(!stream.hit_test(Point::new(15.0, 22.0)));
    assert!(!stream.hit_test(Point::new(5.0, 15.0)));

    // The hit test does not depend on the brush.
    let mut stream = RenderDataStream::new();
    stream.draw_glyph_run(None, Some(glyph_run.clone()));
    assert!(stream.hit_test(Point::new(15.0, 15.0)));

    // A geometry is tested against the bounds of the run.
    let (scope, _render_interface) = MockPlatformRenderInterface::install();
    let mut stream = RenderDataStream::new();
    stream.draw_glyph_run(b(&brush()), Some(glyph_run));
    let inside = RectangleGeometry::with_rect(Rect::new(15.0, 12.0, 2.0, 2.0)).upcast();
    assert_eq!(stream.hit_test_geometry(&inside), IntersectionResult::FullyContains);
    scope.dispose();
}

#[test]
fn a_clip_restricts_the_hit_test_of_a_glyph_run_and_text_options_keep_it() {
    let glyph_run: std::sync::Arc<dyn IGlyphRunImpl> = MockGlyphRunImpl::new(Rect::new(0.0, 0.0, 30.0, 12.0));
    let mut stream = RenderDataStream::new();
    stream.push_clip(rect(0.0, 0.0, 10.0, 12.0));
    stream.push_text_options(TextOptions::default());
    stream.draw_glyph_run(b(&brush()), Some(glyph_run));
    stream.pop();
    stream.pop();
    assert!(stream.hit_test(Point::new(5.0, 5.0)));
    assert!(!stream.hit_test(Point::new(20.0, 5.0)));
}

#[test]
fn geometry_hit_test_reports_the_intersection() {
    let (scope, _render_interface) = MockPlatformRenderInterface::install();
    let mut stream = RenderDataStream::new();
    stream.draw_rectangle(b(&brush()), None, None, rect(0.0, 0.0, 10.0, 10.0), &BoxShadows::default());
    let inside = RectangleGeometry::with_rect(Rect::new(2.0, 2.0, 2.0, 2.0)).upcast();
    let outside = RectangleGeometry::with_rect(Rect::new(50.0, 50.0, 2.0, 2.0)).upcast();
    // The hit test geometry lies inside the rectangle, which fully contains it.
    assert_eq!(stream.hit_test_geometry(&inside), IntersectionResult::FullyContains);
    assert_eq!(stream.hit_test_geometry(&outside), IntersectionResult::Empty);
    scope.dispose();
}

// --- serialization ----------------------------------------------------------

fn round_trip(stream: &RenderDataStream) -> RenderDataStream {
    let mut data = BatchStreamData::new();
    stream.serialize_to(&mut BatchStreamWriter::new(&mut data));
    let mut result = RenderDataStream::new();
    let mut reader = BatchStreamReader::new(&mut data);
    result.deserialize_from(&mut reader, &|_| None);
    assert!(reader.is_object_eof() && reader.is_struct_eof());
    result
}

#[test]
fn compositing_layer_public_recording_round_trip_preserves_blend_opacity_bounds_and_order() {
    let (scope, render_interface) = MockPlatformRenderInterface::install();
    render_interface.set_supports_compositing_layers(true);
    let mut recorder = RenderDataDrawingContext::new(None);
    {
        let mut context = DrawingContext::new(&mut recorder);
        let empty = context.try_push_compositing_layer(
            BitmapBlendingMode::Multiply, 0.5, Rect::new(0.0, 0.0, 1.0, 1.0),
        ).unwrap();
        context.pop(empty);
        // The hint deliberately does not cover the drawing: it is not a clip.
        let _outer = context.try_push_compositing_layer(
            BitmapBlendingMode::Multiply, 0.5, Rect::new(50.0, 60.0, 1.0, 1.0),
        ).unwrap();
        let _clip = context.push_clip(Rect::new(0.0, 0.0, 10.0, 10.0));
        let _inner = context.try_push_compositing_layer(
            BitmapBlendingMode::Screen, 0.25, Rect::new(1.0, 2.0, 30.0, 4.0),
        ).unwrap();
        context.fill_rectangle(&brush(), Rect::new(1.0, 2.0, 30.0, 4.0), 0.0);
        // Dropping the public context closes all three recorded states.
    }
    let content = recorder.get_immediate_scene_brush_content(tile_brush(), None, true).unwrap();
    let copy = content.with_stream(round_trip).unwrap();
    assert_eq!(copy.depth(), 0);
    assert_eq!(copy.max_depth(), 3);
    assert_eq!(recorded_opcodes(&copy), [
        RenderDataOpcode::PushCompositingLayer, RenderDataOpcode::PushClip,
        RenderDataOpcode::PushCompositingLayer, RenderDataOpcode::DrawRectangle,
        RenderDataOpcode::Pop, RenderDataOpcode::Pop, RenderDataOpcode::Pop,
    ]);
    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.log_transforms = false;
    context.supports_compositing_layers = true;
    copy.replay(&mut context);
    assert_eq!(log.entries(), [
        "PushCompositingLayer Multiply 0.5 50, 60, 1, 1",
        "PushRoundedClip 0, 0, 10, 10",
        "PushCompositingLayer Screen 0.25 1, 2, 30, 4",
        "DrawRectangle Red none 1, 2, 30, 4 shadows=0",
        "PopCompositingLayer", "PopClip", "PopCompositingLayer",
    ]);
    // Render data reports conservative draw bounds; clipping is considered
    // by hit testing, not by the bounds visitor.
    assert_eq!(copy.calculate_bounds(), Some(Rect::new(1.0, 2.0, 30.0, 4.0)));
    assert!(copy.hit_test(Point::new(5.0, 3.0)));
    assert!(!copy.hit_test(Point::new(15.0, 3.0)));
    scope.dispose();
}

#[test]
fn compositing_layer_recording_declines_unsupported_backend_without_a_scope() {
    let (scope, _render_interface) = MockPlatformRenderInterface::install();
    let mut recorder = RenderDataDrawingContext::new(None);
    {
        let mut context = DrawingContext::new(&mut recorder);
        let clip = context.push_clip(Rect::new(0.0, 0.0, 10.0, 10.0));
        assert!(context.try_push_compositing_layer(
            BitmapBlendingMode::Multiply, 0.5, Rect::new(0.0, 0.0, 10.0, 10.0),
        ).is_none());
        context.fill_rectangle(&brush(), Rect::new(1.0, 1.0, 2.0, 2.0), 0.0);
        context.pop(clip);
    }
    let content = recorder.get_immediate_scene_brush_content(tile_brush(), None, true).unwrap();
    assert_eq!(content.with_stream(recorded_opcodes), Some(vec![
        RenderDataOpcode::PushClip, RenderDataOpcode::DrawRectangle, RenderDataOpcode::Pop,
    ]));
    assert_eq!(content.with_stream(replay).unwrap(), [
        "PushRoundedClip 0, 0, 10, 10", "DrawRectangle Red none 1, 1, 2, 2 shadows=0", "PopClip",
    ]);
    scope.dispose();
}

#[test]
fn compositing_layer_replay_on_an_unsupported_backend_falls_back_to_its_opacity() {
    let mut stream = RenderDataStream::new();
    stream.push_compositing_layer(BitmapBlendingMode::Multiply, 0.5, Rect::new(0.0, 0.0, 2.0, 2.0));
    stream.draw_rectangle(b(&brush()), None, None, rect(0.0, 0.0, 2.0, 2.0), &BoxShadows::default());
    stream.pop();
    let entries = replay(&stream);
    assert_eq!(entries.first().map(String::as_str), Some("PushOpacity 0.5"));
    assert_eq!(entries.last().map(String::as_str), Some("PopOpacity"));
    assert!(entries.iter().all(|entry| !entry.contains("CompositingLayer")));
}

#[test]
fn round_trip_preserves_text_options_and_glyph_runs() {
    let glyph_run: std::sync::Arc<dyn IGlyphRunImpl> = MockGlyphRunImpl::new(Rect::new(1.0, 2.0, 30.0, 12.0));
    let options = TextOptions {
        text_rendering_mode: TextRenderingMode::Alias,
        text_hinting_mode: TextHintingMode::Strong,
        baseline_pixel_alignment: BaselinePixelAlignment::Aligned,
    };
    let mut stream = RenderDataStream::new();
    stream.push_text_options(options);
    stream.draw_glyph_run(b(&brush()), Some(glyph_run.clone()));
    stream.pop();

    let copy = round_trip(&stream);
    assert_eq!(copy.max_depth(), 1);
    assert_eq!(
        replay(&copy),
        ["PushTextOptions Alias Strong Aligned", "DrawGlyphRun Red 1, 2, 30, 12", "PopTextOptions"]
    );
    assert_eq!(copy.calculate_bounds(), Some(Rect::new(1.0, 2.0, 30.0, 12.0)));
    assert!(copy.hit_test(Point::new(5.0, 5.0)));
    match copy.get_resource(1) {
        Some(RenderDataResource::GlyphRun(run)) => assert!(std::sync::Arc::ptr_eq(run, &glyph_run)),
        _ => panic!("the glyph run did not survive the round trip"),
    }
}

/// One of them is in nearly every recording that is sent, and the other in that of every text.
#[test]
fn a_brush_and_a_glyph_run_are_sent_without_a_block() {
    use crate::rendering::composition::transport::BatchObject;
    let (brush, glyph_run) = (brush(), MockGlyphRunImpl::new(Rect::new(1.0, 2.0, 30.0, 12.0)));
    let glyph_run: std::sync::Arc<dyn IGlyphRunImpl> = glyph_run;
    let mut stream = RenderDataStream::new();
    stream.draw_glyph_run(b(&brush), Some(glyph_run.clone()));

    let mut data = BatchStreamData::new();
    stream.serialize_to(&mut BatchStreamWriter::new(&mut data));

    // The handles themselves: those of the brush and of the glyph run that were recorded.
    let sent: Vec<BatchObject> = data.take_objects_for_tests();
    match sent.as_slice() {
        [BatchObject::Brush(sent_brush), BatchObject::GlyphRun(sent_run)] => {
            assert_eq!(brush.to_shared().expect("its shared form").reference_id(), sent_brush.reference_id());
            assert!(std::sync::Arc::ptr_eq(&glyph_run, sent_run));
        }
        _ => panic!("the brush or the glyph run is sent another way"),
    }
}

// --- recording --------------------------------------------------------------

#[test]
fn recording_elides_empty_scopes_and_no_op_pushes() {
    let mut recorder = RenderDataDrawingContext::new(None);
    {
        let mut context = DrawingContext::new(&mut recorder);
        let empty = context.push_clip(Rect::new(0.0, 0.0, 5.0, 5.0));
        context.pop(empty);
        let identity = context.push_transform(Matrix::IDENTITY);
        let opaque = context.push_opacity(1.0);
        let clip = context.push_clip(Rect::new(0.0, 0.0, 10.0, 10.0));
        context.fill_rectangle(&brush(), Rect::new(0.0, 0.0, 4.0, 4.0), 0.0);
        context.pop(clip);
        context.pop(opaque);
        context.pop(identity);
        // Empty rectangles and invisible content are not recorded at all.
        context.fill_rectangle(&brush(), Rect::new(0.0, 0.0, 0.0, 0.0), 0.0);
    }
    let content = recorder
        .get_immediate_scene_brush_content(tile_brush(), None, true)
        .expect("something was drawn");
    assert_eq!(
        content.with_stream(recorded_opcodes),
        Some(vec![RenderDataOpcode::PushClip, RenderDataOpcode::DrawRectangle, RenderDataOpcode::Pop])
    );
    assert_eq!(
        content.with_stream(replay).unwrap(),
        ["PushRoundedClip 0, 0, 10, 10", "DrawRectangle Red none 0, 0, 4, 4 shadows=0", "PopClip"]
    );
}

#[test]
fn recording_nothing_yields_no_stream_and_unpopped_scopes_are_flushed() {
    let mut recorder = RenderDataDrawingContext::new(None);
    {
        let mut context = DrawingContext::new(&mut recorder);
        let _ = context.push_opacity(0.5);
    }
    assert!(recorder.get_immediate_scene_brush_content(tile_brush(), None, true).is_none());

    use crate::media::IDrawingContextCore;
    recorder.push_opacity_core(0.5);
    recorder.draw_ellipse_core(Some(&brush()), None, Rect::new(0.0, 0.0, 1.0, 1.0));
    let content = recorder
        .get_immediate_scene_brush_content(tile_brush(), None, true)
        .expect("something was drawn");
    assert_eq!(content.with_stream(RenderDataStream::depth), Some(0));
    assert_eq!(content.with_stream(replay).unwrap().last().map(String::as_str), Some("PopOpacity"));
}

#[test]
fn recording_elides_empty_text_options_scopes_and_glyph_runs_without_foreground() {
    let _text = TextTestScope::new();
    let run = glyph_run("abc");
    let bounds = run.platform_impl().bounds();

    let mut recorder = RenderDataDrawingContext::new(None);
    {
        let mut context = DrawingContext::new(&mut recorder);
        let empty = context.push_text_options(TextOptions::default());
        context.draw_glyph_run(None, &run);
        context.pop(empty);
        let options = context
            .push_text_options(TextOptions { text_hinting_mode: TextHintingMode::Light, ..Default::default() });
        context.draw_glyph_run(Some(&brush()), &run);
        context.pop(options);
    }
    let content = recorder
        .get_immediate_scene_brush_content(tile_brush(), None, true)
        .expect("something was drawn");
    assert_eq!(
        content.with_stream(recorded_opcodes),
        Some(vec![RenderDataOpcode::PushTextOptions, RenderDataOpcode::DrawGlyphRun, RenderDataOpcode::Pop])
    );
    assert_eq!(
        content.with_stream(replay).unwrap(),
        [
            "PushTextOptions Unspecified Light Unspecified".to_string(),
            format!("DrawGlyphRun Red {bounds}"),
            "PopTextOptions".to_string()
        ]
    );
    // The recorded run is the platform glyph run of the glyph run.
    content.with_stream(|stream| match stream.get_resource(1) {
        Some(RenderDataResource::GlyphRun(recorded)) => assert!(std::sync::Arc::ptr_eq(recorded, &run.platform_impl())),
        _ => panic!("the glyph run was not recorded"),
    });
}

// --- end to end through the compositor -------------------------------------

struct Fixture {
    _dispatcher_scope: crate::threading::UnitTestDispatcherScope,
    locator_scope: Rc<dyn crate::reactive::IDisposable>,
    render_interface: Rc<MockPlatformRenderInterface>,
    render_loop: std::sync::Arc<ManualRenderLoop>,
    compositor: Rc<Compositor>,
}

impl Fixture {
    fn new() -> Fixture {
        let dispatcher_scope = Dispatcher::unit_test_scope();
        let (locator_scope, render_interface) = MockPlatformRenderInterface::install();
        let render_loop = ManualRenderLoop::new();
        let compositor = Compositor::with_scheduler(
            render_loop.clone(),
            None,
            false,
            &MediaContext::instance().scheduler(),
            Dispatcher::ui_thread(),
            None,
            None,
        );
        Fixture { _dispatcher_scope: dispatcher_scope, locator_scope, render_interface, render_loop, compositor }
    }

    fn record(&self, draw: impl FnOnce(&mut DrawingContext<'_>)) -> Option<Rc<CompositionRenderData>> {
        let mut recorder = RenderDataDrawingContext::new(Some(self.compositor.clone()));
        {
            let mut context = DrawingContext::new(&mut recorder);
            draw(&mut context);
        }
        recorder.get_render_results()
    }

    /// Records for a visual that already has `previous`, as the renderer does.
    fn record_for(
        &self,
        previous: &Rc<CompositionRenderData>,
        previous_is_shared: bool,
        draw: impl FnOnce(&mut DrawingContext<'_>),
    ) -> RecordedDrawing {
        let mut recorder = RenderDataDrawingContext::new(Some(self.compositor.clone()));
        {
            let mut context = DrawingContext::new(&mut recorder);
            draw(&mut context);
        }
        recorder.get_render_results_for(Some(previous), previous_is_shared)
    }

    fn commit_and_tick(&self) {
        self.compositor.commit();
        self.render_loop.tick();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.locator_scope.dispose();
    }
}

/// Every element that draws has one of the first on the UI thread and one of the second on the render thread, beside the bytes of its operations: a
/// field for what few drawings have is a field of all of them.
#[test]
fn what_a_drawing_takes_beside_its_operations() {
    use std::mem::size_of;
    assert!(size_of::<RenderDataResource>() <= 24, "a resource: {}", size_of::<RenderDataResource>());
    assert!(size_of::<RenderDataStream>() <= 112, "a recording: {}", size_of::<RenderDataStream>());
    assert!(size_of::<CompositionRenderData>() <= 184, "a drawing: {}", size_of::<CompositionRenderData>());
    assert!(size_of::<ServerCompositionRenderData>() <= 256, "a drawing, sent: {}", size_of::<ServerCompositionRenderData>());
}

#[test]
fn render_data_reaches_the_server_through_a_batch() {
    let fixture = Fixture::new();
    let render_data = fixture
        .record(|context| {
            let clip = context.push_clip(Rect::new(0.0, 0.0, 10.0, 10.0));
            context.fill_rectangle(&brush(), Rect::new(1.2, 1.2, 4.0, 4.0), 0.0);
            context.pop(clip);
        })
        .expect("something was drawn");
    assert!(render_data.hit_test(Point::new(2.0, 2.0)));
    assert!(!render_data.hit_test(Point::new(8.0, 8.0)));

    // Nothing exists on the server until the batch has been applied.
    let server = fixture.compositor.server().clone();
    assert_eq!(server.object_count(), 0);
    let batch = fixture.compositor.commit();
    assert!(!batch.processed().is_completed());
    fixture.render_loop.tick();
    assert!(batch.processed().is_completed());
    assert!(batch.rendered().is_completed());
    assert_eq!(server.last_batch_id(), batch.sequence_id());

    let server_data = server.get::<ServerCompositionRenderData>(render_data.server()).expect("created by the batch");
    let bounds = server_data.bounds().expect("has content");
    assert_eq!((bounds.left, bounds.top, bounds.right, bounds.bottom), (1.0, 1.0, 6.0, 6.0));

    let log = fixture.render_interface.log().clone();
    let mut context = MockDrawingContextImpl::new(log.clone());
    server_data.render(&mut context);
    assert_eq!(
        log.entries(),
        ["PushRoundedClip 0, 0, 10, 10", "DrawRectangle Red none 1.2, 1.2, 4, 4 shadows=0", "PopClip"]
    );

    // Disposal travels in the next batch.
    render_data.dispose();
    fixture.compositor.commit();
    assert_eq!(server.object_count(), 1);
    fixture.render_loop.tick();
    assert_eq!(server.object_count(), 0);
    assert!(server_data.is_disposed());
}

#[test]
fn text_reaches_the_server_through_a_batch() {
    let _text = TextTestScope::new();
    let fixture = Fixture::new();
    let text = FormattedText::new(
        "abc",
        crate::utilities::Locale::UNKNOWN,
        crate::media::FlowDirection::LeftToRight,
        Typeface::default_typeface(),
        12.0,
        Some(brush()),
    );
    let options = TextOptions { text_rendering_mode: TextRenderingMode::Antialias, ..Default::default() };
    let render_data = fixture
        .record(|context| {
            let state = context.push_text_options(options);
            context.draw_text(&text, Point::new(10.0, 20.0));
            context.pop(state);
        })
        .expect("something was drawn");
    // Three glyphs of 6 by a glyph run height of 12.
    assert!(render_data.hit_test(Point::new(11.0, 21.0)));
    assert!(render_data.hit_test(Point::new(27.0, 31.0)));
    assert!(!render_data.hit_test(Point::new(29.0, 21.0)));
    assert!(!render_data.hit_test(Point::new(9.0, 21.0)));

    let server = fixture.compositor.server().clone();
    let batch = fixture.compositor.commit();
    fixture.render_loop.tick();
    assert!(batch.processed().is_completed());

    let server_data = server.get::<ServerCompositionRenderData>(render_data.server()).expect("created by the batch");
    let bounds = server_data.bounds().expect("has content");
    assert_eq!((bounds.left, bounds.right), (10.0, 28.0));
    // The server bounds are rounded out to whole pixels.
    assert!((12.0..=13.0).contains(&(bounds.bottom - bounds.top)));
    assert!(bounds.top >= 20.0);

    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.log_transforms = false;
    server_data.render(&mut context);
    let entries = log.entries();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0], "PushTextOptions Antialias Unspecified Unspecified");
    assert!(entries[1].starts_with("DrawGlyphRun Red ") && entries[1].ends_with(", 18, 12"));
    assert_eq!(entries[2], "PopTextOptions");

    render_data.dispose();
    fixture.compositor.commit();
    fixture.render_loop.tick();
    assert!(server_data.is_disposed());
}

#[test]
fn commit_is_requested_through_the_scheduler_and_runs_with_the_frame() {
    let fixture = Fixture::new();
    let server = fixture.compositor.server().clone();
    // A job of the server is `Send`: the counter is atomic.
    let ran = std::sync::Arc::new(std::sync::atomic::AtomicI32::new(0));
    let (before, job) = (ran.clone(), ran.clone());
    fixture.compositor.request_composition_update(move || {
        before.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    fixture.compositor.post_server_job(
        move |_| {
            job.fetch_add(10, std::sync::atomic::Ordering::SeqCst);
        },
        false,
    );
    assert!(MediaContext::instance().is_render_scheduled());

    Dispatcher::ui_thread().run_jobs(None);
    // The media context committed; the server has not run yet.
    assert_eq!(ran.load(std::sync::atomic::Ordering::SeqCst), 1);
    fixture.render_loop.tick();
    assert_eq!(ran.load(std::sync::atomic::Ordering::SeqCst), 11);
    assert!(server.last_batch_id() > 0);
}

#[test]
fn server_object_ids_are_reused_only_after_their_disposal_was_committed() {
    let fixture = Fixture::new();
    let first = fixture.record(|c| c.fill_rectangle(&brush(), Rect::new(0.0, 0.0, 1.0, 1.0), 0.0)).unwrap();
    first.dispose();
    let second = fixture.record(|c| c.fill_rectangle(&brush(), Rect::new(0.0, 0.0, 2.0, 2.0), 0.0)).unwrap();
    assert_ne!(first.server(), second.server());
    fixture.compositor.commit();
    fixture.render_loop.tick();
    let third = fixture.record(|c| c.fill_rectangle(&brush(), Rect::new(0.0, 0.0, 3.0, 3.0), 0.0)).unwrap();
    assert_eq!(third.server(), first.server());
    fixture.compositor.commit();
    fixture.render_loop.tick();
    let server = fixture.compositor.server();
    assert_eq!(server.object_count(), 2);
    let bounds = server.get::<ServerCompositionRenderData>(third.server()).unwrap().bounds().unwrap();
    assert_eq!(bounds.right, 3.0);
}

/// An immutable pen that counts how often a recording asks it what it is.
struct AskedPen {
    pen: ImmutablePen,
    asked: Cell<usize>,
}

impl IPen for AskedPen {
    fn brush(&self) -> Option<Rc<dyn IBrush>> {
        self.pen.brush()
    }
    fn dash_style(&self) -> Option<Rc<dyn IDashStyle>> {
        self.pen.dash_style()
    }
    fn line_cap(&self) -> PenLineCap {
        self.pen.line_cap()
    }
    fn line_join(&self) -> PenLineJoin {
        self.pen.line_join()
    }
    fn miter_limit(&self) -> f64 {
        self.pen.miter_limit()
    }
    fn thickness(&self) -> f64 {
        self.pen.thickness()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        &self.pen
    }
    fn as_immutable_pen(&self) -> Option<&ImmutablePen> {
        self.asked.set(self.asked.get() + 1);
        Some(&self.pen)
    }
    fn into_immutable_pen(self: Rc<Self>) -> Rc<ImmutablePen> {
        Rc::new(ImmutablePen::from_uint32(0xff00_0000, self.pen.thickness()))
    }
}

#[test]
fn a_pen_is_looked_up_once_for_the_drawings_that_follow_with_it() {
    let fixture = Fixture::new();
    let pens = [1.0, 2.0].map(|thickness| Rc::new(AskedPen { pen: ImmutablePen::from_uint32(0xff00_0000, thickness), asked: Cell::new(0) }));
    let [first, second] = pens.each_ref().map(|pen| pen.clone() as Rc<dyn IPen>);
    let geometry = RectangleGeometry::with_rect(Rect::new(1.0, 1.0, 5.0, 5.0)).upcast::<Geometry>();
    let count = |drawings: i32| {
        pens.iter().for_each(|pen| pen.asked.set(0));
        fixture.record(|c| {
            for pen in [&first, &second] {
                for i in 0..drawings {
                    c.draw_line(pen, Point::new(0.0, 0.0), Point::new(f64::from(i), 5.0));
                    c.draw_rectangle(Some(&brush()), Some(pen), Rect::new(0.0, 0.0, 5.0, f64::from(i) + 1.0), 0.0, 0.0, &BoxShadows::default());
                    c.draw_geometry(None, Some(pen), &geometry);
                }
            }
        });
        [pens[0].asked.get(), pens[1].asked.get()]
    };
    let once = count(1);
    assert!(once[0] > 0 && once[0] == once[1], "{once:?}");
    assert_eq!(count(100), once, "300 drawings with a pen look it up as often as three");
}

/// What a recording is made of does not follow from what was drawn before: in any order of pens, brushes and scopes the operations and the table of the
/// objects are those of a recording that looks up each of them each time.
#[test]
fn a_pen_that_is_known_is_recorded_as_one_that_is_looked_up() {
    use crate::media::ref_adapter::RefAdapter;
    use super::drawing::{brush_get_server, pen_get_client, pen_get_server, RecordedResource};
    let geometry_get_server = |geometry: &Ref<Geometry>, compositor: Option<&Compositor>| -> Option<RenderDataResource> {
        let adapter = Rc::new(RefAdapter(geometry.clone()));
        match compositor {
            Some(compositor) => Some(RenderDataResource::ServerGeometry {
                server: ICompositionRenderResource::get_for_compositor(&*adapter, compositor),
                client: adapter,
            }),
            None => geometry.platform_impl().map(RenderDataResource::GeometryImpl),
        }
    };
    let fixture = Fixture::new();
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 33) as usize % below
    };
    let changing = [Pen::from_uint32(0xffff_0000, 1.0), Pen::from_uint32(0xff00_ff00, 2.0)];
    let mut pens: Vec<Rc<dyn IPen>> = changing.iter().map(Into::into).collect();
    pens.extend([3.0, 4.0].map(|thickness| Rc::new(ImmutablePen::from_uint32(0xff00_00ff, thickness)) as Rc<dyn IPen>));
    let changing_brush = SolidColorBrush::with_color(Colors::RED);
    let brushes: Vec<Rc<dyn IBrush>> = vec![(&changing_brush).into(), brush()];
    let geometries = [2.0, 3.0].map(|size| RectangleGeometry::with_rect(Rect::new(1.0, 1.0, size, size)).upcast::<Geometry>());
    let shadows = BoxShadows::default();

    // One recorder for all: a recording starts with the emptied one of the drawing before.
    let mut recorder = RenderDataDrawingContext::new(Some(fixture.compositor.clone()));
    let mut kept: Option<Rc<CompositionRenderData>> = None;
    for round in 0..300 {
        let compositor = Some(&*fixture.compositor);
        let mut by_hand = RenderDataStream::new();
        let mut held: Vec<RecordedResource> = Vec::new();
        let mut hold = |resource: RecordedResource| {
            if !held.iter().any(|known| known.identity() == resource.identity()) {
                held.push(resource);
            }
        };
        let mut drawn = 0;
        {
            let mut c = DrawingContext::new(&mut recorder);
            for _ in 0..next(12) + 1 {
                // A scope nothing is drawn in is not there, and what it wrote is taken back.
                if next(4) == 0 {
                    let scope = c.push_opacity(0.5);
                    c.pop(scope);
                    continue;
                }
                let kind = next(4);
                let pen = Some(&pens[next(4)]).filter(|_| kind == 0 || next(4) > 0);
                let brush = Some(&brushes[next(2)]).filter(|_| kind > 0 && (pen.is_none() || next(2) == 0));
                let geometry = &geometries[next(2)];
                if let Some(brush) = brush.filter(|brush| brush.as_mutable_brush().is_some()) {
                    hold(RecordedResource::Brush(brush.clone()));
                }
                if let Some(pen) = pen.filter(|pen| pen.as_immutable_pen().is_none()) {
                    hold(RecordedResource::Pen(pen.clone()));
                }
                let server = |pen: Option<&Rc<dyn IPen>>| pen_get_server(pen, compositor);
                let client = |pen: Option<&Rc<dyn IPen>>| pen_get_client(pen, compositor);
                let (p1, p2) = (Point::new(next(9) as f64, 1.0), Point::new(20.0, next(9) as f64));
                drawn += 1;
                match kind {
                    0 => {
                        let pen = pen.expect("a line has one");
                        c.draw_line(pen, p1, p2);
                        by_hand.draw_line(server(Some(pen)), client(Some(pen)), p1, p2);
                    }
                    1 => {
                        let rect = RoundedRect::from_rect(Rect::new(p1.x, p1.y, 5.0, 5.0));
                        c.draw_rounded_rectangle(brush, pen, rect, &shadows);
                        by_hand.draw_rectangle(brush_get_server(brush, compositor), server(pen), client(pen), rect, &shadows);
                    }
                    2 => {
                        hold(RecordedResource::Custom(Rc::new(RefAdapter(geometry.clone()))));
                        c.draw_geometry(brush, pen, geometry);
                        by_hand.draw_geometry(brush_get_server(brush, compositor), server(pen), client(pen), geometry_get_server(geometry, compositor));
                    }
                    _ => {
                        let platform = geometry.platform_impl().expect("a rectangle has one");
                        c.draw_geometry_impl(brush, pen, &platform);
                        by_hand.draw_geometry(brush_get_server(brush, compositor), server(pen), client(pen), Some(RenderDataResource::GeometryImpl(platform)));
                    }
                }
            }
        }
        if drawn == 0 || next(3) == 0 {
            recorder.reset();
            continue;
        }
        match recorder.get_render_results_for(kept.as_ref(), next(2) == 0) {
            RecordedDrawing::New(data) => {
                if let Some(old) = std::mem::replace(&mut kept, data) {
                    old.dispose();
                }
            }
            RecordedDrawing::Same | RecordedDrawing::Updated => {}
        }
        let data = kept.as_ref().expect("something was drawn");
        assert!(data.has_recording(&by_hand, &held), "round {round}");
        fixture.commit_and_tick();
    }
    if let Some(data) = kept {
        data.dispose();
    }
    fixture.commit_and_tick();
}

/// Each recording has a table of its own. One that begins with the pen the one before it ended with looks it up, whatever became of that one.
#[test]
fn a_recording_that_begins_with_the_pen_of_the_one_before_has_it_in_its_own_table() {
    use super::drawing::{pen_get_client, pen_get_server, RecordedResource};
    fn recordings() {
        let fixture = Fixture::new();
        let mut recorder = RenderDataDrawingContext::new(Some(fixture.compositor.clone()));
        let (p1, p2) = (Point::new(1.0, 2.0), Point::new(3.0, 4.0));
        let immutable: Rc<dyn IPen> = Rc::new(ImmutablePen::from_uint32(0xff00_00ff, 3.0));
        let changing = Pen::from_uint32(0xffff_0000, 1.0);
        // The same ones for each recording, or none would be as the one before.
        let brushes = [0, 1, 2, 3, 4].map(|i| -> Rc<dyn IBrush> { Rc::new(ImmutableSolidColorBrush::from_uint32(0xff00_0000 + i)) });
        for pen in [immutable, (&changing).into()] {
            let held = if pen.as_immutable_pen().is_some() { Vec::new() } else { vec![RecordedResource::Pen(pen.clone())] };
            let draw = |recorder: &mut RenderDataDrawingContext, others: usize| {
                let mut c = DrawingContext::new(recorder);
                for other in &brushes[..others] {
                    c.draw_rectangle(Some(other), None, Rect::new(0.0, 0.0, 5.0, 5.0), 0.0, 0.0, &BoxShadows::default());
                }
                c.draw_line(&pen, p1, p2);
            };
            for ends in ["new", "discarded", "the same", "changed"] {
                draw(&mut recorder, 3);
                let before = recorder.get_render_results().expect("something was drawn");
                // A pen that may change is on the compositor for as long as a recording has it.
                let mut by_hand = RenderDataStream::new();
                by_hand.draw_line(pen_get_server(Some(&pen), Some(&fixture.compositor)), pen_get_client(Some(&pen), Some(&fixture.compositor)), p1, p2);
                draw(&mut recorder, if ends == "changed" { 5 } else { 3 });
                let is_as_said = match ends {
                    "new" => matches!(recorder.get_render_results_for(None, false), RecordedDrawing::New(Some(_))),
                    "discarded" => {
                        recorder.reset();
                        true
                    }
                    "the same" => matches!(recorder.get_render_results_for(Some(&before), false), RecordedDrawing::Same),
                    _ => matches!(recorder.get_render_results_for(Some(&before), false), RecordedDrawing::Updated),
                };
                assert!(is_as_said, "{ends}");
                draw(&mut recorder, 0);
                let begins_with_it = recorder.get_render_results().expect("a line was drawn");
                assert!(begins_with_it.has_recording(&by_hand, &held), "{ends}");
                begins_with_it.dispose();
                before.dispose();
            }
        }
        fixture.commit_and_tick();
    }
    recordings();
    std::thread::spawn(recordings).join().unwrap();
}

#[test]
fn a_changed_recording_goes_to_the_render_data_the_visual_has() {
    let fixture = Fixture::new();
    let server = fixture.compositor.server().clone();
    let render_data = fixture.record(|c| c.fill_rectangle(&brush(), Rect::new(0.0, 0.0, 1.0, 1.0), 0.0)).unwrap();
    fixture.commit_and_tick();
    assert_eq!(server.object_count(), 1);
    let server_data = server.get::<ServerCompositionRenderData>(render_data.server()).expect("created by the batch");
    assert_eq!(server_data.bounds().unwrap().right, 1.0);

    // Another drawing: the render data takes it, and the server-side one receives it with the
    // next batch.
    let updated = fixture.record_for(&render_data, false, |c| {
        c.fill_rectangle(&brush(), Rect::new(0.0, 0.0, 3.0, 5.0), 0.0)
    });
    assert!(matches!(updated, RecordedDrawing::Updated));
    assert!(render_data.hit_test(Point::new(2.5, 4.5)), "hit testing follows the new recording at once");
    assert_eq!(server_data.bounds().unwrap().right, 1.0);
    fixture.commit_and_tick();
    assert_eq!(server.object_count(), 1, "no render data was created or disposed");
    assert!(!server_data.is_disposed());
    let bounds = server_data.bounds().expect("has content");
    assert_eq!((bounds.right, bounds.bottom), (3.0, 5.0));

    let log = fixture.render_interface.log().clone();
    let mut context = MockDrawingContextImpl::new(log.clone());
    server_data.render(&mut context);
    assert_eq!(log.entries(), ["DrawRectangle Red none 0, 0, 3, 5 shadows=0"]);

    // Twice before a batch: the server receives the last one.
    for width in [7.0, 9.0] {
        let updated = fixture.record_for(&render_data, false, |c| {
            c.fill_rectangle(&brush(), Rect::new(0.0, 0.0, width, 1.0), 0.0)
        });
        assert!(matches!(updated, RecordedDrawing::Updated));
    }
    fixture.commit_and_tick();
    assert_eq!(server.object_count(), 1);
    assert_eq!(server_data.bounds().unwrap().right, 9.0);

    render_data.dispose();
    fixture.commit_and_tick();
    assert_eq!(server.object_count(), 0);
}

#[test]
fn an_equal_recording_leaves_the_render_data_as_it_is() {
    let fixture = Fixture::new();
    let fill = brush();
    let render_data = fixture.record(|c| c.fill_rectangle(&fill, Rect::new(0.0, 0.0, 1.0, 1.0), 0.0)).unwrap();
    fixture.commit_and_tick();

    let same = fixture.record_for(&render_data, false, |c| c.fill_rectangle(&fill, Rect::new(0.0, 0.0, 1.0, 1.0), 0.0));
    assert!(matches!(same, RecordedDrawing::Same));
    assert!(render_data.hit_test(Point::new(0.5, 0.5)));
    let server = fixture.compositor.server().clone();
    let server_data = server.get::<ServerCompositionRenderData>(render_data.server()).unwrap();
    fixture.commit_and_tick();
    assert_eq!(server.object_count(), 1);
    assert_eq!(server_data.bounds().unwrap().right, 1.0);
}

#[test]
fn a_plain_text_is_recorded_as_the_glyph_run_of_its_line() {
    let _text = TextTestScope::new();
    let fixture = Fixture::new();
    let fill = brush();
    let properties = paragraph_properties(&run_properties(12.0), TextWrapping::NoWrap);
    // A transform that moves nothing is left out of a recording.
    for (origin, opcodes) in [
        (Point::default(), vec![RenderDataOpcode::DrawGlyphRun]),
        (
            Point::new(7.5, 3.0),
            vec![RenderDataOpcode::PushTransform, RenderDataOpcode::DrawGlyphRun, RenderDataOpcode::Pop],
        ),
    ] {
        let layout = TextLayout::shared_plain(
            &format!("at {}", origin.x),
            || -> Rc<dyn ITextSource> { unreachable!("a line in one piece needs no source") },
            &properties,
            &<dyn TextTrimming>::none(),
            f64::INFINITY,
            f64::INFINITY,
            0,
            None,
        );
        let draw = |context: &mut DrawingContext<'_>| layout.draw_with_foreground(context, origin, Some(&fill));

        let mut recorder = RenderDataDrawingContext::new(None);
        draw(&mut DrawingContext::new(&mut recorder));
        let content = recorder.get_immediate_scene_brush_content(tile_brush(), None, true).expect("something was drawn");
        assert_eq!(content.with_stream(recorded_opcodes), Some(opcodes));

        let render_data = fixture.record(draw).expect("something was drawn");
        assert!(matches!(fixture.record_for(&render_data, false, draw), RecordedDrawing::Same));
        assert!(layout.is_in_one_piece());

        // The operations and the resources of the line, which pushes a transform, draws its glyph
        // run and pops the transform.
        assert_eq!(layout.text_lines().len(), 1);
        assert!(matches!(fixture.record_for(&render_data, false, draw), RecordedDrawing::Same));
        render_data.dispose();
    }
    fixture.commit_and_tick();
}

#[test]
fn a_shared_render_data_and_an_empty_drawing_are_not_recorded_in_place() {
    let fixture = Fixture::new();
    let server = fixture.compositor.server().clone();
    let render_data = fixture.record(|c| c.fill_rectangle(&brush(), Rect::new(0.0, 0.0, 1.0, 1.0), 0.0)).unwrap();
    fixture.commit_and_tick();

    // Something else holds the render data: the recording gets its own.
    let other = fixture.record_for(&render_data, true, |c| {
        c.fill_rectangle(&brush(), Rect::new(0.0, 0.0, 2.0, 2.0), 0.0)
    });
    let RecordedDrawing::New(Some(other)) = other else { panic!("a new render data is expected") };
    assert_ne!(other.server(), render_data.server());
    fixture.commit_and_tick();
    assert_eq!(server.object_count(), 2);
    assert_eq!(server.get::<ServerCompositionRenderData>(render_data.server()).unwrap().bounds().unwrap().right, 1.0);
    assert_eq!(server.get::<ServerCompositionRenderData>(other.server()).unwrap().bounds().unwrap().right, 2.0);

    // Nothing drawn: the visual has no drawing, and the render data it had is left to it.
    let nothing = fixture.record_for(&render_data, false, |_| {});
    assert!(matches!(nothing, RecordedDrawing::New(None)));
    assert!(render_data.hit_test(Point::new(0.5, 0.5)));
}

#[test]
fn the_custom_operations_of_a_replaced_recording_are_released() {
    let fixture = Fixture::new();
    let first = TestOperation::new(Rect::new(0.0, 0.0, 10.0, 10.0));
    let second = TestOperation::new(Rect::new(0.0, 0.0, 20.0, 20.0));
    let third = TestOperation::new(Rect::new(0.0, 0.0, 30.0, 30.0));
    let custom = |operation: &std::sync::Arc<TestOperation>| -> std::sync::Arc<dyn ICustomDrawOperation> { operation.clone() };

    let render_data = fixture.record(|c| c.custom(&custom(&first))).unwrap();
    // Not sent yet: the render data releases the operation itself.
    let updated = fixture.record_for(&render_data, false, |c| c.custom(&custom(&second)));
    assert!(matches!(updated, RecordedDrawing::Updated));
    assert_eq!((first.disposed.get(), second.disposed.get()), (1, 0));

    // Sent: the server-side render data releases it when it reads the next recording.
    fixture.commit_and_tick();
    let updated = fixture.record_for(&render_data, false, |c| c.custom(&custom(&third)));
    assert!(matches!(updated, RecordedDrawing::Updated));
    assert_eq!((second.disposed.get(), third.disposed.get()), (0, 0));
    fixture.commit_and_tick();
    assert_eq!((first.disposed.get(), second.disposed.get(), third.disposed.get()), (1, 1, 0));

    render_data.dispose();
    fixture.commit_and_tick();
    assert_eq!(third.disposed.get(), 1);
}

#[test]
fn compositor_unregisters_from_the_render_loop_when_dropped() {
    let fixture = Fixture::new();
    assert_eq!(fixture.render_loop.task_count(), 1);
    let render_loop = fixture.render_loop.clone();
    drop(fixture);
    assert_eq!(render_loop.task_count(), 0);
}

// --- immediate scene brush content, effects ------------------------------------

#[test]
fn immediate_scene_brush_content_uses_the_given_rect_or_the_rounded_bounds() {
    use crate::media::{IBrush, ISceneBrushContent};

    let record = |rect: Option<Rect>, scalable: bool| {
        let mut recorder = RenderDataDrawingContext::new(None);
        {
            let mut context = DrawingContext::new(&mut recorder);
            context.fill_rectangle(&brush(), Rect::new(0.25, 0.75, 4.0, 4.0), 0.0);
        }
        recorder.get_immediate_scene_brush_content(tile_brush(), rect, scalable).expect("something was drawn")
    };

    let content = record(None, true);
    assert_eq!(content.rect(), Rect::new(0.0, 0.0, 5.0, 5.0));
    assert!(content.use_scalable_rasterization());
    assert_eq!(content.opacity(), 1.0);
    assert!(content.transform().is_none());
    assert!(content.clone().into_immutable_brush().is_some());
    assert!(content.brush().as_tile_brush().is_some());

    let content = record(Some(Rect::new(1.0, 2.0, 3.0, 4.0)), false);
    assert_eq!(content.rect(), Rect::new(1.0, 2.0, 3.0, 4.0));
    assert!(!content.use_scalable_rasterization());

    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.set_transform(Matrix::create_translation(10.0, 0.0));
    log.clear();
    let transform = Matrix::create_scale(2.0, 2.0);
    content.render(&mut context, Some(transform));
    assert_eq!(
        log.entries(),
        [
            format!("SetTransform {}", transform * Matrix::create_translation(10.0, 0.0)),
            "DrawRectangle Red none 0.25, 0.75, 4, 4 shadows=0".to_string(),
            format!("SetTransform {}", Matrix::create_translation(10.0, 0.0)),
        ]
    );
}

#[test]
fn disposing_immediate_scene_brush_content_releases_the_custom_operations() {
    use crate::media::ISceneBrushContent;

    let operation = TestOperation::new(Rect::new(0.0, 0.0, 10.0, 10.0));
    let custom: std::sync::Arc<dyn ICustomDrawOperation> = operation.clone();
    let mut recorder = RenderDataDrawingContext::new(None);
    {
        let mut context = DrawingContext::new(&mut recorder);
        context.custom(&custom);
    }
    let content = recorder.get_immediate_scene_brush_content(tile_brush(), None, true).expect("something was drawn");
    assert_eq!(content.rect(), Rect::new(0.0, 0.0, 10.0, 10.0));

    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    content.render(&mut context, None);
    assert_eq!(operation.rendered.get(), 1);
    assert_eq!(operation.disposed.get(), 0);

    content.dispose();
    assert_eq!(operation.disposed.get(), 1);
    assert!(content.with_stream(|_| ()).is_none());
    content.render(&mut context, None);
    assert_eq!(operation.rendered.get(), 1);
    content.dispose();
    assert_eq!(operation.disposed.get(), 1);
}

#[test]
fn replaying_an_effect_uses_the_effect_support_of_the_platform_context() {
    use crate::media::effects::ImmutableBlurEffect;

    let effect: std::sync::Arc<dyn crate::media::IImmutableEffect> = std::sync::Arc::new(ImmutableBlurEffect::new(4.0));
    let mut stream = RenderDataStream::new();
    stream.push_effect(Some(effect), Rect::new(0.0, 0.0, 10.0, 10.0));
    let red = brush();
    stream.draw_rectangle(b(&red), None, None, rect(1.0, 1.0, 2.0, 2.0), &BoxShadows::default());
    stream.pop();

    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.supports_effects = true;
    stream.replay(&mut context);
    assert_eq!(
        log.entries(),
        ["PushEffect 0, 0, 10, 10", "DrawRectangle Red none 1, 1, 2, 2 shadows=0", "PopEffect"]
    );

    // Without effect support the content is drawn as is.
    assert_eq!(replay(&stream), ["DrawRectangle Red none 1, 1, 2, 2 shadows=0"]);
}

#[test]
fn dispatcher_processes_jobs_again_after_a_frame() {
    let fixture = Fixture::new();
    fixture.compositor.commit();
    fixture.render_loop.tick();
    // Rendering disables dispatcher processing for the frame only.
    let ran = Rc::new(Cell::new(false));
    let r = ran.clone();
    Dispatcher::ui_thread().post_local(move || r.set(true), crate::threading::DispatcherPriority::NORMAL);
    Dispatcher::ui_thread().run_jobs(None);
    assert!(ran.get());
}
