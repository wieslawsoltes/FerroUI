//! Port of `CompositionBrushTests.cs`, and tests of this port for the
//! composition brushes (marked as such).

use super::*;
use crate::media::{Color, Colors, GradientSpreadMethod, IBrush, IGradientStop};
use crate::drawing::brush_get_server_resource;
use crate::server::ServerCompositionGradientStop;
use crate::test_compositor::TestCompositor;
use crate::transport::BatchResource;
use crate::{Compositor, ICompositionObjectAnimations};
use ferroui_rendering_contracts::rendering::testing::ManualRenderLoop;
use std::any::Any;
use std::rc::Rc;
use std::time::Duration;

struct TestMutableGradientStop {
    color: Color,
    offset: f64,
}

impl IGradientStop for TestMutableGradientStop {
    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }

    fn offset(&self) -> f64 {
        self.offset
    }

    fn color(&self) -> Color {
        self.color
    }
}

#[test]
fn replacing_the_gradient_stop_list_after_a_commit_should_reach_the_server() {
    let services = TestCompositor::new();
    let compositor = &services.compositor;

    let brush = compositor.create_linear_gradient_brush();
    brush.gradient_stops().add(compositor.create_gradient_stop_with(0.0, Colors::RED));
    services.run_jobs();

    let server = services.server::<ServerCompositionLinearGradientBrush>(brush.server());
    assert_eq!(server.gradient_stops().len(), 1);

    brush.set_gradient_stops(vec![
        compositor.create_gradient_stop_with(0.0, Colors::RED) as Rc<dyn IGradientStop>,
        compositor.create_gradient_stop_with(1.0, Colors::BLUE),
    ]);
    services.run_jobs();

    assert_eq!(2, server.gradient_stops().len());
}

#[test]
fn changing_spread_method_after_a_commit_should_reach_the_server() {
    let services = TestCompositor::new();
    let compositor = &services.compositor;

    let brush = compositor.create_linear_gradient_brush();
    brush.gradient_stops().add(compositor.create_gradient_stop_with(0.0, Colors::RED));
    services.run_jobs();

    let server = services.server::<ServerCompositionLinearGradientBrush>(brush.server());
    assert_eq!(GradientSpreadMethod::Pad, server.spread_method());

    brush.set_spread_method(GradientSpreadMethod::Repeat);
    services.run_jobs();

    assert_eq!(GradientSpreadMethod::Repeat, server.spread_method());
}

#[test]
fn mutable_gradient_stops_should_be_snapshotted_for_the_server() {
    let services = TestCompositor::new();
    let compositor = &services.compositor;

    let mutable_stop: Rc<dyn IGradientStop> = Rc::new(TestMutableGradientStop {
        color: Colors::RED,
        offset: 0.0,
    });
    let brush = compositor.create_linear_gradient_brush();
    brush.gradient_stops().add(mutable_stop.clone());
    services.run_jobs();

    // The render thread reads the server list at replay time, so a mutable
    // UI-thread stop must not cross the batch by reference.
    let server = services.server::<ServerCompositionLinearGradientBrush>(brush.server());
    let stops = server.gradient_stops();
    assert_eq!(stops.len(), 1);
    let server_stop = &stops[0];
    assert!(!std::ptr::addr_eq(Rc::as_ptr(&mutable_stop), Rc::as_ptr(server_stop)));
    assert_eq!(Colors::RED, server_stop.color());
    assert_eq!(0.0, server_stop.offset());
}

#[test]
fn using_a_composition_brush_with_a_foreign_compositor_should_throw() {
    let services = TestCompositor::new();

    let brush = services.compositor.create_solid_color_brush_with(Colors::RED);

    let foreign = Compositor::standalone(ManualRenderLoop::new(), None, None);

    // A composition brush's server object belongs to its own compositor's
    // render loop; handing it to another compositor's stream would let two
    // render threads race over one resource.
    let as_brush = brush.as_brush();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        brush_get_server_resource(Some(&as_brush), Some(&foreign))
    }));
    assert!(result.is_err());

    // A transient context without a compositor keeps the client brush and
    // draws its static values, so no affinity applies there.
    match brush_get_server_resource(Some(&as_brush), None) {
        Some(BatchResource::Value(value)) => assert!(std::ptr::addr_eq(Rc::as_ptr(&value), Rc::as_ptr(&as_brush))),
        _ => panic!("the brush itself is expected"),
    }
}

// --- tests of this port ---------------------------------------------------------

