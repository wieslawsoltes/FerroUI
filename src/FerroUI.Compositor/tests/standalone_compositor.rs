//! Standalone integration and perf-sanity tests for `ferroui-compositor`.
//!
//! Exercises the entire retained-mode visual tree, draw-list recording,
//! dirty-rect rendering, point and geometry hit-testing, 63-bit client-tag
//! ownership, keyframe & expression animations, and 1,000-item scale directly
//! through `ferroui-compositor` with ZERO dependency on `ferroui-base` or
//! `MediaContext`.

use ferroui_compositor::drawing::RenderDataDrawingContext;
use ferroui_compositor::easings::LinearEasing;
use ferroui_compositor::hit_testing::{GeometryCompositionHitTester, PointCompositionHitTester};
use ferroui_compositor::media::immutable::ImmutableSolidColorBrush;
use ferroui_compositor::media::{BoxShadows, Colors, IBrush, IntersectionResult};
use ferroui_compositor::server::{RenderSurfaces, ServerCompositionVisual};
use ferroui_compositor::{
    CompositionDrawItem, CompositionDrawListVisual, CompositionTarget, CompositionVisual, Compositor, HitFilters,
    ICompositionObjectAnimations, ItemClip, Matrix, Point, Rect, RoundedRect, Size, Vector, Vector3D,
};
use ferroui_platform_core::threading::{Dispatcher, UnitTestDispatcherScope};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use ferroui_rendering_contracts::reactive::IDisposable;
use ferroui_rendering_contracts::rendering::testing::{
    DrawingLog, ManualRenderLoop, MockPlatformRenderInterface,
};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

struct StandaloneHarness {
    _dispatcher: UnitTestDispatcherScope,
    _locator: Rc<dyn IDisposable>,
    render_loop: Arc<ManualRenderLoop>,
    log: DrawingLog,
    compositor: Rc<Compositor>,
    target: Rc<CompositionTarget>,
}

impl StandaloneHarness {
    fn new(width: i32, height: i32) -> Self {
        let dispatcher = Dispatcher::unit_test_scope();
        let (locator, render_interface) = MockPlatformRenderInterface::install();
        let log = render_interface.log().clone();
        let render_loop = ManualRenderLoop::new();
        let compositor = Compositor::standalone(render_loop.clone(), None, None);

        let surfaces: RenderSurfaces = Arc::new(Vec::new);
        let target = compositor.create_composition_target(surfaces);
        target.set_scaling(1.0);
        target.set_size(Size::new(f64::from(width), f64::from(height)));
        target.set_is_enabled(true);

        Self {
            _dispatcher: dispatcher,
            _locator: locator,
            render_loop,
            log,
            compositor,
            target,
        }
    }

    fn flush_frame(&self) {
        Dispatcher::ui_thread().run_jobs(None);
        self.compositor.commit();
        self.render_loop.tick();
        Dispatcher::ui_thread().run_jobs(None);
    }

    fn record_rect(
        &self,
        rect: Rect,
        color: ferroui_compositor::media::Color,
    ) -> Rc<ferroui_compositor::drawing::CompositionRenderData> {
        let mut ctx = RenderDataDrawingContext::new(Some(self.compositor.clone()));
        let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(color));
        ctx.draw_rectangle(Some(&brush), None, RoundedRect::from_rect(rect), &BoxShadows::default());
        ctx.get_render_results().expect("non-empty rectangle recording")
    }
}