/// Not from upstream: the properties of a composition brush reach its
/// server object, which is the brush drawn on its own compositor.
#[test]
fn composition_brush_properties_reach_the_server() {
    let services = TestCompositor::new();
    let compositor = &services.compositor;

    let solid = compositor.create_solid_color_brush_with(Colors::GREEN);
    solid.set_opacity(0.5);
    let radial = compositor.create_radial_gradient_brush();
    services.run_jobs();

    let server = services.server::<ServerCompositionSolidColorBrush>(solid.server());
    let server_brush: &dyn IBrush = &*server;
    assert_eq!(server_brush.as_solid_color_brush().map(|b| b.color()), Some(Colors::GREEN));
    assert_eq!(server_brush.opacity(), 0.5);
    assert_eq!(solid.as_brush().as_solid_color_brush().map(|b| b.color()), Some(Colors::GREEN));
    match brush_get_server_resource(Some(&solid.as_brush()), Some(compositor)) {
        Some(BatchResource::Server(id)) => assert_eq!(id, solid.server()),
        _ => panic!("the server object of the brush is expected"),
    }

    // The defaults of the schema.
    let radial_server = services.server::<ServerCompositionRadialGradientBrush>(radial.server());
    assert_eq!(radial_server.props().radius_x(), crate::RelativeScalar::MIDDLE);
    assert_eq!(radial.radius(), 0.5);
    assert_eq!(radial_server.brush_props().opacity(), 1.0);
}

/// Not from upstream: a composition gradient stop stays live on the server
/// and animates individually; the brush observes it.
#[test]
fn composition_gradient_stops_stay_live_and_animate() {
    let services = TestCompositor::new();
    let compositor = &services.compositor;

    let stop = compositor.create_gradient_stop_with(1.5, Colors::RED);
    // The offset is clamped.
    assert_eq!(stop.offset(), 1.0);
    let brush = compositor.create_conic_gradient_brush();
    brush.gradient_stops().add(stop.clone());
    services.run_jobs();

    let server_stop = services.server::<ServerCompositionGradientStop>(stop.server());
    let server = services.server::<ServerCompositionConicGradientBrush>(brush.server());
    let stops = server.gradient_stops();
    assert!(std::ptr::addr_eq(Rc::as_ptr(&stops[0]), Rc::as_ptr(&server_stop)));

    stop.set_color(Colors::BLUE);
    services.run_jobs();
    assert_eq!(server.gradient_stops()[0].color(), Colors::BLUE);

    // An animation of the offset runs on the server clock.
    let animation = compositor.create_double_key_frame_animation();
    animation.insert_key_frame(1.0, 0.25);
    animation.set_duration(Duration::from_millis(50));
    stop.start_animation("Offset", &*animation);
    services.run_jobs();
    let started = compositor.server().server_now();
    while compositor.server().server_now() < started + Duration::from_millis(150) {
        services.render_loop.tick();
    }
    assert_eq!(server_stop.offset(), 0.25);
    assert!(services.animated(stop.server()).server_object().animations().is_some());

    // The brush animates its own properties too.
    assert!(brush.get_composition_property("Opacity").is_some());
    assert!(brush.get_composition_property("Angle").is_some());
    assert!(brush.get_composition_property("Nope").is_none());
}

#[test]
fn xaml_effect_brush_falls_back_to_fallback_color_when_temporary_layer_is_corrupted() {
    use crate::brushes::{ServerCompositionEffectBrush, ServerXamlCompositionBrush};
    use crate::effects::ColorMatrixEffect;
    use crate::media::imaging::{BitmapBlendingMode, BitmapEncoderOptions};
    use crate::media::{BoxShadows, Color, ColorMatrix, ColorMatrixAlphaMode, IBrush, IPen, RenderOptions, TextOptions};
    use crate::platform::{
        IBitmapImpl, IDrawingContextImpl, IDrawingContextImplWithLayerEffects, IDrawingContextLayerImpl,
        IGeometryImpl, IGlyphRunImpl, IPlatformRenderInterfaceRegion, MultiplyLayerFactors,
    };
    use crate::{Matrix, PixelSize, Point, Rect, RoundedRect, Vector};
    use std::any::{Any, TypeId};
    use std::cell::RefCell;

    struct CorruptedLayer;
    impl IBitmapImpl for CorruptedLayer {
        fn dpi(&self) -> Vector { Vector::new(96.0, 96.0) }
        fn pixel_size(&self) -> PixelSize { PixelSize::new(32, 32) }
        fn version(&self) -> i32 { 1 }
        fn save(&self, _: &mut dyn std::io::Write, _: &BitmapEncoderOptions) -> std::io::Result<()> { Ok(()) }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn Any { self }
    }
    impl IDrawingContextLayerImpl for CorruptedLayer {
        fn blit(&self, _: &mut dyn IDrawingContextImpl) {}
        fn can_blit(&self) -> bool { false }
        fn is_corrupted(&self) -> bool { true }
        fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
            Box::new(RecordingCanvas::default())
        }
        fn create_shared_snapshot(&self) -> std::sync::Arc<dyn IBitmapImpl + Send + Sync> {
            std::sync::Arc::new(CorruptedLayer)
        }
    }

    #[derive(Default)]
    struct RecordingCanvas {
        transform: Matrix,
        drawn_colors: Rc<RefCell<Vec<Color>>>,
        bitmap_blits: Rc<RefCell<usize>>,
    }
    impl IDrawingContextImplWithLayerEffects for RecordingCanvas {
        fn push_blend_layer(&mut self, _: Rect, _: BitmapBlendingMode) {}
        fn pop_blend_layer(&mut self) {}
        fn push_color_matrix_layer(&mut self, _: Rect, _: &ColorMatrix, _: ColorMatrixAlphaMode) {}
        fn pop_color_matrix_layer(&mut self) {}
        fn push_multiply_layer(&mut self, _: Rect, _: &MultiplyLayerFactors) {}
        fn pop_multiply_layer(&mut self) {}
    }
    impl IDrawingContextImpl for RecordingCanvas {
        fn transform(&self) -> Matrix { self.transform }
        fn set_transform(&mut self, m: Matrix) { self.transform = m; }
        fn clear(&mut self, _: Color) {}
        fn draw_color(&mut self, _: Color, _: BitmapBlendingMode) {}
        fn draw_bitmap(&mut self, _: &dyn IBitmapImpl, _: f64, _: Rect, _: Rect) {
            *self.bitmap_blits.borrow_mut() += 1;
        }
        fn draw_bitmap_with_mask(&mut self, _: &dyn IBitmapImpl, _: &dyn IBrush, _: Rect, _: Rect) {}
        fn draw_line(&mut self, _: Option<&dyn IPen>, _: Point, _: Point) {}
        fn draw_geometry(&mut self, _: Option<&dyn IBrush>, _: Option<&dyn IPen>, _: &dyn IGeometryImpl) {}
        fn draw_rectangle(&mut self, brush: Option<&dyn IBrush>, _: Option<&dyn IPen>, _: RoundedRect, _: &BoxShadows) {
            if let Some(solid) = brush.and_then(|b| b.as_solid_color_brush()) {
                self.drawn_colors.borrow_mut().push(solid.color());
            }
        }
        fn draw_region(&mut self, _: Option<&dyn IBrush>, _: Option<&dyn IPen>, _: &dyn IPlatformRenderInterfaceRegion) {}
        fn draw_ellipse(&mut self, _: Option<&dyn IBrush>, _: Option<&dyn IPen>, _: Rect) {}
        fn draw_glyph_run(&mut self, _: Option<&dyn IBrush>, _: &dyn IGlyphRunImpl) {}
        fn create_layer(&mut self, _: PixelSize) -> Rc<dyn IDrawingContextLayerImpl> {
            Rc::new(CorruptedLayer)
        }
        fn push_clip(&mut self, _: Rect) {}
        fn push_clip_rounded(&mut self, _: RoundedRect) {}
        fn push_clip_region(&mut self, _: &dyn IPlatformRenderInterfaceRegion) {}
        fn pop_clip(&mut self) {}
        fn push_opacity(&mut self, _: f64, _: Option<Rect>) {}
        fn pop_opacity(&mut self) {}
        fn push_opacity_mask(&mut self, _: &dyn IBrush, _: Rect) {}
        fn pop_opacity_mask(&mut self) {}
        fn push_geometry_clip(&mut self, _: &dyn IGeometryImpl) {}
        fn pop_geometry_clip(&mut self) {}
        fn push_layer(&mut self, _: Rect) {}
        fn pop_layer(&mut self) {}
        fn push_render_options(&mut self, _: RenderOptions) {}
        fn pop_render_options(&mut self) {}
        fn push_text_options(&mut self, _: TextOptions) {}
        fn pop_text_options(&mut self) {}
        fn get_feature(&mut self, _: TypeId) -> Option<Rc<dyn Any>> { None }
        fn prefers_bounded_effect_targets(&self) -> bool { true }
        fn as_drawing_context_impl_with_layer_effects(&mut self) -> Option<&mut dyn IDrawingContextImplWithLayerEffects> { Some(self) }
        fn dispose(&mut self) {}
        fn as_any_mut(&mut self) -> &mut dyn Any { self }
    }

    let services = TestCompositor::new();
    let compositor = &services.compositor;
    let backdrop = compositor.create_backdrop_brush();
    let mut matrix = ColorMatrix::IDENTITY;
    matrix.rows[3][3] = 0.5;
    let effect = ColorMatrixEffect {
        name: String::new(),
        color_matrix: matrix,
        alpha_mode: ColorMatrixAlphaMode::Premultiplied,
        clamp_output: false,
        source: Some(crate::effects::CompositionEffectSourceParameter::new("Backdrop").into()),
    };
    let effect_brush = compositor.create_effect_factory(effect).create_brush();
    effect_brush.set_source_parameter("Backdrop", Some((*backdrop).clone()));
    services.run_jobs();
    let server_effect = services.server::<ServerCompositionEffectBrush>(effect_brush.server());

    let fallback = Color::from_rgb(0xF9, 0xF9, 0xF9);
    let server_xaml = ServerXamlCompositionBrush::new(compositor.server());
    server_xaml.set_for_test(Some(server_effect), fallback);

    let mut canvas = RecordingCanvas { transform: Matrix::IDENTITY, ..Default::default() };
    server_xaml.paint(&mut canvas, Rect::new(0.0, 0.0, 12.0, 200.0));
    assert_eq!(*canvas.bitmap_blits.borrow(), 0, "corrupted layer must not blit transparent bitmap");
    assert_eq!(
        *canvas.drawn_colors.borrow(),
        vec![fallback],
        "corrupted bounded effect layer must fall back to XamlCompositionBrush fallback color"
    );
}