#[test]
fn standalone_visual_tree_draw_list_and_dirty_rect_rendering() {
    let h = StandaloneHarness::new(400, 300);

    let root = h.compositor.create_container_visual();
    root.set_size(Vector::new(400.0, 300.0));

    let panel = CompositionDrawListVisual::new_with_tag(&h.compositor, 1001);
    panel.set_offset(Vector3D::new(20.0, 30.0, 0.0));
    panel.set_size(Vector::new(120.0, 80.0));
    panel.set_draw_list(Some(h.record_rect(Rect::new(0.0, 0.0, 120.0, 80.0), Colors::RED)));

    let badge = CompositionDrawListVisual::new_with_tag(&h.compositor, 1002);
    badge.set_offset(Vector3D::new(200.0, 40.0, 0.0));
    badge.set_size(Vector::new(60.0, 60.0));
    let mut ctx = RenderDataDrawingContext::new(Some(h.compositor.clone()));
    let blue: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::BLUE));
    ctx.push_opacity(0.75);
    ctx.push_clip(Rect::new(0.0, 0.0, 60.0, 60.0));
    ctx.push_transform(Matrix::create_translation(2.0, 2.0));
    ctx.draw_ellipse(Some(&blue), None, Rect::new(0.0, 0.0, 50.0, 50.0));
    ctx.pop_scope();
    ctx.pop_scope();
    ctx.pop_scope();
    badge.set_draw_list(ctx.get_render_results());

    root.children().add((*panel).clone());
    root.children().add((*badge).clone());
    h.target.set_root(Some(root));

    // Frame 1: initial draw renders both visuals.
    h.flush_frame();
    let frame1_draws = h.log.count("DrawRectangle") + h.log.count("DrawEllipse");
    assert!(frame1_draws >= 2, "expected initial frame to draw both visuals, got {frame1_draws}");

    // Frame 2: clean tick with no visual mutations does not redraw.
    h.log.clear();
    h.flush_frame();
    assert_eq!(h.log.count("DrawRectangle"), 0, "clean frame must not redraw rectangle");
    assert_eq!(h.log.count("DrawEllipse"), 0, "clean frame must not redraw ellipse");

    // Frame 3: mutating only `panel` triggers a dirty-rect redraw.
    h.log.clear();
    panel.set_offset(Vector3D::new(35.0, 30.0, 0.0));
    h.flush_frame();
    assert!(
        h.log.count("DrawRectangle") >= 1,
        "moving panel must mark its old+new bounds dirty and redraw it"
    );
}

#[test]
fn standalone_point_and_geometry_hit_testing_returns_client_tags() {
    let h = StandaloneHarness::new(400, 300);

    let root = h.compositor.create_container_visual();
    root.set_size(Vector::new(400.0, 300.0));

    let back = CompositionDrawListVisual::new_with_tag(&h.compositor, 42);
    back.set_offset(Vector3D::new(10.0, 10.0, 0.0));
    back.set_size(Vector::new(150.0, 150.0));
    back.set_draw_list(Some(h.record_rect(Rect::new(0.0, 0.0, 150.0, 150.0), Colors::GREEN)));

    let front = CompositionDrawListVisual::new_with_tag(&h.compositor, 99);
    front.set_offset(Vector3D::new(60.0, 60.0, 0.0));
    front.set_size(Vector::new(100.0, 100.0));
    front.set_draw_list(Some(h.record_rect(Rect::new(0.0, 0.0, 100.0, 100.0), Colors::YELLOW)));

    root.children().add((*back).clone());
    root.children().add((*front).clone());
    h.target.set_root(Some(root.clone()));
    h.flush_frame();

    let filters = HitFilters { visual: None, result: None, item: None };

    // Point in overlap hits `front` (99) first, then `back` (42), then untagged `root` (None).
    let hits = h
        .target
        .hit_test_targets::<PointCompositionHitTester>(&Point::new(80.0, 80.0), &root, filters)
        .expect("tree has been rendered");
    let tags: Vec<u64> = hits.iter().filter_map(|(_, t)| t.client_tag()).collect();
    assert_eq!(tags, vec![99, 42]);

    // Point only inside `back` hits tag 42 first.
    let (first, intersection) = h
        .target
        .hit_test_first_target::<PointCompositionHitTester>(&Point::new(25.0, 25.0), &root, filters);
    assert_ne!(intersection, IntersectionResult::Empty);
    assert_ne!(intersection, IntersectionResult::NotCalculated);
    assert_eq!(first.and_then(|t| t.client_tag()), Some(42));

    // Geometry hit-test using platform IGeometryImpl directly (no ferroui-base Geometry).
    let render_interface = FerroLocator::current().get_required_service::<dyn IPlatformRenderInterface>();
    let probe = render_interface.create_rectangle_geometry(Rect::new(70.0, 70.0, 10.0, 10.0));
    let geom_hits = h
        .target
        .hit_test_targets::<GeometryCompositionHitTester>(&Some(probe), &root, filters)
        .expect("geometry hit test");
    let geom_tags: Vec<u64> = geom_hits.iter().filter_map(|(_, t)| t.client_tag()).collect();
    assert_eq!(geom_tags, vec![99, 42]);
}

#[test]
fn standalone_keyframe_and_expression_animations_run_without_media_context() {
    let h = StandaloneHarness::new(200, 200);

    let root = h.compositor.create_container_visual();
    root.set_size(Vector::new(200.0, 200.0));

    let driver = h.compositor.create_solid_color_visual();
    driver.set_size(Vector::new(40.0, 40.0));
    driver.set_opacity(0.0);

    let follower = h.compositor.create_solid_color_visual();
    follower.set_size(Vector::new(40.0, 40.0));
    follower.set_opacity(0.0);

    root.children().add((*driver).clone());
    root.children().add((*follower).clone());
    h.target.set_root(Some(root));

    let kf = h.compositor.create_scalar_key_frame_animation();
    kf.insert_key_frame_with_easing(0.0, 0.0, Rc::new(LinearEasing::new()));
    kf.insert_key_frame_with_easing(1.0, 1.0, Rc::new(LinearEasing::new()));
    kf.set_duration(Duration::from_millis(40));
    driver.start_animation("Opacity", &*kf);

    let expr = h.compositor.create_expression_animation_with("src.Opacity * 0.5");
    expr.set_reference_parameter("src", (*driver).clone());
    follower.start_animation("Opacity", &*expr);

    h.flush_frame();
    let started = h.compositor.server().server_now();
    while h.compositor.server().server_now() < started + Duration::from_millis(120) {
        h.render_loop.tick();
    }

    let driver_server = h
        .compositor
        .server()
        .get::<ServerCompositionVisual>(driver.server())
        .expect("driver server visual");
    let follower_server = h
        .compositor
        .server()
        .get::<ServerCompositionVisual>(follower.server())
        .expect("follower server visual");

    assert!((driver_server.opacity() - 1.0).abs() < 1e-4, "driver opacity={}", driver_server.opacity());
    assert!(
        (follower_server.opacity() - 0.5).abs() < 1e-4,
        "follower opacity={}",
        follower_server.opacity()
    );
}

#[test]
fn standalone_thousand_draw_items_render_and_hit_test_sanity() {
    const ITEM_COUNT: usize = 1000;
    let h = StandaloneHarness::new(1000, 1000);

    let holder = CompositionDrawListVisual::new_standalone(&h.compositor);
    holder.set_size(Vector::new(1000.0, 1000.0));

    let shared_data = h.record_rect(Rect::new(0.0, 0.0, 18.0, 18.0), Colors::CORNFLOWER_BLUE);
    let mut items = Vec::with_capacity(ITEM_COUNT);
    for i in 0..ITEM_COUNT {
        let col = (i % 50) as f64;
        let row = (i / 50) as f64;
        let clip = if i % 100 == 0 {
            Some(ItemClip { size: (18.0, 18.0), corners: Default::default() })
        } else {
            None
        };
        items.push(CompositionDrawItem::new_with_tag(
            (i as u64) + 1,
            Some(shared_data.clone()),
            (col * 20.0, row * 20.0),
            clip,
        ));
    }
    holder.set_draw_items(items, Vec::new());

    let root: Rc<CompositionVisual> = (*holder).clone();
    h.target.set_root(Some(root.clone()));
    h.flush_frame();

    assert_eq!(h.log.count("DrawRectangle"), ITEM_COUNT);

    let filters = HitFilters { visual: None, result: None, item: None };
    for &idx in &[0usize, 500, 999] {
        let col = (idx % 50) as f64;
        let row = (idx / 50) as f64;
        let pt = Point::new(col * 20.0 + 9.0, row * 20.0 + 9.0);
        let (hit, intersection) = h
            .target
            .hit_test_first_target::<PointCompositionHitTester>(&pt, &root, filters);
        assert_ne!(intersection, IntersectionResult::Empty, "item {idx} should be hit");
        assert_ne!(intersection, IntersectionResult::NotCalculated, "item {idx} should be hit");
        assert_eq!(hit.and_then(|t| t.client_tag()), Some((idx as u64) + 1));
    }
}
