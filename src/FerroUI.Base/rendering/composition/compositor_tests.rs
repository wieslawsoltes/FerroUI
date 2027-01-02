//! The compositor test fixture (the reference `CompositorTestsBase` /
//! `CompositorTestServices`) and the compositor tests that need no
//! controls: invalidation, clipping, lifetime, hit testing, child
//! synchronization, target rendering and readback.
//!
//! The reference tests build their trees from `Canvas`, `Border` and
//! `Decorator`. Those live in the controls crate, so here a visual that
//! fills its bounds stands in for `Border` and bounds are assigned directly
//! instead of being produced by layout.

use super::hit_testing::{CompositionHitTestAabbTree, PointCompositionHitTester};
use super::server::{ServerCompositionTarget, ServerCompositionVisual};
use super::{
    CompositingRenderer, CompositionDrawItemVisualExt, Compositor, ElementComposition, ICompositionTargetDebugEvents,
    ScopedItem, NO_SCOPE,
};
use crate::layout::ILayoutRoot;
use crate::media::{
    Brushes, Colors, DrawingBrush, DrawingContext, Geometry, GeometryDrawing, IBrush, MediaContext, RectangleGeometry,
    Stretch, VisualBrush,
};
use crate::platform::LtrbRect;
use crate::rendering::testing::{ManualRenderLoop, MockPlatformRenderInterface};
use crate::rendering::{IHitTester, IPresentationSource, IRenderer};
use crate::threading::Dispatcher;
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

mod child_list_tests;
mod clip_shapes_tests;
mod kept_surfaces_tests;
mod left_out_tests;
mod moved_pixels_tests;
#[cfg(feature = "language-binding")]
mod painted_brushes_tests;
#[cfg(feature = "language-binding")]
mod unused_media_tests;
#[path = "full_frame_render_tests.rs"]
mod full_frame_render_tests;

/// A visual that fills its bounds with its background, like a border.
#[repr(C)]
pub(crate) struct TestBorder {
    base: Visual,
    background: RefCell<Option<Rc<dyn IBrush>>>,
    custom_hit_test: Cell<Option<bool>>,
    /// Whether it has a composition visual of its own whatever it draws.
    layer: Cell<bool>,
    /// How far past its bounds it draws, on every side.
    overdraw: Cell<f64>,
    /// The corners it clips with when it clips to its bounds.
    radius: Cell<Option<CornerRadius>>,
}

ferro_class!(TestBorder: Visual);
ferro_impl_classes!(TestBorder: FerroObjectImpl, StyledElementImpl);

#[crate::ferro_override]
impl VisualImpl for TestBorder {
    fn render(this: &Self, context: &mut DrawingContext) {
        let background = this.background.borrow().clone();
        if let Some(background) = background {
            let size = this.bounds().size();
            let over = this.overdraw.get();
            let rect = Rect::new(0.0 - over, 0.0 - over, size.width + 2.0 * over, size.height + 2.0 * over);
            context.fill_rectangle(&background, rect, 0.0);
        }
    }

    fn custom_hit_test(this: &Self, _point: Point) -> Option<bool> {
        this.custom_hit_test.get()
    }

    fn clip_to_bounds_radius(this: &Self) -> Option<CornerRadius> {
        this.radius.get()
    }

    fn requires_composition_visual(this: &Self) -> bool {
        this.layer.get()
    }
}

impl TestBorder {
    pub(crate) fn new() -> Ref<Self> {
        instantiate(Self {
            base: Visual::construct(),
            background: RefCell::new(None),
            custom_hit_test: Cell::new(None),
            layer: Cell::new(false),
            overdraw: Cell::new(0.0),
            radius: Cell::new(None),
        })
    }

    /// A border with a background at the given bounds. What it draws is shown by the
    /// composition visual of the nearest visual above it that has one (section 9.42).
    pub(crate) fn filled(x: f64, y: f64, width: f64, height: f64) -> Ref<Self> {
        let border = Self::new();
        border.set_background(Some(Brushes::red()));
        border.set_bounds(Rect::new(x, y, width, height));
        border
    }

    /// A border with a background at the given bounds that has a composition visual of its
    /// own, as a visual that sets something the compositor applies.
    pub(crate) fn layer(x: f64, y: f64, width: f64, height: f64) -> Ref<Self> {
        let border = Self::filled(x, y, width, height);
        border.layer.set(true);
        border
    }

    pub(crate) fn set_background(&self, value: Option<Rc<dyn IBrush>>) {
        *self.background.borrow_mut() = value;
        self.invalidate_visual();
    }

    fn add<T: ObjectType + Upcast<Visual>>(&self, child: &Ref<T>) {
        self.visual_children().add(child.clone().upcast());
        // Panels report child changes through their logical children.
        self.invalidate_visual();
        if let Some(source) = self.presentation_source() {
            source.renderer().recalculate_children(self);
        }
    }

    fn remove<T: ObjectType + Upcast<Visual>>(&self, child: &Ref<T>) {
        self.visual_children().remove(&child.clone().upcast());
        if let Some(source) = self.presentation_source() {
            source.renderer().recalculate_children(self);
        }
    }
}

struct TestSource {
    root: Ref<Visual>,
    renderer: RefCell<Option<Rc<CompositingRenderer>>>,
    client_size: Cell<Size>,
    scaling: Cell<f64>,
}

impl IPresentationSource for TestSource {
    fn root_visual(&self) -> Option<Ref<Visual>> {
        Some(self.root.clone())
    }
    fn render_scaling(&self) -> f64 {
        self.scaling.get()
    }
    fn renderer(&self) -> Rc<dyn IRenderer> {
        self.renderer.borrow().clone().expect("the renderer is created with the source")
    }
    fn layout_root(&self) -> Rc<dyn ILayoutRoot> {
        unimplemented!("not used by these tests")
    }
    fn hit_tester(&self) -> Rc<dyn IHitTester> {
        self.renderer.borrow().clone().expect("the renderer is created with the source")
    }
    fn input_root(&self) -> Rc<dyn crate::input::IInputRoot> {
        unimplemented!("not used by these tests")
    }
    fn client_size(&self) -> Size {
        self.client_size.get()
    }
}

#[derive(Default)]
struct DebugEvents {
    rects: RefCell<Vec<Rect>>,
    rendered_visuals: Cell<i32>,
    visited_visuals: Cell<i32>,
}

// SAFETY: the tests create and use the receiver on one thread; the impls
// only satisfy the thread-safety bound of the contract.
unsafe impl Send for DebugEvents {}
unsafe impl Sync for DebugEvents {}

impl DebugEvents {
    fn reset(&self) {
        self.rects.borrow_mut().clear();
        self.rendered_visuals.set(0);
        self.visited_visuals.set(0);
    }
}

impl ICompositionTargetDebugEvents for DebugEvents {
    fn rendered_visuals(&self) -> i32 {
        self.rendered_visuals.get()
    }
    fn set_rendered_visuals(&self, value: i32) {
        self.rendered_visuals.set(value);
    }
    fn visited_visuals(&self) -> i32 {
        self.visited_visuals.get()
    }
    fn set_visited_visuals(&self, value: i32) {
        self.visited_visuals.set(value);
    }
    fn rect_invalidated(&self, rc: LtrbRect) {
        self.rects.borrow_mut().push(rc.to_rect());
    }
}

/// The reference `CompositorCanvas`: a compositor, a renderer over a root
/// visual, and a canvas-like visual as the only child of the root.
struct CompositorCanvas {
    // Declared first: dropped before the scopes below.
    canvas: Ref<TestBorder>,
    root: Ref<TestBorder>,
    renderer: Rc<CompositingRenderer>,
    source: Rc<TestSource>,
    compositor: Rc<Compositor>,
    events: std::sync::Arc<DebugEvents>,
    render_loop: Arc<ManualRenderLoop>,
    render_interface: Rc<MockPlatformRenderInterface>,
    locator_scope: Rc<dyn crate::reactive::IDisposable>,
    _dispatcher_scope: crate::threading::UnitTestDispatcherScope,
}

impl CompositorCanvas {
    fn new() -> CompositorCanvas {
        Self::with_size(Size::new(1000.0, 1000.0))
    }

    fn with_size(size: Size) -> CompositorCanvas {
        Self::with_size_and_setup(size, |_| {})
    }

    /// A canvas whose render interface `setup` configures before the first
    /// frame (a backend context factory).
    fn with_size_and_setup(size: Size, setup: impl FnOnce(&MockPlatformRenderInterface)) -> CompositorCanvas {
        Self::with_options(size, None, setup)
    }

    /// A canvas whose compositor has `options`.
    fn with_options(
        size: Size,
        options: Option<crate::rendering::composition::CompositionOptions>,
        setup: impl FnOnce(&MockPlatformRenderInterface),
    ) -> CompositorCanvas {
        let services = Self::build(size, options, setup, true);
        services.run_jobs();
        services.events.reset();
        services
    }

    /// A canvas whose renderer was not started: the tree of a window that is not shown yet.
    fn before_the_first_frame(size: Size) -> CompositorCanvas {
        Self::build(size, None, |_| {}, false)
    }

    fn build(
        size: Size,
        options: Option<crate::rendering::composition::CompositionOptions>,
        setup: impl FnOnce(&MockPlatformRenderInterface),
        is_started: bool,
    ) -> CompositorCanvas {
        let dispatcher_scope = Dispatcher::unit_test_scope();
        let (locator_scope, render_interface) = MockPlatformRenderInterface::install();
        setup(render_interface.as_ref());
        let render_loop = ManualRenderLoop::new();
        let compositor = Compositor::with_scheduler(
            render_loop.clone(),
            None,
            true,
            &MediaContext::instance().scheduler(),
            Dispatcher::ui_thread(),
            options,
            None,
        );

        let root = TestBorder::new();
        root.set_bounds(Rect::from_size(size));
        let source = Rc::new(TestSource {
            root: root.clone().upcast(),
            renderer: RefCell::new(None),
            client_size: Cell::new(size),
            scaling: Cell::new(1.0),
        });
        let as_source: Rc<dyn IPresentationSource> = source.clone();
        let weak: Weak<dyn IPresentationSource> = Rc::downgrade(&as_source);
        let renderer = CompositingRenderer::with_weak_root(weak, &compositor, std::sync::Arc::new(Vec::new));
        *source.renderer.borrow_mut() = Some(renderer.clone());

        root.set_presentation_source_for_root_visual(Some(as_source));
        renderer.set_root(Some(root.clone().upcast()));
        if is_started {
            renderer.start();
        }

        let events = std::sync::Arc::new(DebugEvents::default());
        renderer.composition_target().set_debug_events(Some(events.clone()));

        let canvas = TestBorder::new();
        canvas.set_bounds(Rect::from_size(size));
        let services = CompositorCanvas {
            canvas: canvas.clone(),
            root,
            renderer,
            source,
            compositor,
            events,
            render_loop,
            render_interface,
            locator_scope,
            _dispatcher_scope: dispatcher_scope,
        };
        services.root.add(&canvas);
        services
    }

    fn run_jobs(&self) {
        Dispatcher::ui_thread().run_jobs(None);
        self.render_loop.tick();
        Dispatcher::ui_thread().run_jobs(None);
    }

    fn assert_rects(&self, rects: &[Rect]) {
        self.run_jobs();
        let distinct = |rects: &[Rect]| {
            let mut texts: Vec<String> = rects.iter().map(|r| r.to_string()).collect();
            texts.sort();
            texts.dedup();
            texts
        };
        assert_eq!(distinct(rects), distinct(&self.events.rects.borrow()));
        self.events.rects.borrow_mut().clear();
    }

    fn assert_rendered_visuals(&self, visited_visuals: i32, render_visuals: i32) {
        self.run_jobs();
        assert_eq!(visited_visuals, self.events.visited_visuals.get());
        assert_eq!(render_visuals, self.events.rendered_visuals.get());
        self.events.rects.borrow_mut().clear();
    }

    fn assert_hit_test(&self, x: f64, y: f64, filter: Option<&dyn Fn(&Visual) -> bool>, expected: &[&Ref<TestBorder>]) {
        self.run_jobs();
        let tested = self.renderer.hit_test(Point::new(x, y), &self.root, filter);
        let expected: Vec<Ref<Visual>> = expected.iter().map(|v| (*v).clone().upcast()).collect();
        assert_eq!(expected, tested);
    }

    fn assert_hit_test_first(&self, x: f64, y: f64, filter: Option<&dyn Fn(&Visual) -> bool>, expected: Option<&Ref<TestBorder>>) {
        self.run_jobs();
        let tested = self.renderer.hit_test_first(Point::new(x, y), &self.root, filter);
        assert_eq!(expected.map(|v| v.clone().upcast::<Visual>()), tested);
    }

    /// The server side of the composition visual of `visual`. A visual that had none gets it
    /// by the question (section 9.41), and the batch that carries it is sent first.
    fn server_visual(&self, visual: &Visual) -> Rc<ServerCompositionVisual> {
        let id = visual.composition_visual().expect("the visual is attached").server();
        if self.compositor.server().get::<ServerCompositionVisual>(id).is_none() {
            self.run_jobs();
        }
        self.compositor.server().get::<ServerCompositionVisual>(id).expect("the server visual exists")
    }
}

impl Drop for CompositorCanvas {
    fn drop(&mut self) {
        self.renderer.stop();
        self.root.set_presentation_source_for_root_visual(None);
        self.renderer.dispose();
        *self.source.renderer.borrow_mut() = None;
        self.locator_scope.dispose();
    }
}

#[test]
fn counted_render_suppression_updates_composition_without_changing_authored_visibility() {
    let scene = CompositorCanvas::new();
    let child = TestBorder::filled(10.0, 10.0, 40.0, 30.0);
    child.set_opacity(0.4);
    scene.canvas.add(&child);
    scene.run_jobs();
    assert!(scene.server_visual(&child).visible());
    child.add_render_suppression_request();
    child.add_render_suppression_request();
    scene.run_jobs();
    assert!(!scene.server_visual(&child).visible());
    assert!(child.is_visible());
    assert_eq!(child.opacity(), 0.4);
    assert_eq!(child.bounds(), Rect::new(10.0, 10.0, 40.0, 30.0));
    child.remove_render_suppression_request();
    scene.run_jobs();
    assert!(!scene.server_visual(&child).visible());
    child.add_composition_hide_request();
    child.remove_render_suppression_request();
    scene.run_jobs();
    assert!(!child.is_render_suppressed());
    assert!(!scene.server_visual(&child).visible(), "another composition owner still hides it");
    child.remove_composition_hide_request();
    scene.run_jobs();
    assert!(scene.server_visual(&child).visible());
}

// --- CompositorInvalidationTests ---------------------------------------------------

#[test]
fn control_should_invalidate_own_rect_when_added() {
    let s = CompositorCanvas::new();
    let control = TestBorder::filled(30.0, 50.0, 20.0, 10.0);
    s.canvas.add(&control);
    s.assert_rects(&[Rect::new(30.0, 50.0, 20.0, 10.0)]);
}

#[test]
fn control_should_invalidate_own_rect_when_removed() {
    let s = CompositorCanvas::new();
    let control = TestBorder::filled(30.0, 50.0, 20.0, 10.0);
    s.canvas.add(&control);
    s.run_jobs();
    s.events.rects.borrow_mut().clear();
    s.canvas.remove(&control);
    s.assert_rects(&[Rect::new(30.0, 50.0, 20.0, 10.0)]);
}

#[test]
fn sibling_controls_should_invalidate_union_rect_when_removed() {
    let s = CompositorCanvas::new();
    let control = TestBorder::layer(30.0, 10.0, 20.0, 10.0);
    let control2 = TestBorder::layer(30.0, 50.0, 20.0, 10.0);
    control2.set_background(Some(Brushes::blue()));
    s.canvas.add(&control);
    s.canvas.add(&control2);
    s.run_jobs();
    s.events.rects.borrow_mut().clear();
    s.canvas.remove(&control);
    s.canvas.remove(&control2);
    s.assert_rects(&[Rect::new(30.0, 10.0, 20.0, 50.0)]);
}

#[test]
fn control_should_invalidate_both_own_rects_when_moved() {
    let s = CompositorCanvas::new();
    let control = TestBorder::filled(30.0, 50.0, 20.0, 10.0);
    s.canvas.add(&control);
    s.run_jobs();
    s.events.rects.borrow_mut().clear();
    control.set_bounds(Rect::new(55.0, 50.0, 20.0, 10.0));
    s.assert_rects(&[Rect::new(30.0, 50.0, 20.0, 10.0), Rect::new(55.0, 50.0, 20.0, 10.0)]);
}

/// A decorator with a padding of 10 around a 20x10 border.
fn decorator_with_child() -> (Ref<TestBorder>, Ref<TestBorder>) {
    let control = TestBorder::new();
    control.set_bounds(Rect::new(30.0, 50.0, 40.0, 30.0));
    let child = TestBorder::filled(10.0, 10.0, 20.0, 10.0);
    control.add(&child);
    (control, child)
}

/// The decorator of [`decorator_with_child`] around a border that has a composition visual
/// of its own.
fn decorator_with_layer() -> (Ref<TestBorder>, Ref<TestBorder>) {
    let control = TestBorder::new();
    control.set_bounds(Rect::new(30.0, 50.0, 40.0, 30.0));
    let child = TestBorder::layer(10.0, 10.0, 20.0, 10.0);
    control.add(&child);
    (control, child)
}

/// What is set on a composition visual asked for after a pass stays: the visual was
/// synchronized when it was created, and the next pass has nothing of it to forward
/// (section 9.41).
#[test]
fn an_offset_set_on_a_composition_visual_asked_for_after_a_pass_survives_the_next_pass() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    assert!(!control.has_composition_visual());

    let control_visual: Rc<super::CompositionVisual> = (*control.composition_visual().expect("in a tree")).clone();
    assert_eq!(Vector3D::new(30.0, 50.0, 0.0), control_visual.offset());
    control_visual.set_offset(Vector3D::new(-210.0, 50.0, 0.0));
    s.run_jobs();
    assert_eq!(Vector3D::new(-210.0, 50.0, 0.0), control_visual.offset());
    assert!(Rc::ptr_eq(&composition_parent(&child), &control_visual));

    // A change of the framework side is forwarded as before.
    control.set_bounds(Rect::new(35.0, 50.0, 40.0, 30.0));
    s.run_jobs();
    assert_eq!(Vector3D::new(35.0, 50.0, 0.0), control_visual.offset());
}

/// The decorator of [`decorator_with_child`], clipping to its bounds, as a layer: it draws
/// nothing as the other does, and has a composition visual of its own, which the other has not
/// (section 9.41).
fn clipping_decorator_with_child() -> (Ref<TestBorder>, Ref<TestBorder>) {
    let (control, child) = decorator_with_child();
    control.layer.set(true);
    control.set_clip_to_bounds(true);
    (control, child)
}

/// The decorator of [`clipping_decorator_with_child`] around a border that has a composition
/// visual of its own.
fn clipping_decorator_with_layer() -> (Ref<TestBorder>, Ref<TestBorder>) {
    let (control, child) = decorator_with_layer();
    control.layer.set(true);
    control.set_clip_to_bounds(true);
    (control, child)
}

#[test]
fn control_should_invalidate_child_rects_when_moved() {
    let s = CompositorCanvas::new();
    let (control, _child) = decorator_with_child();
    s.canvas.add(&control);
    s.run_jobs();
    s.events.rects.borrow_mut().clear();
    control.set_bounds(Rect::new(55.0, 50.0, 40.0, 30.0));
    s.assert_rects(&[Rect::new(40.0, 60.0, 20.0, 10.0), Rect::new(65.0, 60.0, 20.0, 10.0)]);
}

#[test]
fn control_should_invalidate_child_rects_when_becomes_invisible() {
    let s = CompositorCanvas::new();
    let (control, _child) = decorator_with_child();
    s.canvas.add(&control);
    s.run_jobs();
    s.events.rects.borrow_mut().clear();
    control.set_is_visible(false);
    s.assert_rects(&[Rect::new(40.0, 60.0, 20.0, 10.0)]);
}

// --- CompositorInvalidationClippingTests -------------------------------------------

fn count_visuals(visual: &Visual) -> i32 {
    let mut count = 1;
    if let Some(children) = visual.visual_children_snapshot() {
        for child in children.iter() {
            count += count_visuals(child);
        }
    }
    count
}

// The root of the fixture (the reference tree has two visuals above the canvas).
const TOP_LEVEL_OVERHEAD: i32 = 1;

fn do_not_re_render_unaffected_visual_trees(
    clip_to_bounds: bool,
    clip_geometry: bool,
    canvas_has_content: bool,
    expected_visited_visuals_count: i32,
    expected_rendered_visuals_count: i32,
) {
    let s = CompositorCanvas::new();
    // Every visual of the test has a composition visual, as upstream; the drawings shown by
    // the composition visual above are in the tests of section 9.42.
    s.canvas.layer.set(true);
    for (x, y) in [(0.0, 0.0), (30.0, 50.0)] {
        let border = TestBorder::layer(x, y, 20.0, 10.0);
        border.set_clip_to_bounds(clip_to_bounds);
        if clip_geometry {
            border.set_clip(RectangleGeometry::with_rect(Rect::from_size(Size::new(20.0, 10.0))).upcast::<crate::media::Geometry>());
        }
        s.canvas.add(&border);
    }

    if canvas_has_content {
        s.canvas.set_background(Some(Brushes::green()));
    }
    s.run_jobs();
    s.events.reset();

    assert_eq!(3 + TOP_LEVEL_OVERHEAD, count_visuals(&s.root), "the tree of the test is broken");

    // invalidate border1
    s.canvas.visual_children().snapshot()[0].set_is_visible(false);
    s.run_jobs();

    s.assert_rendered_visuals(expected_visited_visuals_count, expected_rendered_visuals_count);
}

#[test]
fn do_not_re_render_unaffected_visual_trees_cases() {
    // If canvas itself has no background, the second render won't draw any visuals at all, since
    // root visual's subtree bounds will exactly match the second visual
    do_not_re_render_unaffected_visual_trees(false, false, false, 1, 0);
    do_not_re_render_unaffected_visual_trees(true, false, false, 1, 0);
    do_not_re_render_unaffected_visual_trees(false, true, false, 1, 0);
    // If canvas has background, the second render will draw only the canvas visual itself
    // (and the root above it); every visual is visited.
    do_not_re_render_unaffected_visual_trees(false, false, true, 3 + TOP_LEVEL_OVERHEAD, 1 + TOP_LEVEL_OVERHEAD);
    do_not_re_render_unaffected_visual_trees(true, false, true, 3 + TOP_LEVEL_OVERHEAD, 1 + TOP_LEVEL_OVERHEAD);
    do_not_re_render_unaffected_visual_trees(false, true, true, 3 + TOP_LEVEL_OVERHEAD, 1 + TOP_LEVEL_OVERHEAD);
}

// --- CompositorLifetimeTests -------------------------------------------------------

#[test]
fn invalidate_visual_does_not_update_rendering_target_when_rendering_stopped() {
    let services = CompositorCanvas::with_size(Size::new(200.0, 200.0));
    let composition_target = services.renderer.composition_target().clone();
    assert!(composition_target.is_enabled());
    assert_eq!(Size::new(200.0, 200.0), composition_target.size());

    // Stop rendering and invalidate a visual: this should not result in an update
    services.renderer.stop();
    services.source.client_size.set(Size::new(300.0, 300.0));
    services.root.invalidate_visual();
    services.run_jobs();
    assert_eq!(Size::new(200.0, 200.0), composition_target.size());

    // Check that restarting rendering re-queues the pending invalidation
    services.renderer.start();
    services.run_jobs();
    assert_eq!(Size::new(300.0, 300.0), composition_target.size());
}

#[test]
fn visuals_removed_while_rendering_stopped_are_not_kept_by_renderer() {
    let services = CompositorCanvas::new();

    let kept = TestBorder::filled(30.0, 50.0, 20.0, 10.0);
    services.canvas.add(&kept);
    services.run_jobs();

    services.renderer.stop();

    let removed_child = TestBorder::new();
    removed_child.set_background(Some(Brushes::blue()));
    removed_child.set_bounds(Rect::new(0.0, 0.0, 20.0, 10.0));
    let removed = TestBorder::new();
    removed.set_bounds(Rect::new(100.0, 50.0, 20.0, 10.0));
    removed.add(&removed_child);
    services.canvas.add(&removed);
    kept.set_background(Some(Brushes::green()));
    services.run_jobs();

    assert!(services.renderer.has_pending_update_for_unit_tests(&removed));
    assert!(services.renderer.has_pending_update_for_unit_tests(&removed_child));

    services.canvas.remove(&removed);
    services.run_jobs();

    assert!(!services.renderer.has_pending_update_for_unit_tests(&removed));
    assert!(!services.renderer.has_pending_update_for_unit_tests(&removed_child));

    assert!(services.renderer.has_pending_update_for_unit_tests(&kept));
    assert!(services.renderer.has_pending_update_for_unit_tests(&services.canvas));

    services.renderer.start();
    services.run_jobs();

    assert!(!services.renderer.has_pending_update_for_unit_tests(&kept));
    assert!(!services.renderer.has_pending_update_for_unit_tests(&services.canvas));
    services.assert_hit_test(35.0, 55.0, None, &[&kept]);
    services.assert_hit_test(105.0, 55.0, None, &[]);
}

/// The update pass that empties the sets can be held back (rendering stopped, a batch in
/// flight). A visual that left the tree is released by its owner all the same, also while
/// the other entries of the set keep its stale entry from being compacted away.
#[test]
fn a_removed_visual_is_released_before_the_next_update_pass() {
    let services = CompositorCanvas::new();
    let others: Vec<_> = (0..8_i32).map(|i| TestBorder::filled(f64::from(i) * 30.0, 0.0, 20.0, 10.0)).collect();
    for other in &others {
        services.canvas.add(other);
    }
    services.run_jobs();

    services.renderer.stop();
    let child = TestBorder::filled(0.0, 0.0, 20.0, 10.0);
    let removed = TestBorder::new();
    removed.set_bounds(Rect::new(100.0, 50.0, 20.0, 10.0));
    removed.add(&child);
    services.canvas.add(&removed);
    for other in &others {
        other.set_background(Some(Brushes::green()));
    }
    services.run_jobs();
    assert!(services.renderer.has_pending_update_for_unit_tests(&removed));
    assert!(services.renderer.has_pending_update_for_unit_tests(&child));

    let (weak_removed, weak_child) = (removed.downgrade(), child.downgrade());
    services.canvas.remove(&removed);
    drop(child);
    drop(removed);
    assert!(weak_removed.upgrade().is_none(), "the sets keep a visual that left the tree");
    assert!(weak_child.upgrade().is_none(), "the sets keep a child of a visual that left the tree");

    // What stays in the sets is still drawn by the pass that follows.
    assert!(services.renderer.has_pending_update_for_unit_tests(&others[0]));
    services.renderer.start();
    services.run_jobs();
    assert!(!services.renderer.has_pending_update_for_unit_tests(&others[0]));
}

// --- CompositionChildVisualTests --------------------------------------------------

/// Clears its child visual when it leaves the tree, the usual counterpart to
/// setting one on attach.
#[repr(C)]
struct ClearingHost {
    base: Visual,
}

ferro_class!(ClearingHost: Visual);
ferro_impl_classes!(ClearingHost: FerroObjectImpl, StyledElementImpl);

#[crate::ferro_override]
impl VisualImpl for ClearingHost {
    fn on_detached_from_visual_tree(this: &Self, _e: &VisualTreeAttachmentEventArgs) {
        ElementComposition::set_element_child_visual(this, None);
    }
}

impl ClearingHost {
    fn new() -> Ref<Self> {
        instantiate(Self { base: Visual::construct() })
    }
}

#[test]
fn child_visual_cleared_during_detach_can_reattach() {
    let s = CompositorCanvas::new();
    let child = s.compositor.create_container_visual();
    let host = ClearingHost::new();
    host.set_bounds(Rect::new(0.0, 0.0, 100.0, 100.0));
    s.canvas.add(&host);
    s.run_jobs();
    ElementComposition::set_element_child_visual(&host, Some(child.clone()));
    s.run_jobs();

    s.canvas.remove(&host);
    s.run_jobs();
    assert!(child.parent().is_none());

    s.canvas.add(&host);
    s.run_jobs();
    ElementComposition::set_element_child_visual(&host, Some(child.clone()));
    s.run_jobs();

    let element_visual = ElementComposition::get_element_visual(&host).expect("the host is attached");
    assert!(element_visual.children().contains(&child));
}

// --- hit testing (CompositorHitTestingTests, without controls) ----------------------

#[test]
fn hit_test_should_find_controls_at_point() {
    let s = CompositorCanvas::new();
    let border = TestBorder::filled(450.0, 450.0, 100.0, 100.0);
    s.canvas.add(&border);

    s.assert_hit_test(500.0, 500.0, None, &[&border]);
    s.assert_hit_test(10.0, 10.0, None, &[]);
    s.assert_hit_test_first(500.0, 500.0, None, Some(&border));
    s.assert_hit_test_first(10.0, 10.0, None, None);
}

#[test]
fn hit_test_should_not_find_invisible_controls_at_point() {
    let s = CompositorCanvas::new();
    let border = TestBorder::filled(450.0, 450.0, 100.0, 100.0);
    let child = TestBorder::filled(0.0, 0.0, 100.0, 100.0);
    border.add(&child);
    border.set_is_visible(false);
    s.canvas.add(&border);

    s.assert_hit_test(500.0, 500.0, None, &[]);
}

/// As above, for one that was drawn before it, or what is around it, was hidden: in a short list and in one that is passed over in blocks.
#[test]
fn hit_test_should_not_find_controls_hidden_after_they_were_drawn() {
    for count in [1, 40] {
        let s = CompositorCanvas::new();
        let parent = TestBorder::filled(400.0, 400.0, 200.0, 200.0);
        let tiles: Vec<_> = (0..count).map(|_| TestBorder::filled(50.0, 50.0, 100.0, 100.0)).collect();
        tiles.iter().for_each(|tile| parent.add(tile));
        s.canvas.add(&parent);
        let last = &tiles[count - 1];
        s.assert_hit_test_first(500.0, 500.0, None, Some(last));

        last.set_is_visible(false);
        s.assert_hit_test_first(500.0, 500.0, None, Some(if count == 1 { &parent } else { &tiles[count - 2] }));
        let below: Vec<_> = tiles[..count - 1].iter().rev().chain([&parent]).collect();
        s.assert_hit_test(500.0, 500.0, None, &below);

        parent.set_is_visible(false);
        s.assert_hit_test(500.0, 500.0, None, &[]);
        s.assert_hit_test_first(500.0, 500.0, None, None);

        last.set_is_visible(true);
        parent.set_is_visible(true);
        s.assert_hit_test_first(500.0, 500.0, None, Some(last));
    }
}

/// A filter may change the tree and have frames drawn: the hit test goes on in the list there is then.
#[test]
fn a_filter_that_changes_the_tree_does_not_stop_a_hit_test() {
    for count in [20usize, 45, 3000] {
        let s = CompositorCanvas::new();
        // Shown by one composition visual, however many they are.
        let tiles: Vec<_> = (0..count).map(|_| TestBorder::filled(10.0, 10.0, 20.0, 20.0)).collect();
        for tile in &tiles {
            s.canvas.visual_children().add(tile.clone().upcast());
        }
        s.renderer.recalculate_children(&s.canvas);
        s.run_jobs();
        let calls = Cell::new(0);
        let filter = |visual: &Visual| {
            if std::ptr::eq(visual, &*s.root as &Visual) || std::ptr::eq(visual, &*s.canvas as &Visual) {
                return true;
            }
            calls.set(calls.get() + 1);
            if calls.get() == 2 {
                s.canvas.visual_children().remove_range(3, count - 3);
                s.renderer.recalculate_children(&s.canvas);
                s.run_jobs();
            }
            false
        };
        assert!(s.renderer.hit_test(Point::new(15.0, 15.0), &s.root, Some(&filter)).is_empty());
        assert_eq!(calls.get(), 2 + 3, "{count}");
        s.assert_hit_test_first(15.0, 15.0, None, Some(&tiles[2]));
    }
}

#[test]
fn hit_test_should_not_find_control_outside_point() {
    let s = CompositorCanvas::new();
    let border = TestBorder::filled(450.0, 450.0, 100.0, 100.0);
    s.canvas.add(&border);

    s.assert_hit_test(10.0, 10.0, None, &[]);
    s.assert_hit_test(551.0, 500.0, None, &[]);
}

#[test]
fn hit_test_should_return_top_controls_first() {
    let s = CompositorCanvas::new();
    let bottom = TestBorder::filled(400.0, 400.0, 200.0, 200.0);
    let top = TestBorder::filled(450.0, 450.0, 100.0, 100.0);
    s.canvas.add(&bottom);
    s.canvas.add(&top);

    s.assert_hit_test(500.0, 500.0, None, &[&top, &bottom]);
    s.assert_hit_test_first(500.0, 500.0, None, Some(&top));
}

#[test]
fn hit_test_should_return_top_controls_first_with_z_index() {
    let s = CompositorCanvas::new();
    let a = TestBorder::filled(400.0, 400.0, 200.0, 200.0);
    a.set_z_index(1);
    let b = TestBorder::filled(450.0, 450.0, 100.0, 100.0);
    let c = TestBorder::filled(425.0, 425.0, 150.0, 150.0);
    c.set_z_index(2);
    s.canvas.add(&a);
    s.canvas.add(&b);
    s.canvas.add(&c);

    s.assert_hit_test(500.0, 500.0, None, &[&c, &a, &b]);

    // Changing the Z index reorders the composition children.
    b.set_z_index(3);
    s.assert_hit_test(500.0, 500.0, None, &[&b, &c, &a]);
}

#[test]
fn hit_test_should_find_control_translated_outside_parent_bounds() {
    let s = CompositorCanvas::new();
    let parent = TestBorder::filled(100.0, 100.0, 100.0, 100.0);
    let child = TestBorder::filled(150.0, 0.0, 50.0, 50.0);
    parent.add(&child);
    s.canvas.add(&parent);

    s.assert_hit_test(260.0, 110.0, None, &[&child]);

    // Clipping the parent to its bounds hides the child from hit testing.
    parent.set_clip_to_bounds(true);
    s.assert_hit_test(260.0, 110.0, None, &[]);
}

#[test]
fn hit_test_should_respect_geometry_clip() {
    let s = CompositorCanvas::new();
    let border = TestBorder::filled(100.0, 100.0, 200.0, 200.0);
    border.set_clip(RectangleGeometry::with_rect(Rect::new(0.0, 0.0, 50.0, 50.0)).upcast::<crate::media::Geometry>());
    s.canvas.add(&border);

    s.assert_hit_test(120.0, 120.0, None, &[&border]);
    s.assert_hit_test(200.0, 200.0, None, &[]);
}

#[test]
fn hit_test_should_respect_filter() {
    let s = CompositorCanvas::new();
    let parent = TestBorder::filled(100.0, 100.0, 100.0, 100.0);
    let child = TestBorder::filled(0.0, 0.0, 50.0, 50.0);
    parent.add(&child);
    let other = TestBorder::filled(100.0, 100.0, 100.0, 100.0);
    s.canvas.add(&other);
    s.canvas.add(&parent);

    s.assert_hit_test(110.0, 110.0, None, &[&child, &parent, &other]);

    // A filtered-out visual excludes its subtree.
    let parent_visual: Ref<Visual> = parent.clone().upcast();
    let filter = move |v: &Visual| v.to_ref() != parent_visual;
    s.assert_hit_test(110.0, 110.0, Some(&filter), &[&other]);
    s.assert_hit_test_first(110.0, 110.0, Some(&filter), Some(&other));
}

#[test]
fn hit_test_should_respect_render_transform() {
    let s = CompositorCanvas::new();
    let border = TestBorder::filled(100.0, 100.0, 100.0, 100.0);
    border.set_render_transform(Some(Rc::new(crate::media::immutable::ImmutableTransform::new(
        Matrix::create_translation(300.0, 0.0),
    ))));
    s.canvas.add(&border);

    s.assert_hit_test(150.0, 150.0, None, &[]);
    s.assert_hit_test(450.0, 150.0, None, &[&border]);
}

#[test]
fn hit_test_should_honour_custom_hit_test() {
    let s = CompositorCanvas::new();
    let border = TestBorder::filled(100.0, 100.0, 100.0, 100.0);
    border.custom_hit_test.set(Some(false));
    s.canvas.add(&border);
    s.assert_hit_test(150.0, 150.0, None, &[]);

    // A custom hit test may hit outside of what the visual draws.
    let outside = TestBorder::new();
    outside.set_bounds(Rect::new(300.0, 300.0, 10.0, 10.0));
    outside.custom_hit_test.set(Some(true));
    s.canvas.add(&outside);
    s.assert_hit_test(600.0, 600.0, None, &[&outside]);
}

#[test]
fn hit_test_uses_the_child_index_for_many_children() {
    let s = CompositorCanvas::new();
    let mut borders = Vec::new();
    for i in 0..100 {
        let border = TestBorder::layer((i % 10) as f64 * 50.0, (i / 10) as f64 * 50.0, 40.0, 40.0);
        s.canvas.add(&border);
        borders.push(border);
    }
    // Two overlapping visuals in different buckets.
    let overlapping = TestBorder::layer(0.0, 0.0, 40.0, 40.0);
    s.canvas.add(&overlapping);

    s.assert_hit_test(10.0, 10.0, None, &[&overlapping, &borders[0]]);
    s.assert_hit_test_first(10.0, 10.0, None, Some(&overlapping));
    s.assert_hit_test(460.0, 460.0, None, &[&borders[99]]);
    s.assert_hit_test(45.0, 45.0, None, &[]);

    // Moving and removing children keeps the index up to date.
    borders[99].set_bounds(Rect::new(700.0, 700.0, 40.0, 40.0));
    s.assert_hit_test(460.0, 460.0, None, &[]);
    s.assert_hit_test(710.0, 710.0, None, &[&borders[99]]);
    s.canvas.remove(&overlapping);
    s.assert_hit_test(10.0, 10.0, None, &[&borders[0]]);

    // The canvas draws nothing, and has a composition visual for its many children (section 9.129).
    let canvas_visual = own_visual(&borders[0]).parent().expect("the composition visual of the canvas");
    assert!(Rc::ptr_eq(&canvas_visual, &own_visual(&s.canvas)));
    let tree = canvas_visual.hit_test_children().borrow();
    let tree = tree.as_ref().expect("the children are indexed");
    tree.validate();
    assert_eq!(4, tree.bucket_count());
}

// --- the hit test index ------------------------------------------------------------

#[test]
fn aabb_tree_orders_candidates_and_follows_changes() {
    let s = CompositorCanvas::new();
    let mut borders = Vec::new();
    for i in 0..70 {
        let border = TestBorder::layer(i as f64 * 10.0, 0.0, 30.0, 30.0);
        s.canvas.add(&border);
        borders.push(border);
    }
    s.run_jobs();
    let canvas_visual = s.canvas.composition_visual().unwrap();
    let revision = {
        let readback = s.compositor.server().readback();
        readback.next_read();
        readback.read_revision()
    };
    let mut tree = CompositionHitTestAabbTree::new(canvas_visual.children().clone());
    tree.validate();
    assert_eq!(3, tree.bucket_count());

    let query = |tree: &mut CompositionHitTestAabbTree, x: f64| {
        let mut results = Vec::new();
        tree.query::<PointCompositionHitTester>(&Point::new(x, 5.0), &mut results, revision);
        let children = canvas_visual.children();
        results.iter().map(|v| children.index_of(v).unwrap()).collect::<Vec<_>>()
    };
    // The bounds are fattened by one unit; candidates are topmost first.
    assert_eq!(vec![33, 32, 31, 30], query(&mut tree, 330.5));
    assert_eq!(vec![0], query(&mut tree, 5.0));
    assert!(query(&mut tree, 900.0).is_empty());

    let removed = canvas_visual.children().get(32);
    tree.remove(&removed);
    tree.validate();
    assert_eq!(vec![33, 31, 30], query(&mut tree, 330.5));

    tree.clear();
    assert_eq!(0, tree.bucket_count());
    assert!(query(&mut tree, 5.0).is_empty());
}

// --- child synchronization -----------------------------------------------------------

#[test]
fn composition_children_follow_visual_children_and_z_index() {
    let s = CompositorCanvas::new();
    let a = TestBorder::layer(0.0, 0.0, 10.0, 10.0);
    let b = TestBorder::layer(0.0, 0.0, 10.0, 10.0);
    let c = TestBorder::layer(0.0, 0.0, 10.0, 10.0);
    s.canvas.add(&a);
    s.canvas.add(&b);
    s.canvas.add(&c);
    s.run_jobs();

    let canvas_visual = s.canvas.composition_visual().unwrap();
    let order = |expected: &[&Ref<TestBorder>]| {
        let children = canvas_visual.children().items();
        assert_eq!(expected.len(), children.len());
        for (child, expected) in children.iter().zip(expected) {
            assert!(Rc::ptr_eq(child, &expected.composition_visual().unwrap()));
            assert!(Rc::ptr_eq(&child.parent().unwrap(), &canvas_visual));
        }
    };
    order(&[&a, &b, &c]);

    a.set_z_index(5);
    s.run_jobs();
    order(&[&b, &c, &a]);

    // The server sees the same order.
    let server_children = s.server_visual(&s.canvas).children().unwrap().list();
    let ids: Vec<_> = [&b, &c, &a].iter().map(|v| v.composition_visual().unwrap().server()).collect();
    for (child, id) in server_children.iter().zip(&ids) {
        assert!(Rc::ptr_eq(child, &s.compositor.server().get::<ServerCompositionVisual>(*id).unwrap()));
    }

    // A child composition visual comes last.
    let extra = s.compositor.create_solid_color_visual();
    ElementComposition::set_element_child_visual(&s.canvas, Some((*extra).clone()));
    s.run_jobs();
    let children = canvas_visual.children().items();
    assert_eq!(4, children.len());
    assert!(Rc::ptr_eq(&children[3], &extra));

    let removed_visual = b.composition_visual().unwrap();
    s.canvas.remove(&b);
    s.run_jobs();
    assert!(b.composition_visual().is_none());
    assert!(removed_visual.parent().is_none());
    assert_eq!(3, canvas_visual.children().count());
}

#[test]
fn detached_visuals_release_their_server_objects() {
    let s = CompositorCanvas::new();
    s.run_jobs();
    let baseline = s.compositor.server().object_count();

    let (control, _child) = decorator_with_child();
    s.canvas.add(&control);
    s.run_jobs();
    assert!(s.compositor.server().object_count() > baseline);

    s.canvas.remove(&control);
    s.run_jobs();
    // The disposal of dropped objects rides on a later batch.
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert_eq!(baseline, s.compositor.server().object_count());
}

// --- target rendering ----------------------------------------------------------------

#[test]
fn target_renders_only_the_dirty_area() {
    // Region clipping is on by default: the dirty area is clipped with a region.
    target_renders_only_the_dirty_area_clipped_with(CompositorCanvas::new(), "PushClipRegion");
}

#[test]
fn target_turned_off_region_clipping_renders_only_the_dirty_rectangle() {
    let options = crate::rendering::composition::CompositionOptions {
        use_region_dirty_rect_clipping: Some(false),
        ..Default::default()
    };
    let s = CompositorCanvas::with_options(Size::new(1000.0, 1000.0), Some(options), |_| {});
    target_renders_only_the_dirty_area_clipped_with(s, "PushClip 499, 499, 22, 22");
}

fn target_renders_only_the_dirty_area_clipped_with(s: CompositorCanvas, clip: &str) {
    let log = s.render_interface.log().clone();
    let first = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    let second = TestBorder::filled(500.0, 500.0, 20.0, 20.0);
    second.set_background(Some(Brushes::blue()));
    s.canvas.add(&first);
    s.canvas.add(&second);
    s.run_jobs();
    assert_eq!(1, log.count("DrawRectangle Red"), "{:?}", log.entries());
    assert_eq!(1, log.count("DrawRectangle Blue"));
    log.clear();

    // Nothing changed: nothing is drawn.
    s.run_jobs();
    assert!(log.entries().is_empty(), "{:?}", log.entries());

    // Only the changed visual is redrawn, clipped to its area.
    s.events.rects.borrow_mut().clear();
    second.set_background(Some(Brushes::green()));
    s.run_jobs();
    assert_eq!(0, log.count("DrawRectangle Red"), "{:?}", log.entries());
    assert_eq!(1, log.count("DrawRectangle Green"));
    assert!(log.entries().iter().any(|e| e.starts_with(clip)), "{:?}", log.entries());
    s.assert_rects(&[Rect::new(500.0, 500.0, 20.0, 20.0)]);
}

/// Section 9.56 of desktop-performance.md: a render target that applies a
/// clip of several rectangles to every draw on its own (Skia's Ganesh makes
/// a mask for each draw) is given the dirty rectangles of the frame one at
/// a time, each under a clip that is its rectangle. What lies between them
/// is not drawn again: a clock and a cursor far apart on a still wall draw
/// the clock and the cursor.
#[test]
fn target_that_clips_regions_per_draw_renders_each_dirty_rectangle_under_its_own_clip() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let first = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    let between = TestBorder::filled(250.0, 250.0, 20.0, 20.0);
    between.set_background(Some(Brushes::yellow()));
    let outside = TestBorder::filled(700.0, 40.0, 20.0, 20.0);
    outside.set_background(Some(Brushes::blue_violet()));
    let second = TestBorder::filled(500.0, 500.0, 20.0, 20.0);
    second.set_background(Some(Brushes::blue()));
    for border in [&first, &between, &outside, &second] {
        s.canvas.add(border);
    }
    s.run_jobs();
    log.clear();

    // Two visuals far apart change in one frame. Region clipping is on, and
    // the target takes regions: the frame is clipped to a region of the two
    // and draws them alone.
    first.set_background(Some(Brushes::green()));
    second.set_background(Some(Brushes::green()));
    s.run_jobs();
    assert_eq!(1, log.count("PushClipRegion"), "{:?}", log.entries());
    assert_eq!(2, log.count("DrawRectangle Green"), "{:?}", log.entries());
    assert_eq!(0, log.count("DrawRectangle Yellow"), "{:?}", log.entries());
    assert_eq!(0, log.count("DrawRectangle BlueViolet"), "{:?}", log.entries());
    log.clear();

    // The same change on a target that clips a region for every draw: no
    // region, and each of the two rectangles under a clip of its own, in a
    // pass that clears it and draws what it holds. The visual between the
    // two and the one beside them are in neither, and are not drawn.
    log.clip_regions_per_draw(true);
    first.set_background(Some(Brushes::red()));
    second.set_background(Some(Brushes::blue()));
    s.run_jobs();
    let entries = log.entries();
    assert_eq!(0, log.count("PushClipRegion"), "{entries:?}");
    let position = |prefix: &str| {
        entries.iter().position(|e| e.starts_with(prefix)).unwrap_or_else(|| panic!("{prefix}: {entries:?}"))
    };
    let clips = [position("PushClip 9, 9, 22, 22"), position("PushClip 499, 499, 22, 22")];
    let draws = [position("DrawRectangle Red"), position("DrawRectangle Blue ")];
    for (clip, draw) in clips.into_iter().zip(draws) {
        let pop = clip + entries[clip..].iter().position(|e| e.starts_with("PopClip")).expect("the pass ends");
        assert!(clip < draw && draw < pop, "{entries:?}");
        assert!(entries[clip..pop].iter().any(|e| e.starts_with("Clear")), "{entries:?}");
    }
    assert_eq!(1, log.count("DrawRectangle Red"), "{entries:?}");
    assert_eq!(1, log.count("DrawRectangle Blue "), "{entries:?}");
    assert_eq!(0, log.count("DrawRectangle Yellow"), "{entries:?}");
    assert_eq!(0, log.count("DrawRectangle BlueViolet"), "{entries:?}");
    log.clear();

    // One dirty rectangle is a clip of a rectangle there as well.
    second.set_background(Some(Brushes::green()));
    s.run_jobs();
    assert_eq!(0, log.count("PushClipRegion"), "{:?}", log.entries());
    assert!(log.entries().iter().any(|e| e.starts_with("PushClip 499, 499, 22, 22")), "{:?}", log.entries());
    assert_eq!(1, log.count("DrawRectangle Green"), "{:?}", log.entries());
    assert_eq!(0, log.count("DrawRectangle Yellow"), "{:?}", log.entries());
    log.clear();

    // The target is asked with every frame: one that takes regions again
    // gets them again.
    log.clip_regions_per_draw(false);
    first.set_background(Some(Brushes::green()));
    second.set_background(Some(Brushes::blue()));
    s.run_jobs();
    assert_eq!(1, log.count("PushClipRegion"), "{:?}", log.entries());
    assert_eq!(0, log.count("DrawRectangle Yellow"), "{:?}", log.entries());
}

/// A frame draws the visuals that changed, wherever they are, and not the ones between them
/// (section 9.150 of desktop-performance.md): 64 of 1,600 change, all over the window.
#[test]
fn small_changes_all_over_the_window_draw_only_what_changed() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    log.clip_regions_per_draw(true);
    log.draw_rects_freely(true);
    let all: Vec<_> = (0..1600)
        .map(|index| {
            let border = TestBorder::filled((index % 40) as f64 * 25.0, (index / 40) as f64 * 25.0, 20.0, 20.0);
            border.set_background(Some(Brushes::yellow()));
            s.canvas.add(&border);
            border
        })
        .collect();
    s.run_jobs();
    assert_eq!(1600, log.count("DrawRectangle Yellow"));

    // Eight in a row, and eight of these rows: 125 pixels from one to the next.
    for (frame, brush) in [Brushes::green(), Brushes::red(), Brushes::blue()].into_iter().enumerate() {
        log.clear();
        let changing = (0..64).map(|n| (n / 8) * 200 + 80 + (n % 8) * 5 + frame);
        changing.for_each(|index| all[index].set_background(Some(brush.clone())));
        s.run_jobs();
        let entries = log.entries();
        assert_eq!(0, log.count("PushClipRegion"), "{entries:?}");
        assert_eq!(64, log.count("DrawRectangle"), "frame {frame}: {entries:?}");
        assert_eq!(64 + 1, log.count("Clear"), "a rectangle for each, and the window they are shown in, frame {frame}: {entries:?}");
        assert_eq!(128, log.count("PushClip "), "one that it is cleared under, and one that it is drawn under, frame {frame}: {entries:?}");
    }

    // All of them: one rectangle, and each is drawn once.
    log.clear();
    all.iter().for_each(|border| border.set_background(Some(Brushes::yellow())));
    s.run_jobs();
    assert_eq!(1600, log.count("DrawRectangle Yellow"));
    assert_eq!(1, log.count("PushClip "));
}

/// A cursor that jumps along a row of a wall changes two small places, and the wall between them is not drawn again (section 9.150 of
/// desktop-performance.md), also where a clock changes with it, which draws next to nothing on many pixels: by the drawings on a pixel alone the row
/// between the two places looks as if there were hardly anything on it.
#[test]
fn a_cursor_that_jumps_along_a_row_does_not_draw_the_row() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    const COLUMNS: usize = 120;
    let tile = |index: usize| Rect::new((index % COLUMNS) as f64 * 8.0, 40.0 + (index / COLUMNS) as f64 * 8.0, 6.0, 6.0);
    for index in 0..COLUMNS * 20 {
        let Rect { x, y, .. } = tile(index);
        let border = TestBorder::filled(x, y, 6.0, 6.0);
        border.set_background(Some(Brushes::yellow()));
        s.canvas.add(&border);
    }
    let clock = TestBorder::filled(0.0, 0.0, 200.0, 34.0);
    let cursor = TestBorder::filled(0.0, 40.0, 6.0, 6.0);
    s.canvas.add(&clock);
    s.canvas.add(&cursor);
    s.run_jobs();
    // As with a window: its first frame is drawn before its target says how it draws.
    log.clip_regions_per_draw(true);
    log.draw_rects_freely(true);

    let mut rows = Vec::new();
    for frame in 1..80 {
        log.clear();
        clock.set_background(Some(if frame % 2 == 0 { Brushes::green() } else { Brushes::blue() }));
        cursor.set_bounds(tile(frame * 37 % (COLUMNS * 20)));
        s.run_jobs();
        // The tile under it and those around it, whose edges its soft edge may reach, where it was and where it is.
        let tiles = log.count("DrawRectangle Yellow");
        assert!(tiles >= 2, "{tiles} tiles in frame {frame}: {:?}", log.entries());
        if tiles > 18 {
            rows.push(frame);
        }
    }
    // One frame may draw it: by that the next ones know what is there.
    assert!(rows.len() <= 1, "{rows:?}");
}

#[test]
fn opacity_and_clip_are_pushed_around_the_content() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let border = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    border.set_opacity(0.5);
    border.set_clip_to_bounds(true);
    s.canvas.add(&border);
    s.run_jobs();

    let entries = log.entries();
    let position = |prefix: &str| entries.iter().position(|e| e.starts_with(prefix)).unwrap_or_else(|| panic!("{prefix}: {entries:?}"));
    let push_opacity = position("PushOpacity 0.5");
    let push_clip = position("PushClip 0, 0, 20, 20");
    let draw = position("DrawRectangle Red");
    let pop_opacity = position("PopOpacity");
    assert!(push_opacity < push_clip && push_clip < draw && draw < pop_opacity, "{entries:?}");
}

// --- readback ------------------------------------------------------------------------

#[test]
fn readback_reports_the_transform_and_bounds_of_the_last_frame() {
    let s = CompositorCanvas::new();
    let border = TestBorder::filled(30.0, 50.0, 20.0, 10.0);
    s.canvas.add(&border);
    let visual = border.composition_visual().unwrap();

    // Nothing was rendered yet.
    s.compositor.server().readback().next_read();
    assert!(visual.try_get_valid_readback().is_none());

    s.run_jobs();
    s.compositor.server().readback().next_read();
    let readback = visual.try_get_valid_readback().expect("the visual was rendered");
    assert_eq!(Matrix::create_translation(30.0, 50.0), readback.matrix);
    assert_eq!(Some(LtrbRect::new(30.0, 50.0, 50.0, 60.0)), readback.transformed_subtree_bounds);
    // The bounds before the transform of the visual: the area an effect of the visual is drawn
    // over, in its own coordinates, which its interactive effect normalizes the pointer to (#580).
    assert_eq!(Some(LtrbRect::new(0.0, 0.0, 20.0, 10.0)), readback.subtree_bounds);
    assert!(readback.visible);
    assert_eq!(s.renderer.composition_target().id(), readback.target_id);

    let server_target =
        s.compositor.server().get::<ServerCompositionTarget>(s.renderer.composition_target().server()).unwrap();
    assert_eq!(server_target.id(), readback.target_id);

    // The reader keeps its revision until it asks for the next one.
    border.set_bounds(Rect::new(70.0, 50.0, 20.0, 10.0));
    s.run_jobs();
    assert_eq!(Matrix::create_translation(30.0, 50.0), visual.try_get_valid_readback().unwrap().matrix);
    s.compositor.server().readback().next_read();
    assert_eq!(Matrix::create_translation(70.0, 50.0), visual.try_get_valid_readback().unwrap().matrix);

    // An invisible visual has no valid readback.
    border.set_is_visible(false);
    s.run_jobs();
    s.compositor.server().readback().next_read();
    assert!(visual.try_get_valid_readback().is_none());
}

#[test]
fn scene_invalidated_is_raised_after_a_frame() {
    let s = CompositorCanvas::new();
    let raised = Rc::new(Cell::new(0));
    let r = raised.clone();
    let subscription = s.renderer.scene_invalidated(Rc::new(move |e| {
        assert_eq!(Rect::new(0.0, 0.0, 1000.0, 1000.0), e.dirty_rect());
        r.set(r.get() + 1);
    }));
    s.canvas.add(&TestBorder::filled(0.0, 0.0, 10.0, 10.0));
    s.run_jobs();
    assert_eq!(1, raised.get());
    subscription.dispose();
}

#[test]
fn paint_renders_immediately() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    s.canvas.add(&TestBorder::filled(0.0, 0.0, 10.0, 10.0));
    log.clear();
    // No dispatcher job and no render loop tick in between.
    s.renderer.paint(Rect::new(0.0, 0.0, 1000.0, 1000.0));
    assert_eq!(1, log.count("DrawRectangle Red"), "{:?}", log.entries());
}

// --- bitmap cache --------------------------------------------------------------------

/// The layer holds what the root of the cache shows itself, and where a child was that left. A root that only moves keeps it.
#[test]
fn a_bitmap_cache_is_rendered_again_for_a_change_of_its_root() {
    use crate::media::{BitmapCache, CacheMode};

    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let control = TestBorder::filled(10.0, 10.0, 40.0, 30.0);
    let (first, second) = (TestBorder::filled(2.0, 2.0, 5.0, 5.0), TestBorder::filled(20.0, 2.0, 5.0, 5.0));
    [&first, &second].into_iter().for_each(|child| child.set_background(Some(Brushes::blue())));
    [&first, &second].into_iter().for_each(|child| control.add(child));
    control.set_cache_mode(BitmapCache::new().upcast::<CacheMode>());
    s.canvas.add(&control);
    s.run_jobs();
    let drawn = |what: &str| {
        log.clear();
        s.run_jobs();
        assert_ne!(0, log.count("DrawBitmap"), "{what}: the layer is drawn: {:?}", log.entries());
        ["Red", "Green", "Blue"].map(|color| log.count(&format!("DrawRectangle {color}")))
    };

    control.set_background(Some(Brushes::green()));
    assert_eq!([0, 1, 2], drawn("another background"));
    control.set_bounds(Rect::new(30.0, 10.0, 40.0, 30.0));
    assert_eq!([0, 0, 0], drawn("another place"));
    control.remove(&second);
    control.set_bounds(Rect::new(50.0, 10.0, 40.0, 30.0));
    assert_eq!([0, 1, 1], drawn("another place and one child less"));
    control.set_bounds(Rect::new(70.0, 10.0, 40.0, 30.0));
    assert_eq!([0, 0, 0], drawn("another place again"));
}

#[test]
fn bitmap_cache_renders_the_subtree_once_and_redraws_from_the_layer() {
    use crate::media::{BitmapCache, CacheMode};

    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let (control, child) = decorator_with_child();
    let cache = BitmapCache::new();
    control.set_cache_mode(cache.clone().upcast::<CacheMode>());
    s.canvas.add(&control);
    s.run_jobs();

    let composition_visual = control.composition_visual().unwrap();
    let composition_cache = composition_visual.cache_mode().expect("the cache mode is synchronized");
    assert_eq!(1.0, composition_cache.render_at_scale());
    assert!(s.server_visual(&control).cache().is_some());
    // The subtree is drawn into the layer and the layer onto the target.
    assert_eq!(1, log.count("DrawRectangle Red"), "{:?}", log.entries());
    assert!(log.count("DrawBitmap 1 0, 0, 20, 10 10, 10, 20, 10") >= 1, "{:?}", log.entries());
    log.clear();

    // Moving the cached visual redraws the layer bitmap, not the subtree.
    control.set_bounds(Rect::new(100.0, 50.0, 40.0, 30.0));
    s.run_jobs();
    assert_eq!(0, log.count("DrawRectangle Red"), "{:?}", log.entries());
    assert!(log.count("DrawBitmap 1 0, 0, 20, 10 10, 10, 20, 10") >= 1, "{:?}", log.entries());
    log.clear();

    // A change inside the subtree re-renders the cache.
    child.set_background(Some(Brushes::blue()));
    s.run_jobs();
    assert_eq!(1, log.count("DrawRectangle Blue"), "{:?}", log.entries());

    // Changing the cache properties reaches the server and invalidates the cache.
    cache.set_render_at_scale(2.0);
    s.run_jobs();
    assert_eq!(2.0, composition_cache.render_at_scale());
    assert!(log.count("DrawBitmap 1 0, 0, 40, 20 10, 10, 20, 10") >= 1, "{:?}", log.entries());

    // Removing the cache mode removes the server cache.
    control.set_cache_mode(None::<Ref<CacheMode>>);
    control.invalidate_visual();
    s.run_jobs();
    assert!(composition_visual.cache_mode().is_none());
    assert!(s.server_visual(&control).cache().is_none());
}

/// What a layer holds is of one scale and one origin. A frame that brings another pair and as many pixels draws all of it again, and
/// not only what changed besides.
#[test]
fn a_bitmap_cache_is_rendered_again_for_another_scale_or_origin_of_the_same_pixels() {
    use crate::media::{BitmapCache, CacheMode};

    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let control = TestBorder::new();
    control.set_bounds(Rect::new(100.0, 100.0, 80.0, 40.0));
    control.set_cache_mode(BitmapCache::new().upcast::<CacheMode>());
    // The edges give the content its bounds: 40 x 20 at first.
    let edge = |x: f64, y: f64| {
        let edge = TestBorder::filled(x, y, 1.0, 1.0);
        edge.set_background(Some(Brushes::blue()));
        control.add(&edge);
        edge
    };
    let (left, right, bottom) = (edge(0.0, 0.0), edge(39.0, 0.0), edge(12.0, 19.0));
    // Beside all that changes, in pixels of the layer before and after.
    control.add(&TestBorder::filled(1.0, 3.0, 4.0, 2.0));
    s.canvas.add(&control);
    s.run_jobs();
    let drawn = |what: &str| {
        log.clear();
        s.run_jobs();
        let bitmap = log.entries().iter().any(|entry| entry.starts_with("DrawBitmap 1 0, 0, 40, 20"));
        assert!(bitmap, "{what}: the layer has as many pixels as before: {:?}", log.entries());
        log.count("DrawRectangle Red")
    };

    // The same bounds: only the edge is drawn again.
    bottom.set_background(Some(Brushes::green()));
    assert_eq!(0, drawn("a change"));

    // Half the size at twice the scale.
    right.set_bounds(Rect::new(19.0, 0.0, 1.0, 1.0));
    bottom.set_bounds(Rect::new(12.0, 9.0, 1.0, 1.0));
    s.source.scaling.set(2.0);
    let of_the_scale = drawn("another scale");

    // Another origin.
    left.set_bounds(Rect::new(-5.0, 0.0, 1.0, 1.0));
    right.set_bounds(Rect::new(14.0, 0.0, 1.0, 1.0));
    let of_the_origin = drawn("another origin");
    assert_eq!((1, 1), (of_the_scale, of_the_origin), "all is drawn again for another scale and for another origin");
    bottom.set_background(Some(Brushes::blue()));
    assert_eq!(0, drawn("a change after it"));
}

#[test]
fn a_bitmap_cache_is_rendered_again_when_its_root_changes_what_the_layer_holds() {
    use crate::media::{BitmapCache, CacheMode, IEffect, ImmutableBlurEffect};
    use crate::platform::surfaces::IPlatformRenderSurface;
    use crate::platform::{
        IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, IOptionalFeatureProvider,
        IPlatformGraphicsContext, IPlatformRenderInterfaceContext, IRenderTarget,
        RenderTargetDrawingContextProperties, RenderTargetProperties, RenderTargetSceneInfo,
    };
    use crate::rendering::testing::{DrawingLog, MockDrawingContextImpl, MockDrawingContextLayerImpl};
    use std::any::{Any, TypeId};

    struct EffectsLayer {
        inner: MockDrawingContextLayerImpl,
        log: DrawingLog,
    }
    impl IBitmapImpl for EffectsLayer {
        fn dpi(&self) -> Vector {
            self.inner.dpi()
        }
        fn pixel_size(&self) -> PixelSize {
            self.inner.pixel_size()
        }
        fn version(&self) -> i32 {
            self.inner.version()
        }
        fn save(
            &self,
            stream: &mut dyn std::io::Write,
            options: &crate::media::imaging::BitmapEncoderOptions,
        ) -> std::io::Result<()> {
            self.inner.save(stream, options)
        }
        fn dispose(&self) {
            self.inner.dispose();
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }
    impl IDrawingContextLayerImpl for EffectsLayer {
        fn blit(&self, context: &mut dyn IDrawingContextImpl) {
            self.inner.blit(context);
        }
        fn can_blit(&self) -> bool {
            self.inner.can_blit()
        }
        fn is_corrupted(&self) -> bool {
            self.inner.is_corrupted()
        }
        fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
            let mut context = MockDrawingContextImpl::new(self.log.clone());
            context.supports_effects = true;
            context.supports_layer_effects = true;
            Box::new(context)
        }
        fn create_shared_snapshot(&self) -> std::sync::Arc<crate::platform::SharedBitmapImpl> {
            self.inner.create_shared_snapshot()
        }
    }
    struct EffectsContext {
        log: DrawingLog,
    }
    impl IOptionalFeatureProvider for EffectsContext {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }
    impl IPlatformRenderInterfaceContext for EffectsContext {
        fn create_render_target(&self, _surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> Rc<dyn IRenderTarget> {
            Rc::new(EffectsTarget { log: self.log.clone() })
        }
        fn create_offscreen_render_target(
            &self,
            pixel_size: PixelSize,
            _scaling: Vector,
            _enable_text_antialiasing: bool,
        ) -> Rc<dyn IDrawingContextLayerImpl> {
            Rc::new(EffectsLayer {
                inner: MockDrawingContextLayerImpl::new(self.log.clone(), pixel_size),
                log: self.log.clone(),
            })
        }
        fn is_lost(&self) -> bool {
            false
        }
        fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
            None
        }
        fn dispose(&self) {}
    }
    struct EffectsTarget {
        log: DrawingLog,
    }
    impl IRenderTarget for EffectsTarget {
        fn properties(&self) -> RenderTargetProperties {
            RenderTargetProperties::default()
        }
        fn create_drawing_context(
            &self,
            _scene_info: &RenderTargetSceneInfo,
        ) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
            let mut context = MockDrawingContextImpl::new(self.log.clone());
            context.supports_effects = true;
            context.supports_layer_effects = true;
            (Box::new(context), RenderTargetDrawingContextProperties::default())
        }
        fn dispose(&self) {}
    }

    let s = CompositorCanvas::with_size_and_setup(Size::new(1000.0, 1000.0), |render_interface| {
        render_interface.set_backend_context_factory(|log: &DrawingLog, _: Option<Rc<dyn IPlatformGraphicsContext>>| {
            let context: Rc<dyn IPlatformRenderInterfaceContext> = Rc::new(EffectsContext { log: log.clone() });
            context
        });
    });
    let log = s.render_interface.log().clone();
    let (control, _child) = decorator_with_child();
    control.set_cache_mode(BitmapCache::new().upcast::<CacheMode>());
    s.canvas.add(&control);
    s.run_jobs();
    assert_eq!(1, log.count("DrawRectangle Red"), "{:?}", log.entries());
    log.clear();

    // The effect of the root is applied inside the layer: a new effect renders the subtree
    // into the layer again, with the effect around it.
    let effect: Rc<dyn IEffect> = Rc::new(ImmutableBlurEffect::new(4.0));
    control.set_effect(Some(effect));
    s.run_jobs();
    assert_eq!(1, log.count("DrawRectangle Red"), "{:?}", log.entries());
    assert_eq!(1, log.entries().iter().filter(|e| e.starts_with("PushEffect")).count(), "{:?}", log.entries());
    log.clear();

    // Removing it renders the layer again without it.
    control.set_effect(None);
    s.run_jobs();
    assert_eq!(1, log.count("DrawRectangle Red"), "{:?}", log.entries());
    assert!(!log.entries().iter().any(|e| e.starts_with("PushEffect")), "{:?}", log.entries());
    log.clear();

    // The opacity mask of the root is in the layer as well.
    control.set_opacity_mask(Some(Brushes::green()));
    s.run_jobs();
    assert_eq!(1, log.count("DrawRectangle Red"), "{:?}", log.entries());
    assert!(log.entries().iter().any(|e| e.starts_with("PushOpacityMask")), "{:?}", log.entries());
    log.clear();

    // Opacity is applied when the layer is drawn: the layer is not rendered again.
    control.set_opacity(0.5);
    s.run_jobs();
    assert_eq!(0, log.count("DrawRectangle Red"), "{:?}", log.entries());
}

// --- other visual classes ------------------------------------------------------------

#[test]
fn solid_color_and_acrylic_visuals_render() {
    use crate::media::ImmutableExperimentalAcrylicMaterial;
    use crate::rendering::composition::CompositionExperimentalAcrylicVisual;

    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();

    let solid = s.compositor.create_solid_color_visual();
    solid.set_size(Vector::new(30.0, 20.0));
    solid.set_offset(Vector3D::new(5.0, 5.0, 0.0));
    solid.set_color(Colors::BLUE);
    ElementComposition::set_element_child_visual(&s.canvas, Some((*solid).clone()));
    s.run_jobs();
    assert_eq!(Colors::BLUE, solid.color());
    assert_eq!(1, log.count("DrawRectangle Blue"), "{:?}", log.entries());
    s.assert_rects(&[Rect::new(5.0, 5.0, 30.0, 20.0)]);

    // An acrylic visual is a draw list visual with two more properties;
    // without acrylic support of the context only its draw list is drawn.
    let host = TestBorder::filled(100.0, 100.0, 10.0, 10.0);
    let acrylic = CompositionExperimentalAcrylicVisual::new(&s.compositor, &host);
    acrylic.set_material(ImmutableExperimentalAcrylicMaterial::default());
    acrylic.set_corner_radius(CornerRadius::uniform(4.0));
    acrylic.set_size(Vector::new(10.0, 10.0));
    assert!(CompositionExperimentalAcrylicVisual::from_visual(&acrylic).is_some());
    assert!(CompositionExperimentalAcrylicVisual::from_visual(&solid).is_none());
    ElementComposition::set_element_child_visual(&s.canvas, Some((**acrylic).clone()));
    s.run_jobs();
    assert_eq!(CornerRadius::uniform(4.0), acrylic.corner_radius());
    let server = s.compositor.server().get::<ServerCompositionVisual>(acrylic.server()).unwrap();
    let content = server
        .content_as::<crate::rendering::composition::server::ServerCompositionExperimentalAcrylicVisual>()
        .expect("the server visual is an acrylic visual");
    assert_eq!(CornerRadius::uniform(4.0), content.props().corner_radius());
    s.assert_rects(&[Rect::new(5.0, 5.0, 30.0, 20.0), Rect::new(0.0, 0.0, 10.0, 10.0)]);
}

// --- geometry hit testing --------------------------------------------------------------

#[test]
fn geometry_hit_test_finds_intersecting_controls() {
    let s = CompositorCanvas::new();
    let inside = TestBorder::filled(100.0, 100.0, 50.0, 50.0);
    let outside = TestBorder::filled(600.0, 600.0, 50.0, 50.0);
    s.canvas.add(&inside);
    s.canvas.add(&outside);
    s.run_jobs();

    let geometry = RectangleGeometry::with_rect(Rect::new(90.0, 90.0, 100.0, 100.0)).upcast::<crate::media::Geometry>();
    let tested = s.renderer.hit_test_geometry(&geometry, &s.root, None);
    assert_eq!(1, tested.len());
    assert_eq!(inside.clone().upcast::<Visual>(), tested[0].visual_hit);

    let first = s.renderer.hit_test_first_geometry(&geometry, &s.root, None).expect("a visual is hit");
    assert_eq!(inside.upcast::<Visual>(), first.visual_hit);

    let nothing = RectangleGeometry::with_rect(Rect::new(300.0, 300.0, 10.0, 10.0)).upcast::<crate::media::Geometry>();
    assert!(s.renderer.hit_test_geometry(&nothing, &s.root, None).is_empty());
    assert!(s.renderer.hit_test_first_geometry(&nothing, &s.root, None).is_none());
}

// --- DrawingBrushPropagationTests -----------------------------------------------------

fn drawing_brush_border(brush: &Ref<DrawingBrush>) -> Ref<TestBorder> {
    let border = TestBorder::new();
    border.set_background(Some(brush.into()));
    border.set_bounds(Rect::new(30.0, 50.0, 20.0, 10.0));
    border
}

fn rectangle_drawing(brush: Rc<dyn IBrush>, geometry: &Ref<RectangleGeometry>) -> Ref<GeometryDrawing> {
    let drawing = GeometryDrawing::new();
    drawing.set_brush(Some(brush));
    drawing.set_geometry(geometry.clone().upcast::<Geometry>());
    drawing
}

#[test]
fn mutating_geometry_inside_drawing_brush_invalidates_consumer() {
    let s = CompositorCanvas::new();

    let geometry = RectangleGeometry::with_rect(Rect::new(0.0, 0.0, 20.0, 10.0));
    let brush = DrawingBrush::with_drawing(&rectangle_drawing(Brushes::red(), &geometry));
    s.canvas.add(&drawing_brush_border(&brush));
    s.run_jobs();
    s.events.rects.borrow_mut().clear();

    geometry.set_rect(Rect::new(0.0, 0.0, 30.0, 15.0));

    s.assert_rects(&[Rect::new(30.0, 50.0, 20.0, 10.0)]);
}

#[test]
fn replacing_drawing_invalidates_consumer() {
    let s = CompositorCanvas::new();

    let brush = DrawingBrush::with_drawing(&rectangle_drawing(
        Brushes::red(),
        &RectangleGeometry::with_rect(Rect::new(0.0, 0.0, 20.0, 10.0)),
    ));
    s.canvas.add(&drawing_brush_border(&brush));
    s.run_jobs();
    s.events.rects.borrow_mut().clear();

    brush.set_drawing(&rectangle_drawing(
        Brushes::blue(),
        &RectangleGeometry::with_rect(Rect::new(0.0, 0.0, 20.0, 10.0)),
    ));

    s.assert_rects(&[Rect::new(30.0, 50.0, 20.0, 10.0)]);
}

// --- scene brushes on a visual (not from upstream) --------------------------------------

#[test]
fn visual_brush_as_opacity_mask_is_a_server_side_scene_brush() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();

    // The visual of the brush is not part of the tree.
    let source = TestBorder::filled(0.0, 0.0, 8.0, 4.0);
    let mask = VisualBrush::with_visual(&source.clone().upcast::<Visual>());
    let border = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    border.set_opacity_mask(Some((&mask).into()));
    s.canvas.add(&border);
    s.run_jobs();

    let entries = log.entries();
    let position = |prefix: &str| entries.iter().position(|e| e.starts_with(prefix)).unwrap_or_else(|| panic!("{prefix}: {entries:?}"));
    let push_mask = position("PushOpacityMask brush");
    let draw = position("DrawRectangle Red none 0, 0, 20, 20");
    let pop_mask = position("PopOpacityMask");
    assert!(push_mask < draw && draw < pop_mask, "{entries:?}");

    // The mask of the server visual is the server-side counterpart of the
    // brush, with the rendering of the visual as its content.
    let content_of = |visual: &Ref<TestBorder>| {
        let mask = s.server_visual(visual).opacity_mask_brush().expect("the server visual has a mask");
        let content = mask.as_scene_brush().expect("a scene brush").create_content();
        (mask, content)
    };
    let (server_mask, content) = content_of(&border);
    let content = content.expect("the visual draws something");
    assert_eq!(content.rect(), Rect::new(0.0, 0.0, 8.0, 4.0));
    assert_eq!(server_mask.as_tile_brush().unwrap().stretch(), Stretch::Uniform);
    let content_log = crate::rendering::testing::DrawingLog::new();
    let mut context = crate::rendering::testing::MockDrawingContextImpl::new(content_log.clone());
    context.log_transforms = false;
    content.render(&mut context, None);
    assert!(
        content_log.entries().iter().any(|e| e == "DrawRectangle Red none 0, 0, 8, 4 shadows=0"),
        "{:?}",
        content_log.entries()
    );

    // A change of the brush records its content again and redraws what it
    // masks.
    s.events.rects.borrow_mut().clear();
    source.set_bounds(Rect::new(0.0, 0.0, 6.0, 6.0));
    mask.set_stretch(Stretch::Fill);
    s.assert_rects(&[Rect::new(10.0, 10.0, 20.0, 20.0)]);
    let (server_mask, content) = content_of(&border);
    assert_eq!(server_mask.as_tile_brush().unwrap().stretch(), Stretch::Fill);
    assert_eq!(content.expect("the visual draws something").rect(), Rect::new(0.0, 0.0, 6.0, 6.0));

    // Without a visual the brush has no content.
    mask.set_visual(None);
    s.run_jobs();
    assert!(content_of(&border).1.is_none());

    // Removing the mask releases the brush on the compositor.
    assert!(mask.is_on_compositor(&s.compositor));
    border.set_opacity_mask(None);
    s.run_jobs();
    assert!(!mask.is_on_compositor(&s.compositor));
    assert!(s.server_visual(&border).opacity_mask_brush().is_none());
}

#[test]
fn a_composition_brush_as_opacity_mask_stays_the_one_of_its_compositor() {
    let s = CompositorCanvas::new();
    let brush = s.compositor.create_solid_color_brush_with(Colors::GREEN);
    let border = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    border.set_opacity_mask(Some(brush.as_brush()));
    s.canvas.add(&border);
    s.run_jobs();

    // The mask is the server object of the brush, no copy of its values.
    let color = || {
        let mask = s.server_visual(&border).opacity_mask_brush().expect("the server visual has a mask");
        mask.as_solid_color_brush().expect("a brush of one color").color()
    };
    assert_eq!(color(), Colors::GREEN);
    let log = s.render_interface.log().clone();
    let masks = || log.entries().iter().filter(|entry| entry.starts_with("PushOpacityMask")).count();
    log.clear();
    brush.set_color(Colors::BLUE);
    s.run_jobs();
    assert_eq!(color(), Colors::BLUE);
    // What it masks is drawn again, though nothing else changed.
    assert_eq!(1, masks(), "{:?}", log.entries());

    // One of another compositor is refused, and the mask stays.
    let other_loop = ManualRenderLoop::new();
    let foreign = Compositor::with_scheduler(
        other_loop.clone(),
        None,
        true,
        &MediaContext::instance().scheduler(),
        Dispatcher::ui_thread(),
        None,
        None,
    );
    let other = foreign.create_solid_color_brush_with(Colors::RED).as_brush();
    let visual = ElementComposition::get_element_visual(&border).expect("the visual has one on the compositor");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| visual.set_opacity_mask(Some(other))));
    assert!(result.is_err());
    s.run_jobs();
    // No frame begins before every compositor of the thread has drawn the last one.
    other_loop.tick();
    s.run_jobs();
    assert_eq!(color(), Colors::BLUE);

    border.set_opacity_mask(None);
    s.run_jobs();
    assert!(s.server_visual(&border).opacity_mask_brush().is_none());

    // Nobody hears of a brush that masks nothing any more.
    log.clear();
    brush.set_color(Colors::GREEN);
    s.run_jobs();
    assert!(log.entries().is_empty(), "{:?}", log.entries());
}

#[test]
fn visual_brush_as_background_is_drawn_through_its_server_side_counterpart() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();

    let source = TestBorder::filled(0.0, 0.0, 8.0, 4.0);
    let brush = VisualBrush::with_visual(&source.clone().upcast::<Visual>());
    let border = TestBorder::new();
    border.set_background(Some((&brush).into()));
    border.set_bounds(Rect::new(30.0, 50.0, 20.0, 10.0));
    s.canvas.add(&border);
    s.run_jobs();
    assert!(log.entries().iter().any(|e| e == "DrawRectangle brush none 0, 0, 20, 10 shadows=0"), "{:?}", log.entries());
    assert!(brush.is_on_compositor(&s.compositor));

    s.events.rects.borrow_mut().clear();
    brush.set_opacity(0.5);
    s.assert_rects(&[Rect::new(30.0, 50.0, 20.0, 10.0)]);

    s.canvas.remove(&border);
    s.run_jobs();
    assert!(!brush.is_on_compositor(&s.compositor));
}

// --- serialization queue (not from upstream) ---------------------------------------------

struct InertServerObject;

impl super::server::IServerObject for InertServerObject {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn std::any::Any> {
        self
    }
}

type PrepareAction = Box<dyn FnOnce(&Compositor)>;

/// Something a compositor serializes: counts how often, and may run an
/// action when it is about to be serialized.
struct SerializationProbe {
    server: super::server::ServerObjectId,
    serialized: Rc<Cell<u32>>,
    on_prepare: RefCell<Option<PrepareAction>>,
}

impl SerializationProbe {
    fn new(compositor: &Compositor, serialized: &Rc<Cell<u32>>, on_prepare: Option<PrepareAction>) -> Rc<Self> {
        Rc::new(SerializationProbe {
            server: compositor.create_server_object(|_, _| Rc::new(InertServerObject)),
            serialized: serialized.clone(),
            on_prepare: RefCell::new(on_prepare),
        })
    }
}

impl super::ICompositorSerializable for SerializationProbe {
    fn try_get_server(&self, _c: &Compositor) -> Option<super::server::ServerObjectId> {
        Some(self.server)
    }

    fn prepare_serialization(&self, c: &Compositor) {
        let action = self.on_prepare.borrow_mut().take();
        if let Some(action) = action {
            action(c);
        }
    }

    fn serialize_changes(&self, _c: &Compositor, _writer: &mut super::transport::BatchStreamWriter<'_>) {
        self.serialized.set(self.serialized.get() + 1);
    }
}

#[test]
fn an_object_created_while_another_is_serialized_is_serialized_with_the_same_batch() {
    let s = CompositorCanvas::new();
    let (early, late) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));

    // The queue holds the only reference to each of the first objects: they
    // are released once they have been serialized. An object of the same
    // type created after that, while a later object is serialized, is likely
    // to be given the memory of one of them; it must not be taken for an
    // object that is queued already.
    for _ in 0..8 {
        s.compositor.register_for_serialization(SerializationProbe::new(&s.compositor, &early, None));
    }
    let late_counter = late.clone();
    let creating = SerializationProbe::new(
        &s.compositor,
        &early,
        Some(Box::new(move |c: &Compositor| {
            for _ in 0..8 {
                c.register_for_serialization(SerializationProbe::new(c, &late_counter, None));
            }
        })),
    );
    s.compositor.register_for_serialization(creating);

    s.compositor.commit();
    assert_eq!(9, early.get());
    assert_eq!(8, late.get());

    // The batch is applied: the server objects were created before use.
    s.run_jobs();
}

/// Port of `CompositionAnimationTests.ExpressionAnimation_Requeues_Target_When_Another_Animation_Is_Invalidated_During_Evaluation`.
#[test]
fn expression_animation_requeues_target_when_another_animation_is_invalidated_during_evaluation() {
    use super::ICompositionObjectAnimations;

    let s = CompositorCanvas::new();
    let border = TestBorder::filled(0.0, 0.0, 10.0, 10.0);
    s.canvas.add(&border);
    s.run_jobs();

    let visual = ElementComposition::get_element_visual(&border).unwrap();
    let opacity_animation = visual.compositor().create_expression_animation_with("this.Target.RotationAngle * 0.1");
    let rotation_animation = visual.compositor().create_expression_animation_with("this.Target.Offset.X * 0.5");

    visual.start_animation("Opacity", &*opacity_animation);
    visual.start_animation("RotationAngle", &*rotation_animation);

    s.run_jobs();
    visual.set_offset(Vector3D::new(100.0, 0.0, 0.0));
    s.run_jobs();

    let server = s.compositor.server().get::<ServerCompositionVisual>(visual.server()).unwrap();
    assert_eq!(50.0, server.rotation_angle());
    assert_eq!(5.0, server.opacity());
}

/// Not from upstream: an animation without an end needs no ticks while its visual is hidden, by itself or by one above it, and has the
/// value of its time when it is shown, by the application or by another animation (docs/porting/desktop-performance.md, 9.190).
#[test]
fn an_animation_without_an_end_needs_no_ticks_while_nobody_sees_it() {
    use super::ICompositionObjectAnimations;
    use crate::rendering::composition::animations::{AnimationIterationBehavior, ICompositionAnimation};

    let s = CompositorCanvas::new();
    let panel = TestBorder::filled(0.0, 0.0, 100.0, 100.0);
    let spinner = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    panel.add(&spinner);
    s.canvas.add(&panel);
    s.run_jobs();
    let server = s.compositor.server();
    let ticks = |most: usize| (0..most).take_while(|_| server.animations().need_next_tick()).map(|_| s.render_loop.tick()).count();

    let turns = s.compositor.create_scalar_key_frame_animation();
    turns.insert_key_frame(1.0, 6.0);
    turns.set_duration(std::time::Duration::from_secs(1));
    turns.set_iteration_behavior(AnimationIterationBehavior::Forever);
    let visual = ElementComposition::get_element_visual(&spinner).unwrap();
    visual.start_animation("RotationAngle", &*turns);
    s.run_jobs();
    assert_eq!(ticks(30), 30, "it is seen, and turns");

    let show_spinner = |is_shown: bool| spinner.set_is_visible(is_shown);
    let show_panel = |is_shown: bool| panel.set_is_visible(is_shown);
    let fade_panel = |is_shown: bool| panel.set_opacity(if is_shown { 1.0 } else { 0.0 });
    for show in [&show_spinner as &dyn Fn(bool), &show_panel, &fade_panel] {
        show(false);
        s.run_jobs();
        assert!(ticks(30) <= 2, "nobody sees it turn");
        assert_eq!(ticks(30), 0);
        // What else is drawn meanwhile brings its own ticks, and no more.
        s.canvas.invalidate_visual();
        s.run_jobs();
        assert!(ticks(30) <= 2);

        show(true);
        s.run_jobs();
        s.events.reset();
        assert_eq!(ticks(30), 30, "it is seen again");
        assert!(!s.events.rects.borrow().is_empty(), "and drawn");
    }

    // Shown by an animation: the one that turns had its turn in that tick before the panel was shown.
    let of_the_panel = ElementComposition::get_element_visual(&panel).unwrap();
    s.run_jobs();
    let short = std::time::Duration::from_millis(1);
    let shows = s.compositor.create_boolean_key_frame_animation();
    shows.insert_key_frame(0.5, false);
    shows.insert_key_frame(1.0, true);
    shows.set_duration(short);
    let fades_in = s.compositor.create_scalar_key_frame_animation();
    fades_in.insert_key_frame(0.99, 0.0);
    fades_in.insert_key_frame(1.0, 1.0);
    fades_in.set_duration(short);
    let animations: [(&str, &dyn ICompositionAnimation); 2] = [("Visible", &*shows), ("Opacity", &*fades_in)];
    for (property, animation) in animations {
        if property == "Visible" {
            of_the_panel.set_visible(false);
        } else {
            of_the_panel.set_opacity(0.0);
        }
        s.run_jobs();
        ticks(30);
        assert_eq!(ticks(30), 0, "{property}");
        of_the_panel.start_animation(property, animation);
        s.run_jobs();
        std::thread::sleep(2 * short);
        assert_eq!(ticks(30), 30, "{property}");
    }
}

/// What changes below a visual that is hidden or transparent, or in it, is not drawn, and is there when the visual is seen again (section
/// 9.190).
#[test]
fn what_changes_below_a_visual_that_shows_nothing_is_not_drawn_again() {
    let s = CompositorCanvas::new();
    let panel = TestBorder::layer(0.0, 0.0, 100.0, 100.0);
    let child = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    panel.add(&child);
    s.canvas.add(&panel);
    s.run_jobs();
    s.events.reset();
    let fade = |is_shown: bool| panel.set_opacity(if is_shown { 0.5 } else { 0.0 });
    let show = |is_shown: bool| panel.set_is_visible(is_shown);
    for shows in [&fade as &dyn Fn(bool), &show] {
        shows(false);
        s.assert_rects(&[Rect::new(0.0, 0.0, 100.0, 100.0)]);
        child.set_background(Some(Brushes::green()));
        s.assert_rects(&[]);
        child.set_bounds(Rect::new(50.0, 50.0, 20.0, 20.0));
        s.assert_rects(&[]);
        panel.remove(&child);
        s.assert_rects(&[]);
        panel.add(&child);
        s.assert_rects(&[]);
        shows(true);
        s.assert_rects(&[Rect::new(0.0, 0.0, 100.0, 100.0)]);
        child.set_background(Some(Brushes::red()));
        s.assert_rects(&[Rect::new(50.0, 50.0, 20.0, 20.0)]);
        child.set_bounds(Rect::new(10.0, 10.0, 20.0, 20.0));
        s.run_jobs();
        s.events.reset();
    }
}

/// Not from upstream: a custom visual receives the messages sent to it on
/// the render thread, draws through its handler, and its handler gets
/// animation frame updates while it asks for them.
#[test]
fn custom_visual_draws_through_its_handler() {
    use crate::media::immutable::ImmutableSolidColorBrush;
    use crate::media::{Colors, ImmediateDrawingContext};
    use crate::rendering::composition::{CompositionCustomVisualHandler, ICompositionCustomVisualHandler};
    use std::any::Any;

    #[derive(Default)]
    struct Handler {
        base: CompositionCustomVisualHandler,
        messages: RefCell<Vec<i32>>,
        frames: Cell<i32>,
        clip_contains: Cell<Option<bool>>,
        size: Cell<Option<Vector>>,
    }

    impl ICompositionCustomVisualHandler for Handler {
        fn handler_base(&self) -> &CompositionCustomVisualHandler {
            &self.base
        }

        fn on_message(&self, message: std::sync::Arc<dyn Any + Send + Sync>) {
            let value = *message.downcast_ref::<i32>().unwrap();
            self.messages.borrow_mut().push(value);
            if value == 1 {
                self.base.register_for_next_animation_frame_update();
            }
        }

        fn on_animation_frame_update(&self) {
            self.frames.set(self.frames.get() + 1);
            if self.frames.get() < 3 {
                self.base.register_for_next_animation_frame_update();
            }
            self.base.invalidate();
        }

        fn on_render(&self, drawing_context: &mut ImmediateDrawingContext<'_>) {
            self.clip_contains.set(Some(self.base.render_clip_contains(Point::new(1.0, 1.0))));
            let size = self.base.effective_size();
            self.size.set(Some(size));
            drawing_context.fill_rectangle(
                &ImmutableSolidColorBrush::new(Colors::GREEN),
                Rect::new(0.0, 0.0, size.x, size.y),
                0.0,
            );
        }
    }

    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let handler = Rc::new(Handler::default());
    // The tests run the server on their own thread and look at the handler:
    // the factory hands out the one made here.
    let server_handler = crate::utilities::ThreadBound::new(handler.clone());
    let visual = s
        .compositor
        .create_custom_visual(move || server_handler.into_inner() as Rc<dyn ICompositionCustomVisualHandler>);
    visual.set_size(Vector::new(20.0, 10.0));
    ElementComposition::set_element_child_visual(&s.canvas, Some((*visual).clone()));
    visual.send_handler_message(std::sync::Arc::new(1i32));
    visual.send_handler_message(std::sync::Arc::new(2i32));
    assert!(handler.messages.borrow().is_empty());
    s.run_jobs();

    assert_eq!(*handler.messages.borrow(), [1, 2]);
    assert_eq!(handler.size.get(), Some(Vector::new(20.0, 10.0)));
    assert_eq!(1, log.count("DrawRectangle Green"), "{:?}", log.entries());
    assert_eq!(handler.clip_contains.get(), Some(true));

    // The handler asked for frames: it gets them until it stops asking.
    for _ in 0..5 {
        s.run_jobs();
    }
    assert_eq!(handler.frames.get(), 3);
    assert!(!s.compositor.server().animations().need_next_tick());

    // The render APIs are only available while the handler draws.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        handler.base.render_clip_contains(Point::new(1.0, 1.0))
    }));
    assert!(result.is_err());
    // The other APIs are only available while the compositor renders.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler.base.effective_size()));
    assert!(result.is_err());
}

// --- Compositor.CreateCompositionVisualSnapshot --------------------------------------
//
// Not upstream tests: upstream covers the member in the headless rendering tests
// (`Should_Render_To_A_Compositor_Snapshot_Capture`), which need a rendering backend.

#[test]
fn create_composition_visual_snapshot_faults_for_a_visual_without_a_root() {
    let s = CompositorCanvas::new();
    let visual = s.compositor.create_container_visual();

    let task = s.compositor.create_composition_visual_snapshot(&visual, 1.0);

    assert!(task.is_faulted());
    assert_eq!(
        "the visual is not attached to a composition target",
        task.exception().expect("the task is faulted").to_string()
    );
}

#[test]
fn create_composition_visual_snapshot_completes_after_the_next_batch() {
    let s = CompositorCanvas::new();
    let control = TestBorder::filled(30.0, 50.0, 20.0, 10.0);
    s.canvas.add(&control);
    s.run_jobs();
    let visual = control.composition_visual().expect("the control is attached");

    let task = s.compositor.create_composition_visual_snapshot(&visual, 2.0);

    assert!(!task.is_completed());
    s.run_jobs();
    assert!(task.is_completed_successfully());
    assert!(matches!(task.take_result(), Some(Ok(_))));
}

// --- the life cycle of server object ids ---------------------------------------------
//
// Not from upstream, where a UI-thread object holds its server object: here
// it names it by an id, which is handed out again once the server has
// dropped the object.

impl CompositorCanvas {
    fn server_object(&self, id: super::server::ServerObjectId) -> Rc<ServerCompositionVisual> {
        self.compositor.server().get::<ServerCompositionVisual>(id).expect("the server visual exists")
    }
}

/// A composition target as a renderer makes one, over no surface.
fn bare_target(s: &CompositorCanvas) -> Rc<super::CompositionTarget> {
    s.compositor.create_composition_target(std::sync::Arc::new(Vec::new))
}

/// Disposes a target as a renderer does when its top level closes.
fn dispose_out_of_band(s: &CompositorCanvas, target: &super::CompositionTarget) {
    target.set_root(None);
    target.mark_disposed_out_of_band();
    MediaContext::instance().sync_dispose_composition_target(&s.compositor, target.server());
}

/// A top level that is closed before the compositor has committed: the
/// batch of the disposal overtakes the batch that would create the server
/// target. The target is created by the batch that disposes it, and keeps
/// its id until the UI-thread target is dropped.
#[test]
fn a_target_disposed_before_its_first_commit_is_created_disposed_and_keeps_its_id() {
    let s = CompositorCanvas::new();
    s.run_jobs();
    let baseline = s.compositor.server().object_count();

    let target = bare_target(&s);
    let id = target.server();
    assert!(s.compositor.server().get_object(id).is_none(), "the creation waits for a commit");

    dispose_out_of_band(&s, &target);

    let server_target = s.compositor.server().get::<ServerCompositionTarget>(id).expect("the disposal created the server target");
    assert!(server_target.is_disposed());
    assert_eq!(baseline + 1, s.compositor.server().object_count());

    // What is created while the target is alive gets other ids, and the
    // commit that follows does not create the target again.
    let visuals: Vec<_> = (0..4).map(|_| s.compositor.create_container_visual()).collect();
    assert!(visuals.iter().all(|visual| visual.server() != id));
    s.run_jobs();
    let with_visuals = s.compositor.server().object_count();
    let objects_of_a_visual = (with_visuals - baseline - 1) / 4;
    assert!(objects_of_a_visual >= 1);
    let same = s.compositor.server().get::<ServerCompositionTarget>(id).expect("the server target is kept");
    assert!(Rc::ptr_eq(&server_target, &same));
    drop((server_target, same));

    // The release rides on the batch after the drop; the id is handed out
    // for the batch after that one.
    drop(target);
    let before_release = s.compositor.create_container_visual();
    assert_ne!(id, before_release.server());
    s.run_jobs();
    assert!(s.compositor.server().get_object(id).is_none());
    assert_eq!(with_visuals - 1 + objects_of_a_visual, s.compositor.server().object_count());

    let _after_release = s.compositor.create_container_visual();
    s.run_jobs();
    assert_eq!(with_visuals - 1 + 2 * objects_of_a_visual, s.compositor.server().object_count());
    let reused = s.compositor.server().get_object(id).expect("the id is handed out again");
    assert!(reused.into_any_rc().downcast::<ServerCompositionTarget>().is_err());
}

/// A top level that was rendered and is closed: the server target is
/// disposed out of band and keeps its id until the UI-thread target is
/// dropped, so that nothing created meanwhile takes its place.
#[test]
fn a_target_disposed_out_of_band_keeps_its_id_until_it_is_dropped() {
    let s = CompositorCanvas::new();
    let target = bare_target(&s);
    let id = target.server();
    s.run_jobs();
    let baseline = s.compositor.server().object_count();
    let server_target = s.compositor.server().get::<ServerCompositionTarget>(id).expect("the commit created the server target");
    assert!(!server_target.is_disposed());

    dispose_out_of_band(&s, &target);
    assert!(server_target.is_disposed());
    drop(server_target);

    let visual = s.compositor.create_container_visual();
    assert_ne!(id, visual.server());
    s.run_jobs();
    let with_visual = s.compositor.server().object_count();
    assert!(with_visual > baseline);
    assert!(s.compositor.server().get::<ServerCompositionTarget>(id).is_some());

    drop(target);
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert!(s.compositor.server().get_object(id).is_none());
    assert_eq!(with_visual - 1, s.compositor.server().object_count());
}

/// A second window of a compositor, as the headless tests found it: a
/// target closed before its first commit, then a target that is shown.
#[test]
fn a_target_shown_after_another_one_was_closed_before_its_first_commit_is_created() {
    let s = CompositorCanvas::new();
    s.run_jobs();

    let closed = bare_target(&s);
    let closed_root = s.compositor.create_container_visual();
    closed.set_root(Some(closed_root.clone()));
    dispose_out_of_band(&s, &closed);
    drop((closed, closed_root));

    let shown = bare_target(&s);
    let shown_root = s.compositor.create_container_visual();
    shown.set_root(Some(shown_root.clone()));
    MediaContext::instance().immediate_render_requested(&s.compositor);
    s.run_jobs();

    let server_target = s.compositor.server().get::<ServerCompositionTarget>(shown.server()).expect("the second target exists");
    assert!(!server_target.is_disposed());
    assert!(s.compositor.server().get::<ServerCompositionVisual>(shown_root.server()).is_some());
    drop(server_target);
    dispose_out_of_band(&s, &shown);
}

/// An id is returned to the free list once, however often its release is
/// asked for: two objects never share one.
#[test]
fn an_id_released_twice_is_handed_out_once() {
    let s = CompositorCanvas::new();
    let visual = s.compositor.create_container_visual();
    let id = visual.server();
    s.run_jobs();

    s.compositor.dispose_on_next_batch(id);
    s.run_jobs();
    s.compositor.dispose_on_next_batch(id);
    s.run_jobs();
    // The drop of the UI-thread object asks for the release a third time.
    drop(visual);
    s.canvas.invalidate_visual();
    s.run_jobs();

    // An id that is in the free list twice goes to two of the objects
    // created next, and the server finds the second under an id in use.
    let visuals: Vec<_> = (0..4).map(|_| s.compositor.create_container_visual()).collect();
    s.run_jobs();
    let servers: Vec<_> = visuals.iter().map(|visual| s.server_object(visual.server())).collect();
    for (index, server) in servers.iter().enumerate() {
        assert!(servers[index + 1..].iter().all(|other| !Rc::ptr_eq(server, other)));
    }
}

// The tests of the WinUI visual building blocks use the fixture of this
// module.
#[path = "composition_winui_visual_tests.rs"]
mod composition_winui_visual_tests;

#[path = "composition_shape_tests.rs"]
mod composition_shape_tests;

#[path = "tree_history_tests.rs"]
mod tree_history_tests;
// The tests of the WinUI layer and redirect visuals, the nine-grid and mask
// brushes and the remaining visual members use the fixture of this module.
#[path = "composition_winui_layer_tests.rs"]
mod composition_winui_layer_tests;
// The tests of the WinUI shadows and lights (phase 5) use the fixture of
// this module.
#[path = "composition_light_tests.rs"]
mod composition_light_tests;
// The tests of the drop shadows of an alpha and of the Z of the offset
// (phase 7) use the fixture of this module.
#[path = "composition_shadow_tests.rs"]
mod composition_shadow_tests;
// The tests of the theme shadows of elements (phase 7) use the fixture of
// this module.
#[path = "composition_theme_shadow_tests.rs"]
mod composition_theme_shadow_tests;
// The tests of the WinUI effect and backdrop brushes and the effect of
// layer visuals use the fixture of this module.
#[path = "composition_winui_effect_tests.rs"]
mod composition_winui_effect_tests;

// The tests of the custom effects of `Visual.Effect` (#455) use the fixture
// of this module.
#[path = "composition_custom_effect_tests.rs"]
mod composition_custom_effect_tests;

// The tests of the WinUI materials (winui-materials.md) use the fixture of
// this module.
#[path = "composition_winui_material_tests.rs"]
mod composition_winui_material_tests;

// The tests of the backdrop effect of a visual use the fixture of this module.
#[path = "composition_backdrop_effect_tests.rs"]
mod composition_backdrop_effect_tests;

// The tests of the lighting and the effect graph of the composition port
// (winui-materials.md) use the fixture of this module.
#[path = "composition_winui_lighting_tests.rs"]
mod composition_winui_lighting_tests;

/// The prewarm of the GPU programs (#437): a registered graph is painted
/// through the painting of the effect brushes, so the drawing context makes
/// what a brush of the graph makes. For the acrylic material: the blur, the
/// luminosity and colour blend layers, and its two sources (the backdrop
/// and the noise) drawn as the stand-in image.
#[test]
fn the_prewarm_paints_an_effect_graph_through_the_effect_brushes() {
    use crate::platform::{AlphaFormat, IPlatformRenderInterface, PixelFormats};
    use crate::rendering::testing::{DrawingLog, MockDrawingContextImpl};

    let s = CompositorCanvas::new();
    let (effect, animatable) = crate::media::acrylic_effect(
        false,
        false,
        crate::media::Color::from_argb(38, 44, 44, 44),
        crate::media::Color::from_argb(245, 44, 44, 44),
        crate::media::Color::from_rgb(44, 44, 44),
    );
    let graph = Arc::new(super::effects::EffectGraph::load(&effect, &animatable).expect("the acrylic loads"));
    let stand_in = s.render_interface.load_bitmap_from_pixels(
        PixelFormats::RGBA8888,
        AlphaFormat::Premul,
        &[255u8; 16],
        PixelSize::new(2, 2),
        Vector::new(96.0, 96.0),
        8,
    );

    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.supports_effects = true;
    context.supports_layer_effects = true;
    super::brushes::paint_effect_graph_for_prewarm(
        s.compositor.server(),
        graph.clone(),
        Some(stand_in),
        &mut context,
        Rect::new(0.0, 0.0, 64.0, 64.0),
    );
    let entries = log.entries();
    assert_eq!(1, log.count("PushEffect"), "{entries:?}");
    assert_eq!(log.count("PushEffect"), log.count("PopEffect"), "{entries:?}");
    let blend = |mode: &str| entries.iter().filter(|e| e.starts_with("PushBlendLayer") && e.ends_with(mode)).count();
    assert_eq!((1, 1), (blend("Luminosity"), blend("Color")), "{entries:?}");
    assert_eq!(log.count("PushBlendLayer"), log.count("PopBlendLayer"), "{entries:?}");
    assert_eq!(log.count("PushLayer"), log.count("PopLayer"), "{entries:?}");
    assert_eq!(log.count("PushClip"), log.count("PopClip"), "{entries:?}");
    // The backdrop (inside the blur) and the noise.
    assert_eq!(2, log.count("DrawBitmap"), "{entries:?}");

    // Without a stand-in, the sources draw nothing; the rest is the same.
    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.supports_effects = true;
    context.supports_layer_effects = true;
    super::brushes::paint_effect_graph_for_prewarm(
        s.compositor.server(),
        graph,
        None,
        &mut context,
        Rect::new(0.0, 0.0, 64.0, 64.0),
    );
    assert_eq!(0, log.count("DrawBitmap"), "{:?}", log.entries());
    assert_eq!(1, log.count("PushEffect"), "{:?}", log.entries());
}

/// The prewarm of the GPU programs by the composition target (#437).
mod effect_prewarm_tests {
    use super::*;
    use crate::platform::surfaces::IPlatformRenderSurface;
    use crate::platform::{
        IDrawingContextImpl, IDrawingContextLayerImpl, IOptionalFeatureProvider, IPlatformGraphicsContext,
        IPlatformRenderInterfaceContext, IRenderTarget, RenderTargetDrawingContextProperties, RenderTargetProperties,
        RenderTargetSceneInfo,
    };
    use crate::rendering::testing::{DrawingLog, MockDrawingContextImpl, MockDrawingContextLayerImpl, MockRenderTarget};
    use std::any::{Any, TypeId};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A backend context whose render targets prewarm into a log of their
    /// own.
    struct PrewarmingContext {
        log: DrawingLog,
        prewarm_log: DrawingLog,
        answers: Arc<PrewarmAnswers>,
    }

    /// What a target answers when it is asked to prewarm: it draws, unless it puts it off so many times first or
    /// never prewarms.
    #[derive(Default)]
    struct PrewarmAnswers {
        asked: AtomicUsize,
        puts_off: usize,
        never: bool,
    }

    impl IOptionalFeatureProvider for PrewarmingContext {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IPlatformRenderInterfaceContext for PrewarmingContext {
        fn create_render_target(&self, _surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> Rc<dyn IRenderTarget> {
            Rc::new(PrewarmingTarget {
                inner: MockRenderTarget::new(self.log.clone()),
                prewarm_log: self.prewarm_log.clone(),
                answers: self.answers.clone(),
                is_put_off: Cell::new(false),
            })
        }

        fn create_offscreen_render_target(
            &self,
            pixel_size: PixelSize,
            _scaling: Vector,
            _enable_text_antialiasing: bool,
        ) -> Rc<dyn IDrawingContextLayerImpl> {
            Rc::new(MockDrawingContextLayerImpl::new(self.log.clone(), pixel_size))
        }

        fn is_lost(&self) -> bool {
            false
        }

        fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
            None
        }

        fn dispose(&self) {}
    }

    struct PrewarmingTarget {
        inner: Rc<MockRenderTarget>,
        prewarm_log: DrawingLog,
        answers: Arc<PrewarmAnswers>,
        is_put_off: Cell<bool>,
    }

    impl IRenderTarget for PrewarmingTarget {
        fn properties(&self) -> RenderTargetProperties {
            self.inner.properties()
        }

        fn create_drawing_context(
            &self,
            scene_info: &RenderTargetSceneInfo,
        ) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
            self.inner.create_drawing_context(scene_info)
        }

        fn prewarm(&self, scene_info: &RenderTargetSceneInfo, paint: &mut dyn FnMut(&mut dyn IDrawingContextImpl)) -> bool {
            let asked = self.answers.asked.fetch_add(1, Ordering::Relaxed);
            self.is_put_off.set(asked < self.answers.puts_off);
            if self.is_put_off.get() || self.answers.never {
                return false;
            }
            self.prewarm_log.push(format!("Prewarm {} {}", scene_info.size.width, scene_info.size.height));
            let mut context = MockDrawingContextImpl::new(self.prewarm_log.clone());
            context.supports_effects = true;
            context.supports_layer_effects = true;
            context.log_effects = true;
            paint(&mut context);
            true
        }

        fn is_prewarm_put_off(&self) -> bool {
            self.is_put_off.get()
        }

        fn dispose(&self) {
            self.inner.dispose();
        }
    }

    /// A canvas on such a target.
    fn canvas_with(prewarm_log: &DrawingLog, answers: &Arc<PrewarmAnswers>) -> CompositorCanvas {
        let (prewarm_log, answers) = (prewarm_log.clone(), answers.clone());
        CompositorCanvas::with_size_and_setup(Size::new(100.0, 100.0), move |render_interface| {
            render_interface.set_backend_context_factory(
                move |log: &DrawingLog, _graphics: Option<Rc<dyn IPlatformGraphicsContext>>| {
                    let context: Rc<dyn IPlatformRenderInterfaceContext> = Rc::new(PrewarmingContext {
                        log: log.clone(),
                        prewarm_log: prewarm_log.clone(),
                        answers: answers.clone(),
                    });
                    context
                },
            );
        })
    }

    /// How often such a target was asked and how often it drew the effect registered for the test, after its first frame and after each of the four
    /// that follow. One canvas at a time: a second one beside the first has the media context of the first, whose dispatcher is gone, and draws no
    /// frame.
    fn asked_in_five_frames(name: &str, color: crate::media::Color, answers: impl Fn() -> PrewarmAnswers) -> Vec<(usize, usize)> {
        use crate::rendering::composition::effects::{effect_prewarm_generation, register_effect_prewarm, ColorSourceEffect};
        let fill = format!("DrawRectangle {color}");
        register_effect_prewarm(name, ColorSourceEffect { name: "Fill".into(), color }, &[]).expect("a colour fill loads");
        loop {
            let generation = effect_prewarm_generation();
            let (log, answers) = (DrawingLog::new(), Arc::new(answers()));
            let s = canvas_with(&log, &answers);
            let child = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
            s.canvas.add(&child);
            let mut seen = vec![(answers.asked.load(Ordering::Relaxed), log.count(&fill))];
            for brush in [Brushes::blue(), Brushes::red(), Brushes::green(), Brushes::blue()] {
                child.set_background(Some(brush));
                s.run_jobs();
                seen.push((answers.asked.load(Ordering::Relaxed), log.count(&fill)));
            }
            // A test beside this one that registered an effect meanwhile had the target asked for that one too.
            if effect_prewarm_generation() == generation {
                return seen;
            }
        }
    }

    /// A target whose GPU programs compile when it is asked puts the prewarm off, and is asked again with each
    /// frame until it draws.
    #[test]
    fn a_target_that_puts_the_prewarm_off_is_asked_again_with_the_next_frame() {
        let name = "compositor_tests.a_target_that_puts_the_prewarm_off_is_asked_again_with_the_next_frame";
        let seen = asked_in_five_frames(name, crate::media::Color::from_rgb(1, 2, 4), || PrewarmAnswers { puts_off: 2, ..Default::default() });
        assert_eq!(vec![(1, 0), (2, 0), (3, 1), (3, 1), (3, 1)], seen);
    }

    #[test]
    fn a_target_that_never_prewarms_is_asked_once() {
        let name = "compositor_tests.a_target_that_never_prewarms_is_asked_once";
        let seen = asked_in_five_frames(name, crate::media::Color::from_rgb(1, 2, 5), || PrewarmAnswers { never: true, ..Default::default() });
        assert_eq!(vec![(1, 0); 5], seen);
    }

    #[test]
    fn a_target_prewarms_a_registered_effect_once_after_a_frame() {
        // A colour no other test registers.
        crate::rendering::composition::effects::register_effect_prewarm(
            "compositor_tests.a_target_prewarms_a_registered_effect_once_after_a_frame",
            crate::rendering::composition::effects::ColorSourceEffect {
                name: "Fill".into(),
                color: crate::media::Color::from_rgb(1, 2, 3),
            },
            &[],
        )
        .expect("a colour fill loads");
        let fill = "DrawRectangle #ff010203";

        let prewarm_log = DrawingLog::new();
        let shared = prewarm_log.clone();
        let s = CompositorCanvas::with_size_and_setup(Size::new(100.0, 100.0), move |render_interface| {
            render_interface.set_backend_context_factory(
                move |log: &DrawingLog, _graphics: Option<Rc<dyn IPlatformGraphicsContext>>| {
                    let context: Rc<dyn IPlatformRenderInterfaceContext> = Rc::new(PrewarmingContext {
                        log: log.clone(),
                        prewarm_log: shared.clone(),
                        answers: Arc::default(),
                    });
                    context
                },
            );
        });

        // The first frame was drawn: the effect is drawn once offscreen.
        assert_eq!(1, prewarm_log.count(fill), "{:?}", prewarm_log.entries());
        assert!(prewarm_log.count("Prewarm ") >= 1, "{:?}", prewarm_log.entries());
        // Not into the frames.
        assert_eq!(0, s.render_interface.log().count(fill), "{:?}", s.render_interface.log().entries());

        // The frames that follow do not draw it again.
        let child = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
        s.canvas.add(&child);
        s.run_jobs();
        child.set_background(Some(Brushes::blue()));
        s.run_jobs();
        assert_eq!(1, prewarm_log.count(fill), "{:?}", prewarm_log.entries());
        assert_eq!(0, s.render_interface.log().count(fill));
    }

    /// The custom effects FerroUI ships are prewarmed by the first frame of a
    /// composition target (#455, E9): each type of the library registers its
    /// graph or its runtime shader when the registry is first read, and the
    /// target draws each once offscreen after its first frame, as the render
    /// walk draws it: a runtime shader pushed as an effect of the drawing
    /// context at the value its type registered, a graph around the image as
    /// its layers (the colour matrices, the convolutions, the drop shadow of
    /// the glow). The frames that follow draw none of them again.
    #[test]
    fn a_target_prewarms_the_custom_effects_of_the_library_after_its_first_frame() {
        crate::media::effects::library::register_library_effects();
        let shaders = [
            "pixelate",
            "scanline",
            "spotlight",
            "dissolve-transition",
            "mask-transition",
            "pointer-spotlight",
            "reactive-grid",
            "water-ripple",
            "burning-flame",
        ];
        let graphs = ["tint", "grayscale", "sepia", "saturation", "brightness-contrast", "invert", "glow", "sharpen", "edge-detect"];
        let names = crate::rendering::composition::effects::effect_prewarm_names();
        for name in shaders.iter().chain(graphs.iter()) {
            assert!(names.contains(&format!("custom-effect:{name}")), "{name}: {names:?}");
        }

        let prewarm_log = DrawingLog::new();
        let shared = prewarm_log.clone();
        let s = CompositorCanvas::with_size_and_setup(Size::new(100.0, 100.0), move |render_interface| {
            render_interface.set_backend_context_factory(
                move |log: &DrawingLog, _graphics: Option<Rc<dyn IPlatformGraphicsContext>>| {
                    let context: Rc<dyn IPlatformRenderInterfaceContext> = Rc::new(PrewarmingContext {
                        log: log.clone(),
                        prewarm_log: shared.clone(),
                        answers: Arc::default(),
                    });
                    context
                },
            );
        });

        let pushed_shader = |log: &DrawingLog, name: &str| {
            let marker = format!(" shader {name}(");
            log.entries().iter().filter(|entry| entry.starts_with("PushEffect ") && entry.contains(&marker)).count()
        };
        let entries = prewarm_log.entries();
        for name in shaders {
            assert_eq!(1, pushed_shader(&prewarm_log, name), "{name}: {entries:?}");
        }
        // A graph is drawn at the values of its description: the colour
        // matrix layers of grayscale (a saturation of 0) and sepia (an
        // intensity of 1); the tint (white), the saturation (1) and the
        // linear transfers of brightness and contrast and of invert are the
        // identity there and draw no layer, a colour matrix layer being one
        // program whatever its matrix. Sharpen and edge detect are
        // convolution layers, the glow a drop shadow. Other effects
        // registered by the process add to these.
        assert!(prewarm_log.count("PushColorMatrixLayer") >= 2, "{entries:?}");
        assert!(prewarm_log.count("PushConvolveMatrixLayer") >= 2, "{entries:?}");
        assert!(entries.iter().any(|entry| entry.starts_with("PushEffect ") && entry.contains("drop-shadow(")), "{entries:?}");
        assert_eq!(prewarm_log.count("PushEffect"), prewarm_log.count("PopEffect"), "{entries:?}");
        assert_eq!(prewarm_log.count("PushColorMatrixLayer"), prewarm_log.count("PopColorMatrixLayer"), "{entries:?}");
        // Nothing of it into the frames.
        for name in shaders {
            assert_eq!(0, pushed_shader(s.render_interface.log(), name), "{name}");
        }

        // The frames that follow prewarm nothing again.
        let child = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
        s.canvas.add(&child);
        s.run_jobs();
        child.set_background(Some(Brushes::blue()));
        s.run_jobs();
        for name in shaders {
            assert_eq!(1, pushed_shader(&prewarm_log, name), "{name}");
        }
    }
}

/// Desktop-performance.md section 9.14: a visual invalidated whose drawing comes out the same
/// keeps its render data (not sent again), and the server still draws its area again.
#[test]
fn an_unchanged_drawing_is_not_sent_again_and_its_area_is_drawn_again() {
    let s = CompositorCanvas::new();
    let border = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    s.canvas.add(&border);
    s.run_jobs();
    let comp = border.composition_visual().expect("a composition visual");
    let draw_list = comp.draw_list().expect("a drawing");

    s.events.rects.borrow_mut().clear();
    border.invalidate_visual();
    s.run_jobs();
    let after = comp.draw_list().expect("a drawing");
    assert!(Rc::ptr_eq(&draw_list, &after), "the same render data");
    s.assert_rects(&[Rect::new(10.0, 10.0, 20.0, 20.0)]);

    // A different drawing is sent.
    border.set_background(Some(Brushes::blue()));
    s.run_jobs();
    let changed = comp.draw_list().expect("a drawing");
    assert!(!Rc::ptr_eq(&draw_list, &changed));
}

// --- composition visuals kept across a leave-and-return (desktop-performance.md, 9.32) -----

/// The composition visual of `visual` as the visual tree sees it: asking for it here does not
/// hand it out.
fn own_visual(visual: &Visual) -> Rc<super::CompositionVisual> {
    (*visual.own_composition_visual().expect("the visual is attached")).clone()
}

fn draw_list_of(visual: &Rc<super::CompositionVisual>) -> Option<Rc<super::drawing::CompositionRenderData>> {
    super::CompositionDrawListVisual::from_visual(visual).expect("a draw list visual").draw_list()
}

fn own_server_visual(s: &CompositorCanvas, visual: &Visual) -> Rc<ServerCompositionVisual> {
    let id = own_visual(visual).server();
    s.compositor.server().get::<ServerCompositionVisual>(id).expect("the server visual exists")
}

#[test]
fn visual_back_before_the_update_pass_keeps_its_composition_visuals() {
    let s = CompositorCanvas::new();
    let (control, child) = clipping_decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    let objects = s.compositor.server().object_count();
    let control_visual = own_visual(&control);
    let child_visual = own_visual(&child);
    let control_server = own_server_visual(&s, &control);
    let child_server = own_server_visual(&s, &child);

    // What a virtualizing panel does when it recycles a row: out of the tree and back.
    s.canvas.remove(&control);
    assert!(control.composition_visual_departed());
    assert!(child.composition_visual_departed());
    // A visual that is out of the tree has no composition visual, kept or not.
    assert!(control.composition_visual().is_none());
    assert!(child.composition_visual().is_none());
    s.canvas.add(&control);
    assert!(!control.composition_visual_departed());
    assert!(!child.composition_visual_departed());
    assert!(Rc::ptr_eq(&control_visual, &own_visual(&control)));
    assert!(Rc::ptr_eq(&child_visual, &own_visual(&child)));

    s.events.rects.borrow_mut().clear();
    s.run_jobs();
    assert!(Rc::ptr_eq(&control_visual, &own_visual(&control)));
    assert!(Rc::ptr_eq(&child_visual, &own_visual(&child)));
    assert!(Rc::ptr_eq(&control_server, &own_server_visual(&s, &control)));
    assert!(Rc::ptr_eq(&child_server, &own_server_visual(&s, &child)));
    assert!(Rc::ptr_eq(&child_visual.parent().unwrap(), &control_visual));
    assert!(Rc::ptr_eq(&control_visual.parent().unwrap(), &own_visual(&s.root)));
    assert!(draw_list_of(&child_visual).is_some());
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert_eq!(objects, s.compositor.server().object_count());
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
}

#[test]
fn visual_back_in_the_tree_is_synchronized_with_what_changed_meanwhile() {
    let s = CompositorCanvas::new();
    let (control, child) = clipping_decorator_with_child();
    s.canvas.add(&control);
    s.run_jobs();
    let control_visual = own_visual(&control);

    s.canvas.remove(&control);
    // Out of the tree: it moves, turns translucent, and its child changes its drawing.
    control.set_bounds(Rect::new(100.0, 100.0, 40.0, 30.0));
    control.set_opacity(0.5);
    child.set_background(Some(Brushes::blue()));
    s.canvas.add(&control);
    s.events.rects.borrow_mut().clear();
    // The place it was shown at and the place it is shown at now.
    s.assert_rects(&[Rect::new(40.0, 60.0, 20.0, 10.0), Rect::new(110.0, 110.0, 20.0, 10.0)]);

    assert!(Rc::ptr_eq(&control_visual, &own_visual(&control)));
    assert_eq!(0.5, own_server_visual(&s, &control).opacity());
    s.assert_hit_test(115.0, 115.0, None, &[&child]);
    s.assert_hit_test(45.0, 65.0, None, &[]);
}

#[test]
fn visual_not_back_by_the_update_pass_releases_its_composition_visuals() {
    let s = CompositorCanvas::new();
    s.run_jobs();
    let baseline = s.compositor.server().object_count();
    let (control, child) = clipping_decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    let control_visual = own_visual(&control);
    let child_visual = own_visual(&child);

    s.canvas.remove(&control);
    assert!(control.composition_visual_departed());
    s.events.rects.borrow_mut().clear();
    s.assert_rects(&[Rect::new(40.0, 60.0, 20.0, 10.0)]);

    assert!(!control.composition_visual_departed());
    assert!(!child.composition_visual_departed());
    assert!(control.own_composition_visual().is_none());
    assert!(child.own_composition_visual().is_none());
    assert!(control_visual.parent().is_none());
    assert!(child_visual.parent().is_none());
    assert_eq!(0, control_visual.children().count());
    assert!(draw_list_of(&child_visual).is_none());
    assert!(!child_visual.is_departed());

    drop((control_visual, child_visual));
    // The disposal of dropped objects rides on a later batch.
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert_eq!(baseline, s.compositor.server().object_count());

    // It is attached again later with composition visuals of its own.
    s.canvas.add(&control);
    s.run_jobs();
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
}

#[test]
fn composition_visuals_kept_for_a_dropped_visual_are_released() {
    let s = CompositorCanvas::new();
    s.run_jobs();
    let baseline = s.compositor.server().object_count();
    let (control, child) = clipping_decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    let control_visual = own_visual(&control);
    let child_visual = own_visual(&child);
    let weak_control = control.downgrade();
    let weak_child = child.downgrade();

    s.canvas.remove(&control);
    drop((control, child));
    // The renderer keeps the composition visuals, not the visuals.
    assert!(weak_control.upgrade().is_none());
    assert!(weak_child.upgrade().is_none());
    // Nothing is hit through what is kept for a visual that is gone.
    assert!(s.renderer.hit_test(Point::new(45.0, 65.0), &s.root, None).is_empty());
    s.run_jobs();

    assert!(control_visual.parent().is_none());
    assert_eq!(0, control_visual.children().count());
    assert!(child_visual.parent().is_none());
    assert!(draw_list_of(&child_visual).is_none());
    // The composition visual and its children no longer refer to each other.
    assert_eq!(1, Rc::strong_count(&child_visual));
    drop((control_visual, child_visual));
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert_eq!(baseline, s.compositor.server().object_count());
}

#[test]
fn composition_visual_handed_out_is_released_when_its_visual_leaves() {
    let s = CompositorCanvas::new();
    let (control, child) = clipping_decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    // Something asked for the composition visual of the child: it may hold it or have changed it.
    let handed_out = child.composition_visual().unwrap();
    let control_visual = own_visual(&control);

    s.canvas.remove(&control);
    assert!(control.composition_visual_departed());
    assert!(!child.composition_visual_departed());
    assert!(handed_out.draw_list().is_none());
    s.canvas.add(&control);
    s.run_jobs();

    // The parent kept its own; the child has a new one, as upstream.
    assert!(Rc::ptr_eq(&control_visual, &own_visual(&control)));
    assert!(!Rc::ptr_eq(&handed_out, &own_visual(&child)));
    assert!(handed_out.parent().is_none());
    assert_eq!(1, control_visual.children().count());
    assert!(Rc::ptr_eq(&control_visual.children().get(0), &own_visual(&child)));
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
}

#[test]
fn composition_visual_is_not_kept_with_a_child_visual_or_while_rendering_is_stopped() {
    let s = CompositorCanvas::new();
    let host = TestBorder::layer(0.0, 0.0, 20.0, 20.0);
    let plain = TestBorder::layer(30.0, 0.0, 20.0, 20.0);
    s.canvas.add(&host);
    s.canvas.add(&plain);
    s.run_jobs();
    let extra = s.compositor.create_solid_color_visual();
    host.set_child_composition_visual(Some((*extra).clone()));
    s.run_jobs();

    s.canvas.remove(&host);
    assert!(!host.composition_visual_departed());
    assert!(host.own_composition_visual().is_none());
    s.run_jobs();

    // No update pass runs while the renderer is stopped, so nothing is kept for one.
    s.renderer.stop();
    s.canvas.remove(&plain);
    assert!(!plain.composition_visual_departed());
    assert!(plain.own_composition_visual().is_none());
    s.renderer.start();
    s.run_jobs();

    // And what was kept when the renderer stops is released there.
    s.canvas.add(&plain);
    s.run_jobs();
    let plain_visual = own_visual(&plain);
    s.canvas.remove(&plain);
    assert!(plain.composition_visual_departed());
    s.renderer.stop();
    assert!(!plain.composition_visual_departed());
    assert!(plain.own_composition_visual().is_none());
    assert!(draw_list_of(&plain_visual).is_none());
    s.renderer.start();
}

#[test]
fn what_is_in_a_visual_that_the_first_frame_finds_hidden_is_drawn_when_it_is_shown() {
    let s = CompositorCanvas::before_the_first_frame(Size::new(200.0, 200.0));
    let panel = TestBorder::new();
    panel.set_bounds(Rect::new(20.0, 30.0, 100.0, 80.0));
    let inner = TestBorder::new();
    inner.set_bounds(Rect::new(0.0, 0.0, 100.0, 80.0));
    let child = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    inner.add(&child);
    panel.add(&inner);
    s.canvas.add(&panel);
    panel.set_is_visible(false);
    s.renderer.start();
    s.run_jobs();
    s.events.reset();

    panel.set_is_visible(true);
    s.assert_rects(&[Rect::new(30.0, 40.0, 20.0, 20.0)]);
}

#[test]
fn visual_out_of_the_tree_is_not_hit_through_what_is_kept_for_it() {
    let s = CompositorCanvas::new();
    let (control, child) = clipping_decorator_with_layer();
    let under = TestBorder::layer(30.0, 50.0, 40.0, 30.0);
    s.canvas.add(&under);
    s.canvas.add(&control);
    s.assert_hit_test(45.0, 65.0, None, &[&child, &under]);
    s.assert_hit_test_first(45.0, 65.0, None, Some(&child));

    s.canvas.remove(&control);
    // Before the update pass: the composition visuals of the control and its child are kept,
    // and are hit tested as released ones.
    assert!(child.composition_visual_departed());
    let hit = s.renderer.hit_test(Point::new(45.0, 65.0), &s.root, None);
    assert_eq!(vec![under.clone().upcast::<Visual>()], hit);
    let first = s.renderer.hit_test_first(Point::new(45.0, 65.0), &s.root, None);
    assert_eq!(Some(under.clone().upcast::<Visual>()), first);

    s.canvas.add(&control);
    s.assert_hit_test(45.0, 65.0, None, &[&child, &under]);
}

/// Moves `child` from one parent to another in one pass and reports what was invalidated.
fn move_between_parents(hand_out: bool) -> Vec<String> {
    let s = CompositorCanvas::new();
    // Each of the parents has a composition visual of its own (section 9.41).
    let from = TestBorder::new();
    from.layer.set(true);
    from.set_bounds(Rect::new(0.0, 0.0, 50.0, 50.0));
    from.set_clip_to_bounds(true);
    let to = TestBorder::new();
    to.layer.set(true);
    to.set_bounds(Rect::new(100.0, 0.0, 50.0, 50.0));
    to.set_clip_to_bounds(true);
    let child = TestBorder::layer(10.0, 10.0, 20.0, 20.0);
    let grandchild = TestBorder::layer(5.0, 5.0, 5.0, 5.0);
    grandchild.set_background(Some(Brushes::blue()));
    child.add(&grandchild);
    from.add(&child);
    s.canvas.add(&from);
    s.canvas.add(&to);
    s.run_jobs();
    if hand_out {
        let _ = child.composition_visual();
        let _ = grandchild.composition_visual();
    }
    let child_visual = own_visual(&child);

    s.events.rects.borrow_mut().clear();
    from.remove(&child);
    assert_eq!(!hand_out, child.composition_visual_departed());
    to.add(&child);
    s.run_jobs();

    assert_eq!(!hand_out, Rc::ptr_eq(&child_visual, &own_visual(&child)));
    assert_eq!(0, own_visual(&from).children().count());
    assert_eq!(1, own_visual(&to).children().count());
    assert!(Rc::ptr_eq(&own_visual(&child).parent().unwrap(), &own_visual(&to)));
    assert!(Rc::ptr_eq(&own_visual(&grandchild).parent().unwrap(), &own_visual(&child)));
    let server_children = own_server_visual(&s, &to).children().unwrap().list();
    assert_eq!(1, server_children.len());
    assert!(Rc::ptr_eq(&server_children[0], &own_server_visual(&s, &child)));
    assert!(own_server_visual(&s, &from).children().is_none_or(|children| children.list().is_empty()));

    let mut rects: Vec<String> = s.events.rects.borrow().iter().map(|r| r.to_string()).collect();
    rects.sort();
    rects.dedup();
    s.assert_hit_test(117.0, 17.0, None, &[&grandchild, &child]);
    s.assert_hit_test(17.0, 17.0, None, &[]);
    rects
}

#[test]
fn visual_moved_to_another_parent_in_one_pass_keeps_its_composition_visuals() {
    let kept = move_between_parents(false);
    let released = move_between_parents(true);
    // The same is invalidated whether the composition visuals were kept or made again: where
    // the child was and where it is.
    assert_eq!(released, kept);
    assert!(kept.contains(&Rect::new(10.0, 10.0, 20.0, 20.0).to_string()), "{kept:?}");
    assert!(kept.contains(&Rect::new(110.0, 10.0, 20.0, 20.0).to_string()), "{kept:?}");
}

/// What the compositor redraws for a visual that is under another parent, at another place,
/// with the composition visual it had: where it was and where it is, and not the place its
/// old bounds name under its new parent.
#[test]
fn visual_moved_to_another_parent_and_place_redraws_where_it_was_and_where_it_is() {
    let s = CompositorCanvas::new();
    let from = TestBorder::new();
    from.set_bounds(Rect::new(0.0, 0.0, 50.0, 50.0));
    let to = TestBorder::new();
    to.set_bounds(Rect::new(100.0, 200.0, 50.0, 50.0));
    let child = TestBorder::layer(10.0, 10.0, 20.0, 20.0);
    from.add(&child);
    s.canvas.add(&from);
    s.canvas.add(&to);
    s.run_jobs();
    let child_visual = own_visual(&child);

    s.events.rects.borrow_mut().clear();
    from.remove(&child);
    child.set_bounds(Rect::new(20.0, 5.0, 20.0, 20.0));
    to.add(&child);
    s.assert_rects(&[Rect::new(10.0, 10.0, 20.0, 20.0), Rect::new(120.0, 205.0, 20.0, 20.0)]);
    assert!(Rc::ptr_eq(&child_visual, &own_visual(&child)));
}

#[test]
fn child_removed_while_its_parent_is_out_of_the_tree_releases_its_composition_visual() {
    let s = CompositorCanvas::new();
    let (control, child) = clipping_decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    let control_visual = own_visual(&control);
    let child_visual = own_visual(&child);

    s.canvas.remove(&control);
    control.remove(&child);
    s.canvas.add(&control);
    s.events.rects.borrow_mut().clear();
    s.assert_rects(&[Rect::new(40.0, 60.0, 20.0, 10.0)]);

    assert!(Rc::ptr_eq(&control_visual, &own_visual(&control)));
    assert_eq!(0, control_visual.children().count());
    assert!(!child.composition_visual_departed());
    assert!(child.own_composition_visual().is_none());
    assert!(child_visual.parent().is_none());
    assert!(draw_list_of(&child_visual).is_none());
    s.assert_hit_test(45.0, 65.0, None, &[]);
}

#[test]
fn composition_visual_kept_for_one_compositor_is_not_used_with_another() {
    let s = CompositorCanvas::new();
    let control = TestBorder::layer(0.0, 0.0, 20.0, 20.0);
    s.canvas.add(&control);
    s.run_jobs();
    let kept = own_visual(&control);
    let other = Compositor::with_scheduler(
        ManualRenderLoop::new(),
        None,
        true,
        &MediaContext::instance().scheduler(),
        Dispatcher::ui_thread(),
        None,
        None,
    );

    s.canvas.remove(&control);
    assert!(control.composition_visual_departed());
    let created = control.attach_to_compositor(&other);
    assert!(!Rc::ptr_eq(&kept, &created));
    assert!(Rc::ptr_eq(created.compositor(), &other));
    assert!(!kept.is_departed());
    assert!(draw_list_of(&kept).is_none());
    control.detach_from_compositor();
    s.run_jobs();
}

/// A visual that leaves its tree, or ends a request it never made, is given no composition
/// extras: a visual without them is the one the synchronisation answers on its short paths.
#[test]
fn visual_that_leaves_its_tree_gains_no_composition_extras() {
    let s = CompositorCanvas::new();
    let (control, child) = clipping_decorator_with_child();
    s.canvas.add(&control);
    s.run_jobs();
    assert!(!control.has_composition_extras());

    s.canvas.remove(&control);
    s.run_jobs();
    assert!(!control.has_composition_extras());
    assert!(!child.has_composition_extras());

    control.remove_composition_hide_request();
    control.remove_composition_show_request();
    assert!(!control.has_composition_extras());
}

/// What is in an element that is kept visible after `IsVisible` became `false` is drawn as long
/// as the element is, whether it has a composition visual or is an item of the one above.
#[test]
fn what_is_in_a_visual_that_is_kept_visible_stays_drawn() {
    let s = CompositorCanvas::new();
    let (control, child) = clipping_decorator_with_child();
    s.canvas.add(&control);
    s.run_jobs();
    let item = child.composition_item().expect("the child is an item");
    assert!(item.is_visible() && child.is_drawn());

    control.set_is_visible(false);
    control.add_composition_show_request();
    control.add_composition_show_request();
    s.run_jobs();
    assert!(!child.is_effectively_visible() && child.is_drawn());
    assert!(child.composition_item().is_some_and(|item| item.is_visible() && item.has_data()));

    // What changes its own visibility meanwhile follows that.
    child.set_is_visible(false);
    assert!(!child.is_drawn());
    child.set_is_visible(true);
    assert!(child.is_drawn());

    // The requests are counted.
    control.remove_composition_show_request();
    assert!(child.is_drawn());
    control.remove_composition_show_request();
    s.run_jobs();
    assert!(!child.is_drawn());
    assert!(child.composition_item().is_none_or(|item| !item.is_visible()));

    control.set_is_visible(true);
    s.run_jobs();
    assert!(child.is_drawn());
    assert!(child.composition_item().is_some_and(|item| item.is_visible() && item.has_data()));
}

/// How many composition visuals a row costs when it is recycled (the counter check
/// `composition_work` of `scripts/perf/gate.py`; the counts are asserted with the feature
/// `perf-counters`): none is created for a row that is back in the same pass, the row that
/// stays out for an update pass has its own made again, and the row that is kept for a pool
/// stays out for as many passes as the pool has it and has none made.
#[test]
fn composition_work_of_a_row_taken_out_of_the_tree_and_put_back() {
    use crate::diagnostics::perf_counters::{self, PerfCounter};

    let s = CompositorCanvas::new();
    let (row, cell) = clipping_decorator_with_layer();
    s.canvas.add(&row);
    s.run_jobs();
    let objects = s.compositor.server().object_count();

    let before = perf_counters::snapshot();
    for _ in 0..8 {
        s.canvas.remove(&row);
        s.canvas.add(&row);
        s.run_jobs();
    }
    let work = perf_counters::snapshot().since(&before);
    assert_eq!(objects, s.compositor.server().object_count());
    assert!(cell.own_composition_visual().is_some());
    if perf_counters::ENABLED {
        assert_eq!(0, work.get(PerfCounter::CompositionVisualsCreated));
        assert_eq!(16, work.get(PerfCounter::CompositionVisualsKept));
    }

    let before = perf_counters::snapshot();
    s.canvas.remove(&row);
    s.run_jobs();
    s.canvas.add(&row);
    s.run_jobs();
    let work = perf_counters::snapshot().since(&before);
    assert_eq!(objects, s.compositor.server().object_count());
    if perf_counters::ENABLED {
        assert_eq!(2, work.get(PerfCounter::CompositionVisualsCreated));
        assert_eq!(0, work.get(PerfCounter::CompositionVisualsKept));
    }

    let before = perf_counters::snapshot();
    for _ in 0..8 {
        let kept = row.leave_tree_keeping_composition_visuals(|| s.canvas.remove(&row));
        for _ in 0..3 {
            s.canvas.invalidate_visual();
            s.run_jobs();
        }
        s.canvas.add(&row);
        drop(kept);
        s.run_jobs();
    }
    let work = perf_counters::snapshot().since(&before);
    assert_eq!(objects, s.compositor.server().object_count());
    if perf_counters::ENABLED {
        assert_eq!(0, work.get(PerfCounter::CompositionVisualsCreated));
        assert_eq!(16, work.get(PerfCounter::CompositionVisualsKept));
    }
}

// --- composition visuals kept for a pool (desktop-performance.md, 9.32) ---------------------

/// Takes `control` out of the canvas as a recycling panel takes a row out for its pool.
fn take_out_for_a_pool(s: &CompositorCanvas, control: &Ref<TestBorder>) -> Option<super::KeptCompositionVisuals> {
    control.leave_tree_keeping_composition_visuals(|| s.canvas.remove(control))
}

#[test]
fn visual_taken_out_for_a_pool_keeps_its_composition_visuals_across_update_passes() {
    let s = CompositorCanvas::new();
    let (control, child) = clipping_decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    let objects = s.compositor.server().object_count();
    let control_visual = own_visual(&control);
    let child_visual = own_visual(&child);
    let control_server = own_server_visual(&s, &control);
    let child_server = own_server_visual(&s, &child);

    let kept = take_out_for_a_pool(&s, &control).expect("the composition visuals are kept");
    assert_eq!(2, kept.len());
    assert!(!kept.is_empty());
    s.events.rects.borrow_mut().clear();
    // Where it was shown is redrawn, as for any visual that leaves.
    s.assert_rects(&[Rect::new(40.0, 60.0, 20.0, 10.0)]);
    for _ in 0..3 {
        s.canvas.invalidate_visual();
        s.run_jobs();
    }

    // Still kept after update passes, as a subtree that is in no tree: nothing shows it and
    // nothing is hit through it.
    assert!(control.composition_visual_departed());
    assert!(child.composition_visual_departed());
    assert!(control.composition_visual().is_none());
    assert!(control_visual.parent().is_none());
    assert_eq!(0, own_visual(&s.root).children().count());
    assert!(Rc::ptr_eq(&child_visual.parent().unwrap(), &control_visual));
    assert!(draw_list_of(&child_visual).is_some());
    assert_eq!(objects, s.compositor.server().object_count());
    s.assert_hit_test(45.0, 65.0, None, &[]);

    // Out of the pool: it changed there, and is shown with the composition visuals it had.
    control.set_bounds(Rect::new(100.0, 100.0, 40.0, 30.0));
    s.canvas.add(&control);
    kept.release();
    assert!(!control.composition_visual_departed());
    assert!(!child.composition_visual_departed());
    s.events.rects.borrow_mut().clear();
    s.assert_rects(&[Rect::new(110.0, 110.0, 20.0, 10.0)]);
    assert!(Rc::ptr_eq(&control_visual, &own_visual(&control)));
    assert!(Rc::ptr_eq(&child_visual, &own_visual(&child)));
    assert!(Rc::ptr_eq(&control_server, &own_server_visual(&s, &control)));
    assert!(Rc::ptr_eq(&child_server, &own_server_visual(&s, &child)));
    assert!(Rc::ptr_eq(&control_visual.parent().unwrap(), &own_visual(&s.root)));
    assert_eq!(objects, s.compositor.server().object_count());
    s.assert_hit_test(115.0, 115.0, None, &[&child]);
    s.assert_hit_test(45.0, 65.0, None, &[]);
}

#[test]
fn composition_visuals_kept_for_a_pool_are_released_by_what_holds_them() {
    let s = CompositorCanvas::new();
    s.run_jobs();
    let baseline = s.compositor.server().object_count();
    let (control, child) = clipping_decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    let control_visual = own_visual(&control);
    let child_visual = own_visual(&child);

    let kept = take_out_for_a_pool(&s, &control).expect("the composition visuals are kept");
    s.run_jobs();
    assert!(control.composition_visual_departed());

    // Dropping it is releasing it.
    drop(kept);
    assert!(!control.composition_visual_departed());
    assert!(!child.composition_visual_departed());
    assert!(control.own_composition_visual().is_none());
    assert!(child.own_composition_visual().is_none());
    assert!(child_visual.parent().is_none());
    assert_eq!(0, control_visual.children().count());
    assert!(draw_list_of(&child_visual).is_none());
    assert!(!child_visual.is_departed());
    drop((control_visual, child_visual));
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert_eq!(baseline, s.compositor.server().object_count());

    // It is attached again later with composition visuals of its own.
    s.canvas.add(&control);
    s.run_jobs();
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
}

#[test]
fn composition_visuals_kept_for_a_pool_outlive_no_visual() {
    let s = CompositorCanvas::new();
    s.run_jobs();
    let baseline = s.compositor.server().object_count();
    let (control, child) = clipping_decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    let child_visual = own_visual(&child);
    let weak_control = control.downgrade();

    let kept = take_out_for_a_pool(&s, &control).expect("the composition visuals are kept");
    s.run_jobs();
    drop((control, child));
    // What is kept refers to the composition visuals, not to the visuals.
    assert!(weak_control.upgrade().is_none());
    assert!(child_visual.is_departed());

    kept.release();
    assert!(!child_visual.is_departed());
    assert!(child_visual.parent().is_none());
    assert!(draw_list_of(&child_visual).is_none());
    s.canvas.invalidate_visual();
    s.run_jobs();
    // The composition visual and its parent no longer refer to each other.
    assert_eq!(1, Rc::strong_count(&child_visual));
    drop(child_visual);
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert_eq!(baseline, s.compositor.server().object_count());
}

#[test]
fn child_that_left_a_pooled_visual_releases_its_composition_visual_with_the_pool() {
    let s = CompositorCanvas::new();
    let (control, child) = clipping_decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    let control_visual = own_visual(&control);
    let child_visual = own_visual(&child);

    let kept = take_out_for_a_pool(&s, &control).expect("the composition visuals are kept");
    s.run_jobs();
    control.remove(&child);
    s.canvas.add(&control);
    drop(kept);
    s.run_jobs();

    assert!(Rc::ptr_eq(&control_visual, &own_visual(&control)));
    assert_eq!(0, control_visual.children().count());
    assert!(!child.composition_visual_departed());
    assert!(child.own_composition_visual().is_none());
    assert!(child_visual.parent().is_none());
    assert!(draw_list_of(&child_visual).is_none());
    s.assert_hit_test(45.0, 65.0, None, &[]);
}

#[test]
fn visuals_taken_out_inside_one_another_are_kept_by_the_innermost() {
    let s = CompositorCanvas::new();
    let first = TestBorder::layer(0.0, 0.0, 20.0, 20.0);
    let second = TestBorder::layer(30.0, 0.0, 20.0, 20.0);
    let third = TestBorder::layer(60.0, 0.0, 20.0, 20.0);
    for control in [&first, &second, &third] {
        s.canvas.add(control);
    }
    s.run_jobs();
    let second_visual = own_visual(&second);

    let mut inner = None;
    let outer = first.leave_tree_keeping_composition_visuals(|| {
        s.canvas.remove(&first);
        inner = take_out_for_a_pool(&s, &second);
        // The outer one goes on after the inner one.
        s.canvas.remove(&third);
    });
    assert_eq!(Some(2), outer.as_ref().map(super::KeptCompositionVisuals::len));
    assert_eq!(Some(1), inner.as_ref().map(super::KeptCompositionVisuals::len));
    s.run_jobs();

    drop(outer);
    assert!(!first.composition_visual_departed());
    assert!(!third.composition_visual_departed());
    assert!(second.composition_visual_departed());
    s.canvas.add(&second);
    drop(inner);
    s.run_jobs();
    assert!(Rc::ptr_eq(&second_visual, &own_visual(&second)));

    // After the scopes a visual that leaves is released in the next update pass again.
    s.canvas.remove(&second);
    assert!(second.composition_visual_departed());
    s.run_jobs();
    assert!(!second.composition_visual_departed());
    assert!(second.own_composition_visual().is_none());
}

#[test]
fn nothing_is_kept_for_a_pool_outside_of_a_tree_or_while_rendering_is_stopped() {
    let s = CompositorCanvas::new();
    let (control, child) = clipping_decorator_with_child();

    // In no tree: the departure runs, once, and nothing is kept.
    let mut runs = 0;
    assert!(control.leave_tree_keeping_composition_visuals(|| runs += 1).is_none());
    assert_eq!(1, runs);

    s.canvas.add(&control);
    s.run_jobs();
    s.renderer.stop();
    assert!(take_out_for_a_pool(&s, &control).is_none());
    assert!(!control.composition_visual_departed());
    assert!(control.own_composition_visual().is_none());
    assert!(child.own_composition_visual().is_none());
    s.renderer.start();

    // What a pool keeps is not released when rendering stops: the pool holds it, and the
    // visual is shown with it once it is back.
    s.canvas.add(&control);
    s.run_jobs();
    let control_visual = own_visual(&control);
    let kept = take_out_for_a_pool(&s, &control).expect("the composition visuals are kept");
    s.renderer.stop();
    assert!(control.composition_visual_departed());
    s.renderer.start();
    s.canvas.add(&control);
    drop(kept);
    s.run_jobs();
    assert!(Rc::ptr_eq(&control_visual, &own_visual(&control)));
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
}

#[test]
fn composition_visuals_kept_for_a_pool_are_not_used_by_a_disposed_renderer() {
    let s = CompositorCanvas::new();
    let (control, child) = clipping_decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    let child_visual = own_visual(&child);

    let kept = take_out_for_a_pool(&s, &control).expect("the composition visuals are kept");
    s.renderer.dispose();
    // The pool still decides: nothing is released behind it.
    assert!(child.composition_visual_departed());
    drop(kept);
    assert!(!child.composition_visual_departed());
    assert!(child.own_composition_visual().is_none());
    assert!(draw_list_of(&child_visual).is_none());
}

// --- layers that hold a frame back (desktop-performance.md, section 9.33) ---

/// The canvas with mock layers that hold a frame back, its log and its
/// server target.
fn canvas_with_held_frames() -> (CompositorCanvas, crate::rendering::testing::DrawingLog, Rc<ServerCompositionTarget>) {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let target = s
        .compositor
        .server()
        .get::<ServerCompositionTarget>(s.renderer.composition_target().server())
        .expect("the target of the renderer exists");
    log.hold_layer_frames_back(true);
    (s, log, target)
}

#[test]
fn a_frame_a_layer_holds_back_is_presented_by_the_tick_after() {
    let (s, log, target) = canvas_with_held_frames();
    assert!(!target.has_pending_frame());

    s.canvas.add(&TestBorder::filled(30.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    let batch = s.compositor.commit();
    log.clear();
    s.render_loop.tick();
    // The tick drew its frame into the layer and presented the one before.
    assert_eq!(1, log.count("Blit frame 0 of 1"), "{:?}", log.entries());
    assert_eq!(0, log.count("CompletePendingFrame"));
    assert!(target.has_pending_frame());
    assert!(batch.processed().is_completed());
    assert!(!batch.rendered().is_completed());

    // Nothing changes: the next tick presents the frame, and only then is
    // the batch rendered.
    log.clear();
    s.render_loop.tick();
    assert_eq!(vec!["CompletePendingFrame"], log.entries().into_iter().filter(|e| e.starts_with("Complete")).collect::<Vec<_>>());
    assert_eq!(1, log.count("Blit frame 1 of 1"), "{:?}", log.entries());
    assert_eq!(0, log.count("FillRectangle"), "the tick presents, it draws nothing: {:?}", log.entries());
    assert!(!target.has_pending_frame());
    assert!(batch.rendered().is_completed());

    // The stream has ended: the ticks that follow present nothing.
    log.clear();
    s.render_loop.tick();
    assert_eq!(0, log.count("Blit"), "{:?}", log.entries());
}

#[test]
fn the_batches_of_a_stream_of_held_frames_are_rendered_a_tick_later() {
    let (s, log, target) = canvas_with_held_frames();

    s.canvas.add(&TestBorder::filled(30.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    let first = s.compositor.commit();
    s.render_loop.tick();
    assert!(!first.rendered().is_completed());

    // The next frame of the stream presents the first one.
    s.canvas.add(&TestBorder::filled(130.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    let second = s.compositor.commit();
    log.clear();
    s.render_loop.tick();
    assert_eq!(1, log.count("Blit frame 1 of 2"), "{:?}", log.entries());
    assert_eq!(0, log.count("CompletePendingFrame"), "a tick that draws completes the frame before it by itself");
    assert!(first.rendered().is_completed());
    assert!(!second.rendered().is_completed());
    assert!(target.has_pending_frame());

    s.render_loop.tick();
    assert!(second.rendered().is_completed());
    assert!(!target.has_pending_frame());
}

#[test]
fn a_synchronous_render_presents_the_frame_a_layer_holds_back() {
    let (s, log, target) = canvas_with_held_frames();

    s.canvas.add(&TestBorder::filled(30.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    let batch = s.compositor.commit();
    log.clear();
    s.compositor.render_on_this_thread();
    let presented: Vec<String> =
        log.entries().into_iter().filter(|e| e.starts_with("Blit") || e.starts_with("Complete")).collect();
    assert_eq!(vec!["Blit frame 0 of 1", "CompletePendingFrame", "Blit frame 1 of 1"], presented);
    assert!(!target.has_pending_frame());
    assert!(batch.rendered().is_completed());
}

#[test]
fn no_batch_waits_for_a_held_frame_once_rendering_is_stopped() {
    let (s, _log, target) = canvas_with_held_frames();

    s.canvas.add(&TestBorder::filled(30.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    s.render_loop.tick();
    assert!(target.has_pending_frame());

    // No tick presents the frame any more: a batch is answered at once.
    s.compositor.server().stop_rendering();
    let batch = s.compositor.commit();
    s.render_loop.tick();
    assert!(batch.rendered().is_completed());
}

// --- a layer drawn ahead of its target (desktop-performance.md, section 9.51) ---------

/// [`canvas_with_held_frames`] over a target that lets its layer be drawn
/// before a drawing context of the target exists, after one frame that was
/// drawn and presented: the layer exists and holds nothing back.
fn canvas_with_a_layer_drawn_ahead() -> (CompositorCanvas, crate::rendering::testing::DrawingLog, Rc<ServerCompositionTarget>)
{
    let (s, log, target) = canvas_with_held_frames();
    log.draw_layers_ahead(true);
    s.canvas.add(&TestBorder::filled(30.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    s.compositor.commit();
    s.render_loop.tick();
    s.render_loop.tick();
    assert!(!target.has_pending_frame());
    log.clear();
    (s, log, target)
}

/// The places in the log of the first entry that starts with each prefix.
fn first_entries(log: &crate::rendering::testing::DrawingLog, prefixes: [&str; 2]) -> [usize; 2] {
    let entries = log.entries();
    prefixes.map(|prefix| {
        entries.iter().position(|e| e.starts_with(prefix)).unwrap_or_else(|| panic!("no {prefix} in {entries:?}"))
    })
}

#[test]
fn a_frame_drawn_into_a_layer_that_holds_nothing_asks_nothing_of_the_target() {
    let (s, log, target) = canvas_with_a_layer_drawn_ahead();

    s.canvas.add(&TestBorder::filled(130.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    let batch = s.compositor.commit();
    s.render_loop.tick();
    // The tick drew its frame into the layer, which holds it back: there is
    // nothing to present, and the target is not asked for a context (the
    // wait for the next drawable of a window).
    assert!(log.count("DrawRectangle") >= 1, "{:?}", log.entries());
    assert_eq!(0, log.count("TargetContext"), "{:?}", log.entries());
    assert_eq!(0, log.count("Blit"), "{:?}", log.entries());
    assert!(target.has_pending_frame());
    assert!(batch.processed().is_completed());
    assert!(!batch.rendered().is_completed());

    // The next tick presents the frame, as it does for a layer drawn inside
    // the context of the target.
    log.clear();
    s.render_loop.tick();
    let presented: Vec<String> = log
        .entries()
        .into_iter()
        .filter(|e| ["TargetContext", "CompletePendingFrame", "Blit"].iter().any(|prefix| e.starts_with(prefix)))
        .collect();
    assert_eq!(vec!["TargetContext", "CompletePendingFrame", "Blit frame 2 of 2"], presented, "{:?}", log.entries());
    assert_eq!(0, log.count("DrawRectangle"), "the tick presents, it draws nothing: {:?}", log.entries());
    assert!(!target.has_pending_frame());
    assert!(batch.rendered().is_completed());

    log.clear();
    s.render_loop.tick();
    assert_eq!(0, log.count("TargetContext") + log.count("Blit"), "{:?}", log.entries());
}

#[test]
fn a_layer_drawn_ahead_is_drawn_before_the_target_is_asked_for_a_context() {
    let (s, log, target) = canvas_with_a_layer_drawn_ahead();

    s.canvas.add(&TestBorder::filled(130.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    let first = s.compositor.commit();
    s.render_loop.tick();
    assert!(!first.rendered().is_completed());

    // The layer holds a frame: the next frame of the stream is drawn into
    // the layer, and only then is the target asked for the context that
    // presents the frame before.
    s.canvas.add(&TestBorder::filled(230.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    let second = s.compositor.commit();
    log.clear();
    s.render_loop.tick();
    let [drawn, asked] = first_entries(&log, ["DrawRectangle", "TargetContext"]);
    assert!(drawn < asked, "{:?}", log.entries());
    assert_eq!(1, log.count("TargetContext"));
    assert_eq!(1, log.count("Blit frame 2 of 3"), "{:?}", log.entries());
    assert_eq!(0, log.count("CompletePendingFrame"));
    assert!(first.rendered().is_completed());
    assert!(!second.rendered().is_completed());
    assert!(target.has_pending_frame());

    log.clear();
    s.render_loop.tick();
    assert_eq!(1, log.count("Blit frame 3 of 3"), "{:?}", log.entries());
    assert!(second.rendered().is_completed());
    assert!(!target.has_pending_frame());
}

#[test]
fn a_layer_is_drawn_ahead_only_while_the_batches_miss_display_frames() {
    let (s, log, _target) = canvas_with_held_frames();
    log.draw_layers_ahead(true);
    let frame = |index: u32| {
        s.canvas.add(&TestBorder::filled(10.0 + f64::from(index % 20) * 10.0, 50.0, 20.0, 10.0));
        Dispatcher::ui_thread().run_jobs(None);
        s.compositor.commit();
        log.clear();
        s.render_loop.tick();
    };

    // A stream of batches that misses no tick: each frame is drawn inside
    // the context of the target, which presents the frame before it.
    for index in 0..4 {
        frame(index);
        let [asked, drawn] = first_entries(&log, ["TargetContext", "DrawRectangle"]);
        assert!(asked < drawn, "frame {index}: {:?}", log.entries());
    }

    // A tick without a batch presents the frame the layer held back: the
    // stream missed a display frame, and its next frames are drawn ahead.
    log.clear();
    s.render_loop.tick();
    assert_eq!(1, log.count("CompletePendingFrame"), "{:?}", log.entries());
    frame(4);
    assert_eq!(0, log.count("TargetContext"), "the layer held nothing: {:?}", log.entries());
    for index in 1..super::server::DRAW_AHEAD_TICKS {
        frame(4 + index);
        let [drawn, asked] = first_entries(&log, ["DrawRectangle", "TargetContext"]);
        assert!(drawn < asked, "frame {index} after the missed one: {:?}", log.entries());
    }

    // That many ticks later the stream has kept the rhythm of the display,
    // and its frames are drawn inside the context of the target again.
    frame(4 + super::server::DRAW_AHEAD_TICKS);
    let [asked, drawn] = first_entries(&log, ["TargetContext", "DrawRectangle"]);
    assert!(asked < drawn, "{:?}", log.entries());
}

#[test]
fn a_layer_that_does_not_ask_for_it_is_drawn_inside_the_context_of_the_target() {
    // The target allows it, the layer holds no frame back and does not ask.
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    log.draw_layers_ahead(true);
    s.canvas.add(&TestBorder::filled(30.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    s.render_loop.tick();

    s.canvas.add(&TestBorder::filled(130.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    log.clear();
    s.render_loop.tick();
    let [asked, drawn] = first_entries(&log, ["TargetContext", "DrawRectangle"]);
    assert!(asked < drawn, "{:?}", log.entries());
    assert_eq!(1, log.count("Blit"), "{:?}", log.entries());
}

#[test]
fn a_frame_drawn_ahead_is_presented_once_a_target_that_was_not_ready_is() {
    let (s, log, target) = canvas_with_a_layer_drawn_ahead();

    s.canvas.add(&TestBorder::filled(130.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    let first = s.compositor.commit();
    s.render_loop.tick();

    // The frame is in the layer when the target answers that it is not
    // ready: nothing is presented, and the frame is not drawn again.
    s.canvas.add(&TestBorder::filled(230.0, 50.0, 20.0, 10.0));
    Dispatcher::ui_thread().run_jobs(None);
    let second = s.compositor.commit();
    log.leave_targets_not_ready(true);
    log.clear();
    s.render_loop.tick();
    assert!(log.count("DrawRectangle") >= 1, "{:?}", log.entries());
    assert_eq!(1, log.count("TargetNotReady"), "{:?}", log.entries());
    assert_eq!(0, log.count("Blit"), "{:?}", log.entries());
    assert!(target.is_waiting_for_ready_render_target());
    assert!(target.has_pending_frame());

    log.leave_targets_not_ready(false);
    log.clear();
    s.render_loop.tick();
    assert_eq!(0, log.count("DrawRectangle"), "{:?}", log.entries());
    assert_eq!(1, log.count("Blit frame 3 of 3"), "{:?}", log.entries());
    assert!(!target.has_pending_frame());
    assert!(first.rendered().is_completed());
    assert!(second.rendered().is_completed());
}

// --- the rarely set properties of a visual (not from upstream) ------------------------

/// The properties of a visual that few visuals set are in a second block,
/// which a visual of an element that is only placed and drawn never makes,
/// on either side.
#[test]
fn a_visual_that_sets_no_rare_property_has_no_second_block() {
    let s = CompositorCanvas::new();
    let border = TestBorder::filled(10.0, 20.0, 100.0, 50.0);
    s.canvas.add(&border);
    s.run_jobs();

    let visual = border.composition_visual().expect("the border is attached");
    assert!(!visual.visual_props().has_rare_properties());
    assert!(!s.server_visual(&border).visual_props().has_rare_properties());

    // A read without the block is the value the property is made with.
    assert_eq!(visual.scale(), Vector3D::new(1.0, 1.0, 1.0));
    assert_eq!(visual.transform_matrix(), Matrix::IDENTITY);
    assert_eq!(visual.rotation_angle(), 0.0);
    assert!(visual.clip().is_none());
    let server = s.server_visual(&border);
    assert_eq!(server.visual_props().scale(), Vector3D::new(1.0, 1.0, 1.0));
    assert_eq!(server.visual_props().transform_matrix(), Matrix::IDENTITY);
}

/// A write of the value a rare property is made with does not make the
/// block: the synchronization of an element writes its clip and its
/// transform whether they changed or not.
#[test]
fn a_write_of_the_initial_value_of_a_rare_property_makes_no_second_block() {
    let s = CompositorCanvas::new();
    let border = TestBorder::filled(10.0, 20.0, 100.0, 50.0);
    s.canvas.add(&border);
    s.run_jobs();

    let visual = border.composition_visual().expect("the border is attached");
    visual.set_scale(Vector3D::new(1.0, 1.0, 1.0));
    visual.set_transform_matrix(Matrix::IDENTITY);
    visual.set_rotation_angle(0.0);
    visual.set_clip(None);
    s.run_jobs();

    assert!(!visual.visual_props().has_rare_properties());
    assert!(!s.server_visual(&border).visual_props().has_rare_properties());
}

/// A rare property that is given another value is read back as that value on
/// both sides, and keeps what it is given after that, the initial value
/// included.
#[test]
fn a_rare_property_that_is_set_is_kept_on_both_sides() {
    let s = CompositorCanvas::new();
    let border = TestBorder::filled(10.0, 20.0, 100.0, 50.0);
    s.canvas.add(&border);
    s.run_jobs();

    let visual = border.composition_visual().expect("the border is attached");
    visual.set_scale(Vector3D::new(2.0, 3.0, 1.0));
    visual.set_rotation_angle(0.5);
    s.run_jobs();

    assert!(visual.visual_props().has_rare_properties());
    assert_eq!(visual.scale(), Vector3D::new(2.0, 3.0, 1.0));
    assert_eq!(visual.rotation_angle(), 0.5);
    // The properties of the block that were not set are as they are made.
    assert_eq!(visual.transform_matrix(), Matrix::IDENTITY);
    assert_eq!(visual.rotation_axis(), Vector3D::new(0.0, 0.0, 1.0));

    let server = s.server_visual(&border);
    assert!(server.visual_props().has_rare_properties());
    assert_eq!(server.visual_props().scale(), Vector3D::new(2.0, 3.0, 1.0));
    assert_eq!(server.visual_props().rotation_angle(), 0.5);
    assert_eq!(server.visual_props().transform_matrix(), Matrix::IDENTITY);

    visual.set_scale(Vector3D::new(1.0, 1.0, 1.0));
    s.run_jobs();
    assert_eq!(visual.scale(), Vector3D::new(1.0, 1.0, 1.0));
    assert_eq!(s.server_visual(&border).visual_props().scale(), Vector3D::new(1.0, 1.0, 1.0));
}

// --- composition visuals on demand (desktop-performance.md, 9.41) --------------------------

/// The composition visual `visual` is a child of.
fn composition_parent(visual: &Visual) -> Rc<super::CompositionVisual> {
    own_visual(visual).parent().expect("the composition visual is in the composition tree")
}

#[test]
fn a_visual_that_draws_nothing_and_sets_nothing_has_no_composition_visual() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();

    assert!(s.root.has_composition_visual(), "the root has one");
    assert!(!s.canvas.has_composition_visual());
    assert!(!control.has_composition_visual());
    // What draws is shown by the nearest visual above it that has a composition visual, at its
    // place in it.
    assert!(Rc::ptr_eq(&composition_parent(&child), &own_visual(&s.root)));
    assert_eq!(Vector3D::new(40.0, 60.0, 0.0), own_visual(&child).offset());
    assert_eq!(1, own_visual(&s.root).children().count());
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
    s.assert_hit_test(35.0, 55.0, None, &[]);
}

#[test]
fn a_visual_gets_its_composition_visual_when_it_sets_what_the_compositor_applies() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();

    control.set_opacity(0.5);
    s.run_jobs();
    assert!(control.has_composition_visual());
    assert_eq!(0.5, own_visual(&control).opacity());
    assert!(Rc::ptr_eq(&composition_parent(&child), &own_visual(&control)));
    assert_eq!(Vector3D::new(10.0, 10.0, 0.0), own_visual(&child).offset());

    // One that sets it before it is shown has it from its first pass.
    let (clipping, inner) = clipping_decorator_with_layer();
    s.canvas.add(&clipping);
    s.run_jobs();
    assert!(clipping.has_composition_visual());
    assert!(Rc::ptr_eq(&composition_parent(&inner), &own_visual(&clipping)));

    // Hidden, it hides what is under it. Its visibility is not something it needs a
    // composition visual of its own for: what is under it follows its effective visibility.
    let (hidden, covered) = decorator_with_layer();
    hidden.set_bounds(Rect::new(200.0, 200.0, 40.0, 30.0));
    s.canvas.add(&hidden);
    s.assert_hit_test(215.0, 215.0, None, &[&covered]);
    hidden.set_is_visible(false);
    s.assert_hit_test(215.0, 215.0, None, &[]);
    assert!(!hidden.has_composition_visual());
    assert!(!own_visual(&covered).visible());
}

#[test]
fn asking_for_the_composition_visual_creates_it_in_its_place() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    assert!(!control.has_composition_visual());

    // Before any pass: it is where it would be had the visual had it all along, and so is
    // that of its visual parent, which what is read from it (`Parent`, `Offset`) describes.
    let control_visual: Rc<super::CompositionVisual> = (*control.composition_visual().expect("in a tree")).clone();
    // What is under it is hit as it was, before a frame is rendered with the new ones.
    assert_eq!(vec![child.clone().upcast::<Visual>()], s.renderer.hit_test(Point::new(45.0, 65.0), &s.root, None));
    assert_eq!(Some(child.clone().upcast::<Visual>()), s.renderer.hit_test_first(Point::new(45.0, 65.0), &s.root, None));
    assert_eq!(vec![child.clone().upcast::<Visual>()], s.renderer.hit_test(Point::new(15.0, 15.0), &control, None));
    assert_eq!(Some(child.clone().upcast::<Visual>()), s.renderer.hit_test_first(Point::new(15.0, 15.0), &control, None));
    assert!(s.renderer.hit_test(Point::new(35.0, 55.0), &s.root, None).is_empty());
    assert!(s.canvas.has_composition_visual());
    assert!(Rc::ptr_eq(&composition_parent(&control), &own_visual(&s.canvas)));
    assert!(Rc::ptr_eq(&composition_parent(&s.canvas), &own_visual(&s.root)));
    assert!(Rc::ptr_eq(&composition_parent(&child), &control_visual));
    assert_eq!(Vector3D::new(30.0, 50.0, 0.0), control_visual.offset());
    assert_eq!(Vector3D::new(10.0, 10.0, 0.0), own_visual(&child).offset());
    assert_eq!(1, own_visual(&s.root).children().count());

    s.events.rects.borrow_mut().clear();
    s.run_jobs();
    assert!(Rc::ptr_eq(&control_visual, &own_visual(&control)));
    s.assert_hit_test(45.0, 65.0, None, &[&child]);

    // One asked for before the first pass of its visual is placed by that pass.
    let (early, inner) = decorator_with_layer();
    early.set_bounds(Rect::new(200.0, 200.0, 40.0, 30.0));
    s.canvas.add(&early);
    let early_visual: Rc<super::CompositionVisual> = (*early.composition_visual().expect("in a tree")).clone();
    s.run_jobs();
    assert!(Rc::ptr_eq(&early_visual, &own_visual(&early)));
    assert!(Rc::ptr_eq(&composition_parent(&early), &own_visual(&s.canvas)));
    assert!(Rc::ptr_eq(&composition_parent(&inner), &early_visual));
    assert_eq!(Vector3D::new(200.0, 200.0, 0.0), early_visual.offset());
    s.assert_hit_test(215.0, 215.0, None, &[&inner]);
}

#[test]
fn what_is_under_a_new_composition_visual_is_hit_before_the_first_frame_with_it() {
    let s = CompositorCanvas::new();
    let outer = TestBorder::new();
    outer.set_bounds(Rect::new(100.0, 100.0, 200.0, 200.0));
    let (control, child) = decorator_with_child();
    outer.add(&control);
    s.canvas.add(&outer);
    // Enough children for the hit test index of the visual that shows them.
    for index in 0..40 {
        s.canvas.add(&TestBorder::filled(400.0 + 10.0 * f64::from(index), 0.0, 5.0, 5.0));
    }
    s.run_jobs();
    assert!(!control.has_composition_visual());
    assert!(!outer.has_composition_visual());
    s.assert_hit_test(145.0, 165.0, None, &[&child]);

    // In the last frame the child was shown by the visual above the two: a hit test reads that
    // frame, and finds the child through the two new ones until a frame has them.
    let hit = vec![child.clone().upcast::<Visual>()];
    let first = Some(child.clone().upcast::<Visual>());
    let _control_visual = control.composition_visual().expect("in a tree");
    assert!(control.has_composition_visual());
    assert!(outer.has_composition_visual());
    assert_eq!(hit, s.renderer.hit_test(Point::new(145.0, 165.0), &s.root, None));
    assert_eq!(first, s.renderer.hit_test_first(Point::new(145.0, 165.0), &s.root, None));
    assert_eq!(hit, s.renderer.hit_test(Point::new(45.0, 65.0), &outer, None));
    assert_eq!(first, s.renderer.hit_test_first(Point::new(45.0, 65.0), &outer, None));
    assert_eq!(hit, s.renderer.hit_test(Point::new(15.0, 15.0), &control, None));
    assert_eq!(first, s.renderer.hit_test_first(Point::new(15.0, 15.0), &control, None));
    // The two draw nothing, and the filter is asked for them as before.
    assert!(s.renderer.hit_test(Point::new(135.0, 155.0), &s.root, None).is_empty());
    let control_as_visual: Ref<Visual> = control.clone().upcast();
    let not_the_control = move |visual: &Visual| !std::ptr::eq(visual, &*control_as_visual);
    assert!(s.renderer.hit_test(Point::new(145.0, 165.0), &s.root, Some(&not_the_control)).is_empty());

    // With the frame, they are hit as every other.
    s.run_jobs();
    assert_eq!(hit, s.renderer.hit_test(Point::new(145.0, 165.0), &s.root, None));
    assert_eq!(first, s.renderer.hit_test_first(Point::new(145.0, 165.0), &s.root, None));
    assert_eq!(hit, s.renderer.hit_test(Point::new(15.0, 15.0), &control, None));
    assert_eq!(first, s.renderer.hit_test_first(Point::new(15.0, 15.0), &control, None));
}

#[test]
fn an_adorner_follows_a_visual_that_has_no_composition_visual() {
    // As a window has them: the holder of the content and of the layer above it.
    let s = CompositorCanvas::new();
    let outer = TestBorder::new();
    outer.set_bounds(Rect::new(100.0, 100.0, 200.0, 200.0));
    let (control, child) = decorator_with_child();
    outer.add(&control);
    let layer = TestBorder::new();
    layer.set_bounds(Rect::new(0.0, 0.0, 1000.0, 1000.0));
    let adorner = TestBorder::filled(0.0, 0.0, 5.0, 5.0);
    layer.add(&adorner);
    s.canvas.add(&outer);
    s.canvas.add(&layer);
    s.run_jobs();
    adorner.adorn(Some(&control), true);
    s.run_jobs();
    assert!(!control.has_composition_visual() && !outer.has_composition_visual());
    let above = own_visual(&adorner);
    let place = || {
        let server = s.compositor.server().get::<ServerCompositionVisual>(above.server()).expect("the adorner is shown");
        let transform = server.own_transform().expect("it follows the control");
        (transform.m11, transform.m31, transform.m32)
    };
    assert_eq!((1.0, 130.0, 150.0), place());

    // Where what is above the control moves, it is another place in the same composition visual.
    outer.set_bounds(Rect::new(110.0, 120.0, 200.0, 200.0));
    s.run_jobs();
    assert_eq!((1.0, 140.0, 170.0), place());
    s.assert_hit_test(155.0, 185.0, None, &[&child]);

    // What is above it is given a composition visual, and nobody hears of that but the renderer.
    outer.set_opacity(0.5);
    s.run_jobs();
    assert!(outer.has_composition_visual() && !control.has_composition_visual());
    assert_eq!((1.0, 140.0, 170.0), place());
    outer.set_opacity(1.0);

    // Who asks for the adorned visual gets the composition visual of the control, with the offset and the parent the visual tree has, and the adorner is where
    // it is moved to.
    let asked = above.adorned_visual().expect("it follows the control");
    assert!(Rc::ptr_eq(&own_visual(&control), &asked));
    s.run_jobs();
    assert_eq!(Vector3D::new(30.0, 50.0, 0.0), asked.offset());
    assert!(Rc::ptr_eq(&composition_parent(&control), &own_visual(&outer)));
    assert_eq!((1.0, 140.0, 170.0), place());
    asked.set_offset(Vector3D::new(31.0, 52.0, 0.0));
    s.run_jobs();
    assert_eq!((1.0, 141.0, 172.0), place());

    // Over a visual that left the tree nothing is shown.
    outer.remove(&control);
    s.run_jobs();
    assert_eq!((0.0, 0.0, 0.0), place());
    outer.add(&control);
    s.run_jobs();
    assert!(!control.has_composition_visual());
    assert_eq!((1.0, 140.0, 170.0), place());
    assert!(s.renderer.adorned_by(&adorner).is_some_and(|adorned| std::ptr::eq(&*adorned, &*control as &Visual)));
    layer.remove(&adorner);
    assert!(s.renderer.adorned_by(&adorner).is_none());
}

#[test]
fn an_adorner_is_placed_and_drawn_again_by_all_that_changes_where_it_is_seen() {
    let s = CompositorCanvas::new();
    let holder = |x: f64| {
        // It has a composition visual and draws nothing.
        let holder = TestBorder::new();
        holder.set_bounds(Rect::new(x, x, 100.0, 100.0));
        holder.set_opacity(0.5);
        s.canvas.add(&holder);
        holder
    };
    let (from, to) = (holder(100.0), holder(300.0));
    let followed = TestBorder::layer(10.0, 10.0, 20.0, 10.0);
    from.add(&followed);
    let layer = TestBorder::new();
    layer.set_bounds(Rect::new(0.0, 0.0, 1000.0, 1000.0));
    let adorner = TestBorder::filled(0.0, 0.0, 30.0, 30.0);
    layer.add(&adorner);
    s.canvas.add(&layer);
    s.run_jobs();
    adorner.adorn(Some(&followed), true);
    s.run_jobs();
    let above = own_visual(&adorner);
    let place = || {
        s.run_jobs();
        let server = s.compositor.server().get::<ServerCompositionVisual>(above.server()).expect("the adorner is shown");
        let transform = server.own_transform().expect("it follows a visual");
        (transform.m11, transform.m31, transform.m32)
    };
    assert_eq!((1.0, 110.0, 110.0), place());

    // To another parent, at the same place in it.
    from.remove(&followed);
    to.add(&followed);
    assert_eq!((1.0, 310.0, 310.0), place());

    // What is above the visual cuts it, and then more of it: the adorner is larger than the visual, and drawn again where the visual is not.
    let is_drawn = || {
        s.events.rects.borrow_mut().clear();
        s.run_jobs();
        s.events.rects.borrow().iter().any(|rect| rect.contains(Point::new(335.0, 335.0)))
    };
    to.set_clip_to_bounds(true);
    s.run_jobs();
    to.set_bounds(Rect::new(300.0, 300.0, 25.0, 25.0));
    assert!(is_drawn(), "it is cut");
    adorner.adorn(Some(&followed), false);
    assert!(is_drawn(), "it is cut no more");

    // Below a hidden visual without a composition visual, which is drawn anew and moves in the same frame.
    let hidden = TestBorder::new();
    hidden.set_bounds(Rect::new(500.0, 500.0, 50.0, 50.0));
    let below = TestBorder::layer(5.0, 5.0, 10.0, 10.0);
    hidden.add(&below);
    s.canvas.add(&hidden);
    adorner.adorn(Some(&below), false);
    assert_eq!((1.0, 505.0, 505.0), place());
    hidden.set_is_visible(false);
    s.run_jobs();
    hidden.invalidate_visual();
    hidden.set_bounds(Rect::new(520.0, 520.0, 50.0, 50.0));
    assert_eq!((1.0, 525.0, 525.0), place());

    // Below one that was never shown and has a transform, which only a composition visual applies.
    let turned = TestBorder::new();
    turned.set_is_visible(false);
    turned.set_bounds(Rect::new(100.0, 100.0, 100.0, 100.0));
    turned.set_render_transform(Some(Rc::new(crate::media::immutable::ImmutableTransform::new(Matrix::create_scale(2.0, 2.0)))));
    let below = TestBorder::filled(10.0, 10.0, 10.0, 10.0);
    turned.add(&below);
    s.canvas.add(&turned);
    s.run_jobs();
    adorner.adorn(Some(&below), false);
    assert_eq!((2.0, 70.0, 70.0), place());
}

#[test]
fn what_is_under_a_visual_without_a_composition_visual_follows_it() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    s.events.rects.borrow_mut().clear();

    control.set_bounds(Rect::new(55.0, 50.0, 40.0, 30.0));
    s.assert_rects(&[Rect::new(40.0, 60.0, 20.0, 10.0), Rect::new(65.0, 60.0, 20.0, 10.0)]);
    assert!(!control.has_composition_visual());
    assert_eq!(Vector3D::new(65.0, 60.0, 0.0), own_visual(&child).offset());
    s.assert_hit_test(70.0, 65.0, None, &[&child]);

    // With many below it, more than a move re-positions, it gets a composition visual, which
    // is the one thing a move writes.
    let count = crate::visual::ELIDED_MOVE_VISUALS as usize + 4;
    let many = TestBorder::new();
    many.set_bounds(Rect::new(300.0, 300.0, count as f64 * 30.0, 20.0));
    let mut cells = Vec::new();
    for i in 0..count {
        let cell = TestBorder::layer(i as f64 * 30.0, 0.0, 20.0, 20.0);
        many.add(&cell);
        cells.push(cell);
    }
    s.canvas.add(&many);
    s.run_jobs();
    assert!(!many.has_composition_visual());
    assert_eq!(Vector3D::new(330.0, 300.0, 0.0), own_visual(&cells[1]).offset());

    many.set_bounds(Rect::new(300.0, 400.0, count as f64 * 30.0, 20.0));
    s.run_jobs();
    assert!(many.has_composition_visual());
    assert_eq!(Vector3D::new(300.0, 400.0, 0.0), own_visual(&many).offset());
    for (i, cell) in cells.iter().enumerate() {
        assert_eq!(Vector3D::new(i as f64 * 30.0, 0.0, 0.0), own_visual(cell).offset());
        assert!(Rc::ptr_eq(&composition_parent(cell), &own_visual(&many)));
    }
    s.assert_hit_test(335.0, 405.0, None, &[&cells[1]]);
    s.assert_hit_test(335.0, 305.0, None, &[]);
}

#[test]
fn children_of_a_visual_without_a_composition_visual_are_shown_in_their_order() {
    let s = CompositorCanvas::new();
    let (first, first_child) = decorator_with_layer();
    let (second, second_child) = decorator_with_layer();
    s.canvas.add(&first);
    s.canvas.add(&second);
    s.assert_hit_test(45.0, 65.0, None, &[&second_child, &first_child]);
    assert!(!first.has_composition_visual() && !second.has_composition_visual());

    // The Z order of the visuals without one orders what is under them.
    first.set_z_index(1);
    s.assert_hit_test(45.0, 65.0, None, &[&first_child, &second_child]);
    assert!(!first.has_composition_visual());

    // A child added to one of them is shown after its siblings, before what follows it.
    let added = TestBorder::layer(10.0, 10.0, 20.0, 10.0);
    second.add(&added);
    s.assert_hit_test(45.0, 65.0, None, &[&first_child, &added, &second_child]);

    // One removed (by the collection alone) is not shown any more.
    second.visual_children().remove(&second_child.clone().upcast());
    s.assert_hit_test(45.0, 65.0, None, &[&first_child, &added]);
    s.run_jobs();
    assert_eq!(2, own_visual(&s.root).children().count());

    // A visual without one that leaves takes what is under it along.
    s.canvas.remove(&first);
    s.assert_hit_test(45.0, 65.0, None, &[&added]);
    s.run_jobs();
    assert_eq!(1, own_visual(&s.root).children().count());
}

#[test]
fn hit_tests_ask_the_filter_for_the_visuals_without_a_composition_visual() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_child();
    let other = TestBorder::filled(40.0, 60.0, 20.0, 10.0);
    s.canvas.add(&other);
    s.canvas.add(&control);
    s.assert_hit_test(45.0, 65.0, None, &[&child, &other]);

    // What the filter rejects is rejected with what is under it.
    let control_visual: Ref<Visual> = control.clone().upcast();
    let not_the_control = move |visual: &Visual| !std::ptr::eq(visual, &*control_visual);
    s.assert_hit_test(45.0, 65.0, Some(&not_the_control), &[&other]);
    s.assert_hit_test_first(45.0, 65.0, Some(&not_the_control), Some(&other));
    assert!(!control.has_composition_visual());

    // A hit test under a visual without a composition visual is in its coordinates and finds
    // what is under it alone.
    let tested = s.renderer.hit_test(Point::new(15.0, 15.0), &control, None);
    assert_eq!(vec![child.clone().upcast::<Visual>()], tested);
    assert_eq!(Some(child.clone().upcast::<Visual>()), s.renderer.hit_test_first(Point::new(15.0, 15.0), &control, None));
    assert!(s.renderer.hit_test(Point::new(5.0, 5.0), &control, None).is_empty());
    assert!(s.renderer.hit_test(Point::new(15.0, 15.0), &control, Some(&not_the_control)).is_empty());
    assert!(!control.has_composition_visual(), "a hit test creates no composition visual");
}

#[test]
fn a_visual_without_a_composition_visual_that_leaves_and_returns_keeps_what_is_under_it() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();
    let child_visual = own_visual(&child);
    let objects = s.compositor.server().object_count();

    // Back in the same pass: the composition visual below is the one it was.
    s.canvas.remove(&control);
    s.canvas.add(&control);
    s.run_jobs();
    assert!(!control.has_composition_visual());
    assert!(Rc::ptr_eq(&child_visual, &own_visual(&child)));
    assert!(Rc::ptr_eq(&composition_parent(&child), &own_visual(&s.root)));
    assert_eq!(Vector3D::new(40.0, 60.0, 0.0), child_visual.offset());
    assert_eq!(objects, s.compositor.server().object_count());
    s.assert_hit_test(45.0, 65.0, None, &[&child]);

    // Out for a pass: it is released, and what is shown when it is back is new.
    s.canvas.remove(&control);
    s.run_jobs();
    assert_eq!(0, own_visual(&s.root).children().count());
    assert!(child_visual.parent().is_none());
    drop(child_visual);
    s.assert_hit_test(45.0, 65.0, None, &[]);
    s.canvas.add(&control);
    s.run_jobs();
    assert!(!control.has_composition_visual());
    // The disposal of dropped objects rides on a later batch.
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert_eq!(objects, s.compositor.server().object_count());
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
}

// --- drawing items (desktop-performance.md, 9.42) -------------------------------------------

fn visuals(borders: &[&Ref<TestBorder>]) -> Vec<Ref<Visual>> {
    borders.iter().map(|border| (*border).clone().upcast()).collect()
}

/// What `visual` drew, as the composition visual above it shows it.
fn item_of(visual: &Visual) -> Rc<super::CompositionDrawItem> {
    visual.composition_item().expect("what the visual drew is an item")
}

/// The visuals whose drawings the composition visual of `visual` shows as items, in the order
/// of the items.
fn item_elements(visual: &Visual) -> Vec<Ref<Visual>> {
    let holder = own_visual(visual);
    let Some(items) = holder.draw_items() else { return Vec::new() };
    (0..items.count()).filter_map(|index| items.item_at(index)).filter_map(|item| item.element()).collect()
}

/// The items the server side of the composition visual of `visual` shows.
fn server_items(s: &CompositorCanvas, visual: &Visual) -> Vec<Rc<super::server::ServerDrawItem>> {
    own_server_visual(s, visual).content().draw_items().map(|items| items.items()).unwrap_or_default()
}

/// Where the child visuals of the server side of the composition visual of `visual` are among
/// its items.
fn server_child_positions(s: &CompositorCanvas, visual: &Visual) -> Vec<u32> {
    own_server_visual(s, visual).content().draw_items().map(|items| items.child_positions()).unwrap_or_default()
}

/// What `log` has of rectangles and rectangular clips, in its order: the brush of a rectangle,
/// `PushClip` with its rectangle, and the `PopClip` of such a clip.
fn drawn(log: &crate::rendering::testing::DrawingLog) -> Vec<String> {
    let mut clips = Vec::new();
    let mut drawn = Vec::new();
    for entry in log.entries().iter() {
        if let Some(rest) = entry.strip_prefix("DrawRectangle ") {
            drawn.extend(rest.split(' ').next().map(str::to_string));
        } else if entry.starts_with("PushClip ") {
            clips.push(true);
            drawn.push(entry.clone());
        } else if entry == "PushClipRegion" || entry.starts_with("PushRoundedClip ") || entry.starts_with("PushGeometryClip") {
            clips.push(false);
        } else if entry == "PopClip" && clips.pop().unwrap_or(false) {
            drawn.push(entry.clone());
        }
    }
    drawn
}

/// The brushes of the rectangles `log` has, in its order.
fn rectangles(log: &crate::rendering::testing::DrawingLog) -> Vec<String> {
    drawn(log).into_iter().filter(|entry| !entry.starts_with("PushClip ") && entry != "PopClip").collect()
}

#[test]
fn a_visual_that_draws_is_an_item_of_the_composition_visual_above_it() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_child();
    s.canvas.add(&control);
    s.run_jobs();

    assert!(!s.canvas.has_composition_visual());
    assert!(!control.has_composition_visual());
    assert!(!child.has_composition_visual());
    assert!(control.composition_item().is_none(), "it draws nothing");
    let root_visual = own_visual(&s.root);
    let item = item_of(&child);
    assert!(item.is_held_by(&root_visual));
    assert!(Rc::ptr_eq(&root_visual, &item.holder().expect("the item is shown")));
    assert_eq!((40.0, 60.0), item.offset());
    assert_eq!(None, item.clip());
    assert_eq!(visuals(&[&child]), item_elements(&s.root));
    assert_eq!(0, root_visual.children().count());
    let on_server = server_items(&s, &s.root);
    assert_eq!(1, on_server.len());
    assert_eq!((40.0, 60.0), on_server[0].offset());
    assert_eq!(None, on_server[0].clip());
    assert!(on_server[0].data().is_some());
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
    s.assert_hit_test_first(45.0, 65.0, None, Some(&child));
    s.assert_hit_test(35.0, 55.0, None, &[]);
    s.events.rects.borrow_mut().clear();

    // A visual above it that draws is an item before it: the one it has stays.
    control.set_background(Some(Brushes::blue()));
    s.assert_rects(&[Rect::new(30.0, 50.0, 40.0, 30.0)]);
    assert!(!control.has_composition_visual());
    assert_eq!((30.0, 50.0), item_of(&control).offset());
    assert!(Rc::ptr_eq(&item, &item_of(&child)));
    assert_eq!(visuals(&[&control, &child]), item_elements(&s.root));
    assert_eq!(2, server_items(&s, &s.root).len());
    assert!(Rc::ptr_eq(&on_server[0], &server_items(&s, &s.root)[1]));
    s.assert_hit_test(45.0, 65.0, None, &[&child, &control]);
    s.assert_hit_test(35.0, 55.0, None, &[&control]);

    // One that draws nothing any more has no item.
    control.set_background(None);
    s.assert_rects(&[Rect::new(30.0, 50.0, 40.0, 30.0)]);
    assert!(control.composition_item().is_none());
    assert!(!control.has_composition_visual());
    assert_eq!(visuals(&[&child]), item_elements(&s.root));
    assert_eq!(1, server_items(&s, &s.root).len());
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
    assert_eq!(0, root_visual.children().count());
}

/// Section 9.90: the items of a composition visual are asked by ranges whose bounds are kept. A
/// frame finds the item that changed and draws what meets its area, whichever range the item is
/// in, also after items came and went before it and after it moved.
#[test]
fn an_item_among_many_is_found_and_drawn_where_it_is() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    // Three hundred items in rows of twenty: more than four ranges of items, in the list of their parent.
    let borders: Vec<Ref<TestBorder>> = (0..300)
        .map(|index| {
            let border = TestBorder::filled(f64::from(index % 20) * 20.0, f64::from(index / 20) * 20.0, 10.0, 10.0);
            s.canvas.add(&border);
            border
        })
        .collect();
    s.run_jobs();
    assert_eq!(300, server_items(&s, &s.canvas).len());
    s.events.rects.borrow_mut().clear();

    // An item that changes is the one the dirty region is told of, and the one that is drawn.
    let recolored = |index: usize| {
        let border = &borders[index];
        border.set_background(Some(Brushes::green()));
        log.clear();
        s.assert_rects(&[border.bounds()]);
        assert_eq!(vec!["Green"], rectangles(&log), "item {index}");
        border.set_background(Some(Brushes::red()));
        s.run_jobs();
        s.events.rects.borrow_mut().clear();
    };
    for index in [0, 63, 64, 150, 299] {
        recolored(index);
    }

    // Items that go before it move it among the items.
    s.canvas.remove(&borders[10]);
    s.canvas.remove(&borders[70]);
    s.run_jobs();
    assert_eq!(298, server_items(&s, &s.canvas).len());
    s.events.rects.borrow_mut().clear();
    for index in [11, 64, 65, 200, 299] {
        recolored(index);
    }

    // An item that moves is drawn where it is now, and its range knows where that is: the
    // item is drawn again there when it changes.
    let moved = &borders[100];
    let old = moved.bounds();
    let new = Rect::new(600.0, 600.0, 10.0, 10.0);
    moved.set_bounds(new);
    log.clear();
    s.assert_rects(&[old, new]);
    assert_eq!(vec!["Red"], rectangles(&log));
    recolored(100);
    recolored(101);
}

#[test]
fn an_item_is_clipped_to_the_size_of_a_visual_that_clips_to_its_bounds() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let border = TestBorder::filled(30.0, 50.0, 20.0, 10.0);
    border.overdraw.set(5.0);
    border.set_clip_to_bounds(true);
    s.canvas.add(&border);
    log.clear();
    s.assert_rects(&[Rect::new(30.0, 50.0, 20.0, 10.0)]);

    // It has no visual children: the clip is one of its drawing alone.
    assert!(!border.has_composition_visual());
    let item = item_of(&border);
    assert_eq!(Some((20.0, 10.0)), item.clip());
    assert_eq!(Some((20.0, 10.0)), server_items(&s, &s.root)[0].clip());
    assert_eq!(vec!["PushClip 0, 0, 20, 10", "Red", "PopClip"], drawn(&log));
    s.assert_hit_test(35.0, 55.0, None, &[&border]);
    s.assert_hit_test(27.0, 47.0, None, &[]);
    s.events.rects.borrow_mut().clear();

    // Without the clip all of the drawing is shown, and hit.
    border.set_clip_to_bounds(false);
    log.clear();
    s.assert_rects(&[Rect::new(30.0, 50.0, 20.0, 10.0), Rect::new(25.0, 45.0, 30.0, 20.0)]);
    assert!(Rc::ptr_eq(&item, &item_of(&border)));
    assert_eq!(None, item.clip());
    assert_eq!(None, server_items(&s, &s.root)[0].clip());
    assert_eq!(vec!["Red"], drawn(&log));
    s.assert_hit_test(27.0, 47.0, None, &[&border]);

    // With a visual child the clip is one of what is under the visual too: it cuts the items
    // of the visuals below as well, which follow its own (section 9.115).
    border.set_clip_to_bounds(true);
    s.run_jobs();
    assert!(!border.has_composition_visual());
    let inner = TestBorder::filled(5.0, 2.0, 5.0, 20.0);
    inner.set_background(Some(Brushes::blue()));
    border.add(&inner);
    s.run_jobs();
    assert!(!border.has_composition_visual());
    assert!(Rc::ptr_eq(&item, &item_of(&border)));
    assert_eq!(1, item.below());
    assert_eq!(visuals(&[&border, &inner]), item_elements(&s.root));
    let inner_item = item_of(&inner);
    assert_eq!((5.0, 2.0), inner_item.offset());
    assert_eq!((35.0, 52.0), inner_item.position());
    assert_eq!(None, inner_item.clip());
    assert_eq!(0, inner_item.scope());
    assert_eq!(1, server_items(&s, &s.root)[0].below());
    let inner_there = server_items(&s, &s.root)[1].clone();
    assert_eq!(0, inner_there.scope());
    assert_eq!((5.0, 2.0), inner_there.place_in_clip());
    assert_eq!((35.0, 52.0), inner_there.offset());
    s.assert_hit_test(27.0, 47.0, None, &[]);
    s.assert_hit_test(36.0, 53.0, None, &[&inner, &border]);
    // Of the drawing below what the clip leaves is hit.
    s.assert_hit_test(36.0, 62.0, None, &[]);
    // A test that starts at the visual below does not ask the clips above it, as one between
    // composition visuals does not.
    assert_eq!(visuals(&[&inner]), s.renderer.hit_test(Point::new(1.0, 10.0), &inner, None));
}

/// A visual at the given bounds that clips to them and draws nothing, around `children`.
fn clipping(bounds: Rect, children: &[&Ref<TestBorder>]) -> Ref<TestBorder> {
    let border = TestBorder::new();
    border.set_bounds(bounds);
    border.set_clip_to_bounds(true);
    for child in children {
        border.add(*child);
    }
    border
}

fn colored(bounds: Rect, brush: Rc<dyn IBrush>) -> Ref<TestBorder> {
    let border = TestBorder::filled(bounds.x, bounds.y, bounds.width, bounds.height);
    border.set_background(Some(brush));
    border
}

/// What `log` has of rectangles and of the clips of rectangles, with rounded ones, each clip
/// with where it is pushed and a `PopClip` of its own.
fn drawn_with_clips(log: &crate::rendering::testing::DrawingLog) -> Vec<String> {
    let mut clips = Vec::new();
    let mut drawn = Vec::new();
    for entry in log.entries().iter() {
        if let Some(rest) = entry.strip_prefix("DrawRectangle ") {
            drawn.extend(rest.split(' ').next().map(str::to_string));
        } else if entry.starts_with("PushClip ") || entry.starts_with("PushRoundedClip ") {
            clips.push(true);
            drawn.push(entry.clone());
        } else if entry == "PushClipRegion" || entry.starts_with("PushGeometryClip") {
            clips.push(false);
        } else if entry == "PopClip" && clips.pop().unwrap_or(false) {
            drawn.push(entry.clone());
        }
    }
    assert!(clips.is_empty(), "a clip is not popped: {:?}", log.entries());
    drawn
}

/// Section 9.115: a clip around drawings is an item, also when the visual that sets it draws
/// nothing, and clips are inside one another as the visuals are.
#[test]
fn the_clips_of_visuals_that_draw_nothing_are_items_inside_one_another() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let red = colored(Rect::new(0.0, 0.0, 50.0, 50.0), Brushes::red());
    let blue = colored(Rect::new(0.0, 0.0, 50.0, 50.0), Brushes::blue());
    let green = colored(Rect::new(2.0, 2.0, 50.0, 4.0), Brushes::green());
    let yellow = colored(Rect::new(60.0, 0.0, 10.0, 10.0), Brushes::yellow());
    let inner = clipping(Rect::new(10.0, 10.0, 40.0, 40.0), &[&blue]);
    let outer = clipping(Rect::new(100.0, 100.0, 30.0, 30.0), &[&red, &inner, &green]);
    s.canvas.add(&outer);
    s.canvas.add(&yellow);
    log.clear();
    let cut_drawings = [
        Rect::new(100.0, 100.0, 30.0, 30.0),
        Rect::new(110.0, 110.0, 20.0, 20.0),
        Rect::new(102.0, 102.0, 28.0, 4.0),
    ];
    // What is new in a clip is new as one thing (section 9.130).
    s.assert_rects(&[cut_drawings[0], yellow.bounds()]);

    for visual in [&outer, &inner] {
        assert!(!visual.has_composition_visual());
        assert!(!item_of(visual).has_data());
    }
    assert_eq!(visuals(&[&outer, &red, &inner, &blue, &green, &yellow]), item_elements(&s.root));
    let items = server_items(&s, &s.root);
    assert_eq!(vec![4, 0, 1, 0, 0, 0], items.iter().map(|item| item.below()).collect::<Vec<_>>());
    assert_eq!(vec![NO_SCOPE, 0, 0, 2, 0, NO_SCOPE], items.iter().map(|item| item.scope()).collect::<Vec<_>>());
    assert_eq!(
        vec![
            "PushClip 0, 0, 30, 30", "Red", "PushClip 0, 0, 40, 40", "Blue", "PopClip", "Green", "PopClip", "Yellow",
        ],
        drawn_with_clips(&log)
    );
    s.assert_hit_test(105.0, 125.0, None, &[&red]);
    s.assert_hit_test(115.0, 125.0, None, &[&blue, &red]);
    s.assert_hit_test(135.0, 125.0, None, &[]);
    s.assert_hit_test_first(115.0, 125.0, None, Some(&blue));

    // A drawing that changes is drawn again in what the clips leave of it.
    s.events.rects.borrow_mut().clear();
    blue.set_background(Some(Brushes::black()));
    log.clear();
    s.assert_rects(&[Rect::new(110.0, 110.0, 20.0, 20.0)]);
    s.events.rects.borrow_mut().clear();

    // A clip of another size draws what it cuts again, and nothing else.
    outer.set_bounds(Rect::new(100.0, 100.0, 40.0, 30.0));
    log.clear();
    s.assert_rects(&[cut_drawings[0], Rect::new(100.0, 100.0, 40.0, 30.0)]);
    assert!(!rectangles(&log).contains(&"Yellow".to_string()));
    s.assert_hit_test(135.0, 125.0, None, &[&blue, &red]);
    s.events.rects.borrow_mut().clear();

    // It moves with everything it cuts.
    outer.set_bounds(Rect::new(200.0, 100.0, 40.0, 30.0));
    s.run_jobs();
    s.assert_hit_test(235.0, 125.0, None, &[&blue, &red]);
    s.assert_hit_test(135.0, 125.0, None, &[]);

    // Without its clip there is nothing left of the visual that sets it.
    outer.set_clip_to_bounds(false);
    log.clear();
    s.run_jobs();
    assert!(outer.composition_item().is_none());
    assert_eq!(visuals(&[&red, &inner, &blue, &green, &yellow]), item_elements(&s.root));
    assert_eq!(vec!["Red", "PushClip 0, 0, 40, 40", "Black", "PopClip", "Green"], drawn_with_clips(&log));
    s.assert_hit_test(249.0, 149.0, None, &[&blue, &red]);

    // It is back with it.
    outer.set_clip_to_bounds(true);
    s.run_jobs();
    s.assert_hit_test(249.0, 149.0, None, &[]);
    assert_eq!(4, item_of(&outer).below());

    // Nor is there when nothing is under it.
    for child in [&red, &inner, &green] {
        outer.remove(child);
    }
    s.run_jobs();
    assert!(outer.composition_item().is_none());
    assert_eq!(visuals(&[&yellow]), item_elements(&s.root));
}

#[test]
fn a_clip_with_corners_is_the_one_of_an_item() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let red = colored(Rect::new(0.0, 0.0, 50.0, 50.0), Brushes::red());
    let rounded = clipping(Rect::new(10.0, 10.0, 30.0, 30.0), &[&red]);
    rounded.radius.set(Some(CornerRadius::uniform(4.0)));
    s.canvas.add(&rounded);
    log.clear();
    s.run_jobs();
    assert!(!rounded.has_composition_visual());
    let clips = |log: &crate::rendering::testing::DrawingLog| {
        (log.count("PushRoundedClip 0, 0, 30, 30"), log.count("PushClip 0, 0, 30, 30"))
    };
    assert_eq!((1, 0), clips(&log), "{:?}", log.entries());
    // As with a composition visual, the corners are painted and not hit.
    s.assert_hit_test(11.0, 11.0, None, &[&red]);

    // The drawing of the visual itself, with nothing under it.
    rounded.remove(&red);
    rounded.set_background(Some(Brushes::blue()));
    log.clear();
    s.run_jobs();
    assert_eq!((1, 0), clips(&log), "{:?}", log.entries());

    rounded.radius.set(None);
    rounded.invalidate_visual();
    log.clear();
    s.run_jobs();
    assert_eq!((0, 1), clips(&log), "{:?}", log.entries());
}

/// Section 9.115: an item clips items. A visual around anything else that clips has a
/// composition visual, whenever that comes to be there.
#[test]
fn a_visual_that_clips_more_than_a_few_drawings_has_a_composition_visual() {
    let s = CompositorCanvas::new();
    let red = colored(Rect::new(0.0, 0.0, 50.0, 50.0), Brushes::red());
    let blue = colored(Rect::new(20.0, 20.0, 50.0, 50.0), Brushes::blue());
    let inner = clipping(Rect::new(0.0, 0.0, 60.0, 60.0), &[&blue]);
    let outer = clipping(Rect::new(10.0, 10.0, 30.0, 30.0), &[&red, &inner]);
    let top = colored(Rect::new(0.0, 0.0, 15.0, 15.0), Brushes::green());
    s.canvas.add(&outer);
    s.canvas.add(&top);
    s.run_jobs();
    assert_eq!(visuals(&[&outer, &red, &inner, &blue, &top]), item_elements(&s.root));

    // A drawing under two clips gets something the compositor applies.
    blue.set_opacity(0.5);
    s.run_jobs();
    for visual in [&outer, &inner, &blue] {
        assert!(visual.has_composition_visual());
        assert!(visual.composition_item().is_none());
    }
    assert!(Rc::ptr_eq(&composition_parent(&inner), &own_visual(&outer)));
    assert!(Rc::ptr_eq(&composition_parent(&blue), &own_visual(&inner)));
    assert_eq!(visuals(&[&red]), item_elements(&outer));
    assert_eq!(visuals(&[&top]), item_elements(&s.root));
    s.assert_hit_test(35.0, 35.0, None, &[&blue, &red]);
    s.assert_hit_test(45.0, 45.0, None, &[]);
    s.assert_hit_test(12.0, 12.0, None, &[&top, &red]);

    // Asked for its composition visual outside of a pass, one under a clip gets one in it.
    let below = colored(Rect::new(0.0, 0.0, 50.0, 50.0), Brushes::red());
    let asked = clipping(Rect::new(100.0, 100.0, 20.0, 20.0), &[&below]);
    s.canvas.add(&asked);
    s.run_jobs();
    assert!(!asked.has_composition_visual());
    let _ = below.composition_visual();
    s.run_jobs();
    assert!(asked.has_composition_visual());
    s.assert_hit_test(130.0, 110.0, None, &[]);
    s.assert_hit_test(110.0, 110.0, None, &[&below]);

    // One with many drawings below it gets one, at once or when they come.
    let cells: Vec<_> =
        (0..40).map(|i| colored(Rect::new(f64::from(i) * 10.0, 0.0, 8.0, 8.0), Brushes::red())).collect();
    let row = clipping(Rect::new(0.0, 200.0, 95.0, 20.0), &cells.iter().take(8).collect::<Vec<_>>());
    s.canvas.add(&row);
    s.run_jobs();
    assert!(!row.has_composition_visual());
    assert_eq!(8, item_of(&row).below());
    for cell in &cells[8..] {
        row.add(cell);
    }
    s.run_jobs();
    assert!(row.has_composition_visual());
    assert!(row.composition_item().is_none());
    assert_eq!(40, item_elements(&row).len());
    s.assert_hit_test(92.0, 202.0, None, &[&cells[9]]);
    s.assert_hit_test(97.0, 202.0, None, &[]);
}

/// The items of the composition visual of `visual` are where the layout put their visuals, and those of its server side where they are, in the
/// same clips.
fn assert_items_are_told(s: &CompositorCanvas, visual: &Visual, step: &str) {
    s.run_jobs();
    let holder = own_visual(visual);
    let list = holder.draw_items().expect("items");
    let here: Vec<_> = (0..list.count()).filter_map(|index| list.item_at(index)).collect();
    let there = server_items(s, visual);
    let of_here: Vec<_> = here.iter().map(|item| (item.offset(), item.clip(), item.below(), item.scope())).collect();
    let of_there: Vec<_> =
        there.iter().map(|item| (item.place_in_clip(), item.clip(), item.below(), item.scope())).collect();
    assert_eq!(of_here, of_there, "{step}");
    for (item, there_item) in here.iter().zip(&there) {
        let (mut x, mut y, mut at) = (0.0, 0.0, item.element());
        while let Some(above) = at.take().filter(|above| !std::ptr::eq(&**above, visual)) {
            (x, y) = (x + above.bounds().x, y + above.bounds().y);
            at = above.visual_parent();
        }
        let position = item.position();
        assert!((position.0 - x).abs() < 1e-9 && (position.1 - y).abs() < 1e-9, "{step}: {position:?}, laid out at {x}, {y}");
        assert_eq!(position, there_item.position(&there), "{step}");
        assert_eq!(position, there_item.offset(), "{step}");
    }
}

/// Section 9.130: a clip that moves with what it cuts is told as one change, and draws again where it was and where it is.
#[test]
fn a_clip_moves_with_what_it_cuts_as_one_thing() {
    let s = CompositorCanvas::new();
    let red = colored(Rect::new(5.0, 5.0, 10.0, 10.0), Brushes::red());
    let blue = colored(Rect::new(2.0, 2.0, 30.0, 5.0), Brushes::blue());
    let inner = clipping(Rect::new(20.0, 10.0, 15.0, 15.0), &[&blue]);
    let tile = clipping(Rect::new(100.0, 100.0, 40.0, 30.0), &[&red, &inner]);
    tile.set_background(Some(Brushes::green()));
    let after = colored(Rect::new(0.0, 0.0, 10.0, 10.0), Brushes::yellow());
    s.canvas.add(&tile);
    s.canvas.add(&after);
    s.assert_rects(&[tile.bounds(), after.bounds()]);
    assert_eq!(visuals(&[&tile, &red, &inner, &blue, &after]), item_elements(&s.root));

    for step in 1..4 {
        let old = tile.bounds();
        tile.set_bounds(Rect::new(100.0 + 30.5 * f64::from(step), 100.0, 40.0, 30.0));
        s.assert_rects(&[old, tile.bounds()]);
        assert_items_are_told(&s, &s.root, "moved");
    }
    s.assert_hit_test(220.0, 115.0, None, &[&blue, &tile]);
    s.assert_hit_test(130.0, 115.0, None, &[]);

    // The clip inside another moves alone, and what it does not cut stays.
    inner.set_bounds(Rect::new(20.0, 12.0, 15.0, 15.0));
    s.assert_rects(&[Rect::new(213.5, 112.0, 13.0, 5.0), Rect::new(213.5, 114.0, 13.0, 5.0)]);
    assert_items_are_told(&s, &s.root, "the inner one moved");

    // With one of them somewhere else in the same pass.
    tile.set_bounds(Rect::new(10.0, 40.0, 40.0, 30.0));
    blue.set_bounds(Rect::new(4.0, 2.0, 30.0, 5.0));
    assert_items_are_told(&s, &s.root, "one of them moved too");

    // With another list in the same pass: the places are told one by one then.
    let more = colored(Rect::new(1.0, 1.0, 3.0, 3.0), Brushes::black());
    tile.set_bounds(Rect::new(20.0, 40.0, 40.0, 30.0));
    tile.add(&more);
    assert_items_are_told(&s, &s.root, "one more");
    tile.set_bounds(Rect::new(30.0, 40.0, 40.0, 30.0));
    tile.remove(&red);
    assert_items_are_told(&s, &s.root, "one less");
    tile.set_bounds(Rect::new(40.0, 40.0, 40.0, 30.0));
    tile.set_clip_to_bounds(false);
    assert_items_are_told(&s, &s.root, "without its clip");
    tile.set_bounds(Rect::new(50.0, 40.0, 40.0, 30.0));
    tile.set_clip_to_bounds(true);
    assert_items_are_told(&s, &s.root, "with its clip");
    tile.set_bounds(Rect::new(60.0, 40.0, 40.0, 30.0));
    tile.set_background(None);
    assert_items_are_told(&s, &s.root, "without its drawing");
    tile.set_bounds(Rect::new(70.0, 40.0, 40.0, 30.0));
    inner.set_opacity(0.5);
    assert_items_are_told(&s, &s.root, "around a composition visual");
}

/// The same for changes in any order, several of them in a pass.
#[test]
fn the_places_of_what_clips_cut_are_told_after_any_changes() {
    for seed in 0..60u64 {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |below: usize| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) as usize % below
        };
        let s = CompositorCanvas::new();
        let place = |next: &mut dyn FnMut(usize) -> usize, size: f64| {
            Rect::new(next(200) as f64 * 0.75, next(200) as f64 * 0.75, size, size)
        };
        let leaves: Vec<_> = (0..12).map(|_| colored(place(&mut next, 9.0), Brushes::red())).collect();
        let inner: Vec<_> = (0..4).map(|_| clipping(place(&mut next, 30.0), &[])).collect();
        let outer: Vec<_> = (0..3).map(|_| clipping(place(&mut next, 60.0), &[])).collect();
        let mut above: Vec<Option<Ref<TestBorder>>> = vec![None; leaves.len() + inner.len()];
        for tile in &outer {
            s.canvas.add(tile);
        }
        let moving: Vec<_> = leaves.iter().chain(&inner).cloned().collect();
        for step in 0..40 {
            for _ in 0..=next(4) {
                match next(8) {
                    0..=2 => outer[next(outer.len())].set_bounds(place(&mut next, 60.0)),
                    3 => inner[next(inner.len())].set_bounds(place(&mut next, 30.0)),
                    4 => leaves[next(leaves.len())].set_bounds(place(&mut next, 9.0)),
                    5 => {
                        // Under another visual, or under none.
                        let index = next(moving.len());
                        if let Some(old) = above[index].take() {
                            old.remove(&moving[index]);
                        }
                        let parents: Vec<_> = if index < leaves.len() { outer.iter().chain(&inner).collect() } else { outer.iter().collect() };
                        let to = next(parents.len() + 1);
                        if let Some(parent) = parents.get(to) {
                            parent.add(&moving[index]);
                            above[index] = Some((*parent).clone());
                        }
                    }
                    6 => {
                        let clip = &inner[next(inner.len())];
                        clip.set_clip_to_bounds(!clip.clip_to_bounds());
                    }
                    _ => {
                        let tile = &outer[next(outer.len())];
                        tile.set_background(if next(2) == 0 { None } else { Some(Brushes::green()) });
                    }
                }
            }
            s.run_jobs();
            if own_visual(&s.root).draw_items().is_some_and(|list| list.count() != 0) {
                assert_items_are_told(&s, &s.root, &format!("seed {seed}, step {step}"));
            }
        }
    }
}

/// The clips and what they cut come back as they were with a visual that left its tree and
/// is in it again.
#[test]
fn a_clip_of_items_leaves_its_tree_and_comes_back() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let red = colored(Rect::new(0.0, 0.0, 50.0, 50.0), Brushes::red());
    let clip = clipping(Rect::new(10.0, 10.0, 30.0, 30.0), &[&red]);
    let before = colored(Rect::new(60.0, 60.0, 5.0, 5.0), Brushes::green());
    s.canvas.add(&before);
    s.canvas.add(&clip);
    s.run_jobs();
    for hidden_pass in [false, true] {
        s.canvas.remove(&clip);
        if hidden_pass {
            s.run_jobs();
            assert_eq!(visuals(&[&before]), item_elements(&s.root));
            s.assert_hit_test(20.0, 20.0, None, &[]);
        }
        s.canvas.add(&clip);
        log.clear();
        s.canvas.invalidate_visual();
        s.run_jobs();
        assert_eq!(visuals(&[&before, &clip, &red]), item_elements(&s.root));
        assert_eq!(1, item_of(&clip).below());
        assert_eq!(1, server_items(&s, &s.root)[2].scope());
        s.assert_hit_test(20.0, 20.0, None, &[&red]);
        s.assert_hit_test(45.0, 45.0, None, &[]);
    }

    // Hidden and shown again.
    clip.set_is_visible(false);
    s.assert_hit_test(20.0, 20.0, None, &[]);
    clip.set_is_visible(true);
    log.clear();
    s.run_jobs();
    s.assert_hit_test(20.0, 20.0, None, &[&red]);
    assert_eq!(vec!["PushClip 0, 0, 30, 30", "Red", "PopClip"], drawn_with_clips(&log));
}

#[test]
fn items_and_child_visuals_are_painted_and_hit_in_the_order_of_the_visuals() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let below = TestBorder::filled(40.0, 60.0, 20.0, 10.0);
    let layer = TestBorder::layer(40.0, 60.0, 20.0, 10.0);
    layer.set_background(Some(Brushes::blue()));
    let above = TestBorder::filled(40.0, 60.0, 20.0, 10.0);
    above.set_background(Some(Brushes::green()));
    s.canvas.add(&below);
    s.canvas.add(&layer);
    s.canvas.add(&above);
    log.clear();
    s.run_jobs();

    let root_visual = own_visual(&s.root);
    assert_eq!(vec!["Red", "Blue", "Green"], drawn(&log));
    assert_eq!(visuals(&[&below, &above]), item_elements(&s.root));
    assert_eq!(1, root_visual.children().count());
    assert_eq!(1, root_visual.draw_items().expect("items").position(0));
    assert_eq!(vec![1], server_child_positions(&s, &s.root));
    s.assert_hit_test(45.0, 65.0, None, &[&above, &layer, &below]);
    s.assert_hit_test_first(45.0, 65.0, None, Some(&above));

    // What the filter rejects is passed over, an item as a composition visual.
    let above_visual: Ref<Visual> = above.clone().upcast();
    let not_above = move |visual: &Visual| !std::ptr::eq(visual, &*above_visual);
    s.assert_hit_test(45.0, 65.0, Some(&not_above), &[&layer, &below]);
    s.assert_hit_test_first(45.0, 65.0, Some(&not_above), Some(&layer));
    let layer_visual: Ref<Visual> = layer.clone().upcast();
    let not_layer = move |visual: &Visual| !std::ptr::eq(visual, &*layer_visual);
    s.assert_hit_test(45.0, 65.0, Some(&not_layer), &[&above, &below]);

    // The Z order of the visuals orders the items and the child visuals alike.
    below.set_z_index(1);
    log.clear();
    s.assert_hit_test(45.0, 65.0, None, &[&below, &above, &layer]);
    assert_eq!(vec!["Blue", "Green", "Red"], drawn(&log));
    assert_eq!(visuals(&[&above, &below]), item_elements(&s.root));
    assert_eq!(0, root_visual.draw_items().expect("items").position(0));
    assert_eq!(vec![0], server_child_positions(&s, &s.root));

    // An item added below one that has a composition visual is painted before it.
    let first = TestBorder::filled(40.0, 60.0, 20.0, 10.0);
    first.set_background(Some(Brushes::yellow()));
    first.set_z_index(-1);
    s.canvas.add(&first);
    log.clear();
    s.assert_hit_test(45.0, 65.0, None, &[&below, &above, &layer, &first]);
    assert_eq!(vec!["Yellow", "Blue", "Green", "Red"], drawn(&log));
    assert_eq!(vec![1], server_child_positions(&s, &s.root));

    // Without the child visual the items are all there is.
    s.canvas.remove(&layer);
    log.clear();
    s.assert_hit_test(45.0, 65.0, None, &[&below, &above, &first]);
    assert_eq!(vec!["Yellow", "Green", "Red"], drawn(&log));
    assert_eq!(0, root_visual.children().count());
    assert!(server_child_positions(&s, &s.root).is_empty());
}

#[test]
fn a_geometry_hits_the_items_whose_bounds_it_meets() {
    let s = CompositorCanvas::new();
    let first = TestBorder::filled(0.0, 0.0, 10.0, 10.0);
    let second = TestBorder::filled(0.0, 10.0, 10.0, 10.0);
    let layer = TestBorder::layer(0.0, 20.0, 10.0, 10.0);
    layer.set_background(Some(Brushes::blue()));
    s.canvas.add(&first);
    s.canvas.add(&second);
    s.canvas.add(&layer);
    s.run_jobs();
    assert_eq!(visuals(&[&first, &second]), item_elements(&s.root));
    let hit = |x: f64, y: f64, width: f64, height: f64| -> Vec<Ref<Visual>> {
        let geometry =
            RectangleGeometry::with_rect(Rect::new(x, y, width, height)).upcast::<crate::media::Geometry>();
        s.renderer.hit_test_geometry(&geometry, &s.root, None).into_iter().map(|hit| hit.visual_hit).collect()
    };

    // A geometry that only touches what an item drew does not hit it, as it does not hit a
    // composition visual it only touches.
    assert_eq!(visuals(&[&second]), hit(5.0, 10.0, 10.0, 10.0));
    assert_eq!(visuals(&[&first]), hit(5.0, 0.0, 10.0, 10.0));
    assert_eq!(visuals(&[&layer, &second, &first]), hit(5.0, 5.0, 10.0, 20.0));
    assert!(hit(10.0, 0.0, 10.0, 30.0).is_empty());

    // The item is where the layout put it.
    second.set_bounds(Rect::new(0.0, 40.0, 10.0, 10.0));
    s.run_jobs();
    assert!(hit(5.0, 10.0, 10.0, 10.0).is_empty());
    assert_eq!(visuals(&[&second]), hit(5.0, 45.0, 10.0, 10.0));
}

/// Two visuals with composition visuals that change places are drawn in the other order, though neither changed itself.
#[test]
fn two_child_visuals_that_change_places_are_drawn_again() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let first = TestBorder::layer(40.0, 60.0, 20.0, 10.0);
    let second = TestBorder::layer(40.0, 60.0, 20.0, 10.0);
    second.set_background(Some(Brushes::blue()));
    s.canvas.add(&first);
    s.canvas.add(&second);
    log.clear();
    s.run_jobs();
    assert_eq!(vec!["Red", "Blue"], drawn(&log));
    for (from, to, order, top) in [(0, 1, ["Blue", "Red"], &first), (1, 0, ["Red", "Blue"], &second)] {
        log.clear();
        s.canvas.visual_children().move_item(from, to);
        s.assert_hit_test_first(45.0, 65.0, None, Some(top));
        assert_eq!(order.to_vec(), drawn(&log), "from {from} to {to}");
    }
}

/// Child visuals that changed places are drawn again where both of them are, though another list of them comes before the frame that shows it: what was
/// noted of the first list has the numbers the child visuals had in it.
#[test]
fn child_visuals_that_changed_places_are_drawn_again_when_another_list_comes_before_the_frame() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let first = TestBorder::layer(40.0, 60.0, 20.0, 10.0);
    let second = TestBorder::layer(40.0, 60.0, 20.0, 10.0);
    second.set_background(Some(Brushes::blue()));
    s.canvas.add(&first);
    s.canvas.add(&second);
    s.run_jobs();
    log.clear();
    s.canvas.visual_children().move_item(0, 1);
    Dispatcher::ui_thread().run_jobs(None);
    s.compositor.commit();
    let far = TestBorder::layer(400.0, 600.0, 20.0, 10.0);
    far.set_background(Some(Brushes::green()));
    s.canvas.visual_children().insert(0, far.upcast());
    Dispatcher::ui_thread().run_jobs(None);
    s.compositor.commit();
    s.run_jobs();
    assert_eq!(vec!["Green", "Blue", "Red"], drawn(&log));
}

/// Where a child visual goes to another place, the list of the children is sent and none of those that stay is, nor what is below them: as many objects
/// for forty children as for four.
#[test]
fn child_visuals_that_stay_are_not_sent_again_when_another_one_goes_to_another_place() {
    let written = |count: usize| {
        let s = CompositorCanvas::new();
        let layers: Vec<_> = (0..count).map(|_| TestBorder::layer(40.0, 60.0, 20.0, 10.0)).collect();
        for layer in &layers {
            layer.add(&TestBorder::layer(0.0, 0.0, 5.0, 5.0));
            s.canvas.add(layer);
        }
        // With forty there is an index for the hit tests by now, which follows the order.
        s.assert_hit_test_first(55.0, 65.0, None, layers.last());
        super::WRITTEN_FOR_TESTS.take();
        s.canvas.visual_children().move_item(0, count - 1);
        s.run_jobs();
        let written = super::WRITTEN_FOR_TESTS.take().len();
        let shown = own_visual(&s.root).children().items();
        let expected = layers[1..].iter().chain(&layers[..1]).map(|layer| layer.own_composition_visual().expect("a layer has one"));
        assert_eq!(count, shown.len());
        assert!(shown.iter().zip(expected).all(|(shown, expected)| Rc::ptr_eq(shown, &expected)));
        s.assert_hit_test_first(55.0, 65.0, None, layers.first());
        written
    };
    let few = written(4);
    assert!((1..=2).contains(&few), "{few}");
    assert_eq!(few, written(40));
}

/// Children that stay, come, leave and go to another place at once: each one that is in the list has the visual as its parent and is in its tree, and each
/// other one is in none. One that comes from another visual is no longer in the list of that one.
#[test]
fn the_children_of_a_composition_visual_are_put_at_once() {
    let s = CompositorCanvas::new();
    let shown = s.canvas.composition_visual().expect("it has one");
    let other = s.compositor.create_container_visual();
    s.run_jobs();
    let all: Vec<Rc<super::CompositionVisual>> = (0..48).map(|_| s.compositor.create_container_visual()).collect();
    let mut seed = 5_u64;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % below
    };
    let mut now: Vec<Rc<super::CompositionVisual>> = Vec::new();
    for round in 0..300 {
        for _ in 0..1 + next(6) {
            let child = all[next(all.len())].clone();
            match now.iter().position(|one| Rc::ptr_eq(one, &child)) {
                Some(at) if next(2) == 0 => drop(now.remove(at)),
                Some(at) => {
                    now.remove(at);
                    now.insert(next(now.len() + 1), child);
                }
                None => {
                    if child.parent().is_none() && next(2) == 0 {
                        other.children().add(child.clone());
                    }
                    now.insert(next(now.len() + 1), child);
                }
            }
        }
        if next(20) == 0 {
            now.clear();
        }
        shown.children().set_all(now.clone(), 0);
        let items = shown.children().items();
        assert!(items.len() == now.len() && items.iter().zip(&now).all(|(one, other)| Rc::ptr_eq(one, other)), "round {round}");
        for child in &all {
            let is_shown = now.iter().any(|one| Rc::ptr_eq(one, child));
            assert_eq!(is_shown, child.parent().is_some_and(|parent| Rc::ptr_eq(&parent, &shown)), "round {round}");
            assert_eq!(is_shown, child.root().is_some(), "round {round}");
            assert!(!is_shown || !other.children().contains(child), "round {round}");
        }
    }
    shown.children().set_all(Vec::new(), 0);
}

/// Of two visuals with composition visuals that change places, only what is where both of them are is drawn again.
#[test]
fn what_two_child_visuals_that_change_places_do_not_both_cover_is_not_drawn_again() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    // Ten tiles in a row, of which the last one is where the first one of the next card is.
    let card = |x: f64, brush: Rc<dyn IBrush>| {
        let card = TestBorder::layer(x, 10.0, 200.0, 10.0);
        card.set_background(None);
        for index in 0..10 {
            let tile = TestBorder::filled(f64::from(index) * 20.0, 0.0, 10.0, 10.0);
            tile.set_background(Some(brush.clone()));
            card.add(&tile);
        }
        s.canvas.add(&card);
        card
    };
    card(10.0, Brushes::red());
    let second = card(190.0, Brushes::blue());
    s.run_jobs();
    for (from, to, order) in [(0, 1, ["Blue", "Red"]), (1, 0, ["Red", "Blue"])] {
        log.clear();
        s.canvas.visual_children().move_item(from, to);
        s.run_jobs();
        assert_eq!(order.to_vec(), drawn(&log), "from {from} to {to}");
    }
    // Two that are nowhere both are not drawn at all.
    second.set_bounds(Rect::new(300.0, 10.0, 200.0, 10.0));
    s.run_jobs();
    log.clear();
    s.canvas.visual_children().move_item(0, 1);
    s.run_jobs();
    assert_eq!(Vec::<String>::new(), drawn(&log));
}

/// A visual with a composition visual goes below an item in the frame in which another one leaves: as many items are below the first child visual
/// as were, and it is another one.
#[test]
fn a_child_visual_that_passes_an_item_while_another_one_leaves_is_drawn_again() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let leaving = TestBorder::layer(400.0, 600.0, 20.0, 10.0);
    let item = TestBorder::filled(40.0, 60.0, 20.0, 10.0);
    let layer = TestBorder::layer(40.0, 60.0, 20.0, 10.0);
    layer.set_background(Some(Brushes::blue()));
    for border in [&leaving, &item, &layer] {
        s.canvas.add(border);
    }
    s.assert_hit_test_first(45.0, 65.0, None, Some(&layer));
    log.clear();
    s.canvas.visual_children().remove(&leaving.clone().upcast());
    s.canvas.visual_children().move_item(1, 0);
    s.assert_hit_test_first(45.0, 65.0, None, Some(&item));
    assert_eq!(vec!["Blue", "Red"], drawn(&log));
}

#[test]
fn items_among_many_child_visuals_are_hit_in_the_order_of_the_visuals() {
    let s = CompositorCanvas::new();
    let place = |i: usize| TestBorder::layer((i % 10) as f64 * 50.0, (i / 10) as f64 * 50.0, 40.0, 40.0);
    let mut layers = Vec::new();
    for i in 0..20 {
        layers.push(place(i));
        s.canvas.add(&layers[i]);
    }
    let between = TestBorder::filled(0.0, 0.0, 40.0, 40.0);
    s.canvas.add(&between);
    for i in 20..40 {
        layers.push(place(i));
        s.canvas.add(&layers[i]);
    }
    let over = TestBorder::layer(0.0, 0.0, 40.0, 40.0);
    s.canvas.add(&over);
    let top = TestBorder::filled(0.0, 0.0, 40.0, 40.0);
    s.canvas.add(&top);
    let first = TestBorder::filled(0.0, 0.0, 40.0, 40.0);
    first.set_z_index(-1);
    s.canvas.add(&first);
    s.run_jobs();

    // The child visuals are looked up in their index, and the items between them are tested
    // where they are painted (section 9.42).
    let root_visual = own_visual(&s.root);
    assert_eq!(visuals(&[&first, &between, &top]), item_elements(&s.root));
    assert_eq!(41, root_visual.children().count());
    s.assert_hit_test(10.0, 10.0, None, &[&top, &over, &between, &layers[0], &first]);
    assert!(root_visual.hit_test_children().borrow().is_some(), "the children are indexed");
    s.assert_hit_test_first(10.0, 10.0, None, Some(&top));
    s.assert_hit_test(10.0, 110.0, None, &[&layers[20]]);
    s.assert_hit_test_first(10.0, 110.0, None, Some(&layers[20]));
    s.assert_hit_test(45.0, 45.0, None, &[]);
    s.assert_hit_test_first(45.0, 45.0, None, None);

    // The first that the filter accepts, an item or a child visual.
    let without = |rejected: &[&Ref<TestBorder>]| {
        let rejected = visuals(rejected);
        move |visual: &Visual| !rejected.iter().any(|rejected| std::ptr::eq(visual, &**rejected))
    };
    s.assert_hit_test_first(10.0, 10.0, Some(&without(&[&top])), Some(&over));
    s.assert_hit_test_first(10.0, 10.0, Some(&without(&[&top, &over])), Some(&between));
    s.assert_hit_test_first(10.0, 10.0, Some(&without(&[&top, &over, &between])), Some(&layers[0]));
    s.assert_hit_test_first(10.0, 10.0, Some(&without(&[&top, &over, &between, &layers[0]])), Some(&first));
    s.assert_hit_test(10.0, 10.0, Some(&without(&[&over, &layers[0]])), &[&top, &between, &first]);

    // An item where no child visual is, between child visuals that the index leaves out.
    between.set_bounds(Rect::new(700.0, 700.0, 40.0, 40.0));
    s.assert_hit_test(710.0, 710.0, None, &[&between]);
    s.assert_hit_test_first(710.0, 710.0, None, Some(&between));
    s.assert_hit_test(10.0, 10.0, None, &[&top, &over, &layers[0], &first]);

    // A geometry, as a point.
    let hit = |x: f64, y: f64, width: f64, height: f64| -> Vec<Ref<Visual>> {
        let geometry =
            RectangleGeometry::with_rect(Rect::new(x, y, width, height)).upcast::<crate::media::Geometry>();
        s.renderer.hit_test_geometry(&geometry, &s.root, None).into_iter().map(|hit| hit.visual_hit).collect()
    };
    assert_eq!(visuals(&[&top, &over, &layers[1], &layers[0], &first]), hit(30.0, 10.0, 30.0, 10.0));
    assert_eq!(visuals(&[&between]), hit(690.0, 690.0, 20.0, 20.0));
}

#[test]
fn the_items_of_a_holder_with_many_are_hit_through_the_bounds_of_their_blocks() {
    use crate::platform::LtrbRect;

    let s = CompositorCanvas::new();
    let mut items = Vec::new();
    for i in 0..100 {
        let item = TestBorder::filled((i % 10) as f64 * 50.0, (i / 10) as f64 * 50.0, 40.0, 40.0);
        s.canvas.add(&item);
        items.push(item);
    }
    let overlapping = TestBorder::filled(0.0, 0.0, 40.0, 40.0);
    s.canvas.add(&overlapping);
    s.run_jobs();
    let holder = own_visual(&s.canvas);
    let list = || holder.draw_items().expect("the canvas shows items");
    assert_eq!(101, item_elements(&s.canvas).len());

    s.assert_hit_test(10.0, 10.0, None, &[&overlapping, &items[0]]);
    s.assert_hit_test_first(10.0, 10.0, None, Some(&overlapping));
    s.assert_hit_test(460.0, 460.0, None, &[&items[99]]);
    s.assert_hit_test_first(460.0, 460.0, None, Some(&items[99]));
    s.assert_hit_test(45.0, 45.0, None, &[]);
    s.assert_hit_test_first(45.0, 45.0, None, None);
    // Thirty-two items that follow each other have bounds: the first three rows and two of
    // the fourth, and the last five items.
    assert_eq!(Some(LtrbRect::new(0.0, 0.0, 490.0, 190.0)), list().block_bounds(0));
    assert_eq!(Some(LtrbRect::new(0.0, 0.0, 490.0, 490.0)), list().block_bounds(3));
    assert_eq!(None, list().block_bounds(4));

    // An item that moves is where it is, and the bounds of its block with it.
    s.canvas.remove(&overlapping);
    s.run_jobs();
    assert_eq!(Some(LtrbRect::new(300.0, 450.0, 490.0, 490.0)), list().block_bounds(3));
    items[99].set_bounds(Rect::new(700.0, 700.0, 40.0, 40.0));
    s.assert_hit_test(460.0, 460.0, None, &[]);
    s.assert_hit_test(710.0, 710.0, None, &[&items[99]]);
    s.assert_hit_test_first(710.0, 710.0, None, Some(&items[99]));
    assert_eq!(Some(LtrbRect::new(300.0, 450.0, 740.0, 740.0)), list().block_bounds(3));
    assert_eq!(Some(LtrbRect::new(0.0, 0.0, 490.0, 190.0)), list().block_bounds(0));

    // One that draws something else.
    items[40].set_bounds(Rect::new(0.0, 200.0, 48.0, 48.0));
    s.assert_hit_test(45.0, 245.0, None, &[&items[40]]);
    // One that clips to its bounds is hit inside them.
    items[41].set_clip_to_bounds(true);
    s.assert_hit_test(60.0, 210.0, None, &[&items[41]]);
    s.assert_hit_test(95.0, 210.0, None, &[]);

    // The items after one that left are others of their blocks.
    s.canvas.remove(&items[5]);
    s.assert_hit_test(260.0, 10.0, None, &[]);
    s.assert_hit_test(310.0, 10.0, None, &[&items[6]]);
    s.assert_hit_test(710.0, 710.0, None, &[&items[99]]);
    assert_eq!(Some(LtrbRect::new(0.0, 0.0, 490.0, 190.0)), list().block_bounds(0));
    assert_eq!(Some(LtrbRect::new(350.0, 450.0, 740.0, 740.0)), list().block_bounds(3));
    let added = TestBorder::filled(900.0, 900.0, 40.0, 40.0);
    s.canvas.add(&added);
    s.assert_hit_test(910.0, 910.0, None, &[&added]);
    s.assert_hit_test_first(910.0, 910.0, None, Some(&added));

    // A geometry that meets the bounds of one block.
    let hit = |x: f64, y: f64, width: f64, height: f64| -> Vec<Ref<Visual>> {
        let geometry =
            RectangleGeometry::with_rect(Rect::new(x, y, width, height)).upcast::<crate::media::Geometry>();
        s.renderer.hit_test_geometry(&geometry, &s.root, None).into_iter().map(|hit| hit.visual_hit).collect()
    };
    assert_eq!(visuals(&[&added, &items[99]]), hit(730.0, 730.0, 180.0, 180.0));
    assert_eq!(visuals(&[&items[11], &items[10], &items[1], &items[0]]), hit(30.0, 30.0, 30.0, 30.0));

    // Few items are tested one by one, without bounds of blocks.
    for item in &items[20..] {
        s.canvas.remove(item);
    }
    s.assert_hit_test(10.0, 10.0, None, &[&items[0]]);
    s.assert_hit_test(910.0, 910.0, None, &[&added]);
    assert_eq!(20, item_elements(&s.canvas).len());
    assert!(!list().has_hit_bounds());
}

#[test]
fn an_item_follows_its_visual_and_the_visuals_above_it_with_the_drawing_it_has() {
    use crate::diagnostics::perf_counters::{self, PerfCounter};

    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_child();
    s.canvas.add(&control);
    s.run_jobs();
    let item = item_of(&child);
    let data = item.data().expect("a drawing");
    let on_server = server_items(&s, &s.root)[0].clone();
    let data_on_server = on_server.data().expect("a drawing");
    let objects = s.compositor.server().object_count();
    s.events.rects.borrow_mut().clear();

    // The visual moves: its item has another offset, and nothing is drawn or sent again.
    let before = perf_counters::snapshot();
    child.set_bounds(Rect::new(15.0, 10.0, 20.0, 10.0));
    s.assert_rects(&[Rect::new(40.0, 60.0, 20.0, 10.0), Rect::new(45.0, 60.0, 20.0, 10.0)]);
    let work = perf_counters::snapshot().since(&before);
    if perf_counters::ENABLED {
        assert_eq!(0, work.get(PerfCounter::VisualsRecorded));
        assert_eq!(0, work.get(PerfCounter::CompositionVisualsCreated));
    }
    assert!(Rc::ptr_eq(&item, &item_of(&child)));
    assert!(Rc::ptr_eq(&data, &item.data().expect("a drawing")));
    assert_eq!((45.0, 60.0), item.offset());
    assert!(Rc::ptr_eq(&on_server, &server_items(&s, &s.root)[0]));
    assert_eq!((45.0, 60.0), on_server.offset());
    assert!(Rc::ptr_eq(&data_on_server, &on_server.data().expect("a drawing")));
    assert_eq!(objects, s.compositor.server().object_count());
    s.assert_hit_test(50.0, 65.0, None, &[&child]);
    s.assert_hit_test(42.0, 65.0, None, &[]);

    // A visual above it that has no composition visual moves: the same.
    control.set_bounds(Rect::new(55.0, 50.0, 40.0, 30.0));
    s.assert_rects(&[Rect::new(45.0, 60.0, 20.0, 10.0), Rect::new(70.0, 60.0, 20.0, 10.0)]);
    assert!(!control.has_composition_visual());
    assert_eq!((70.0, 60.0), item.offset());
    assert_eq!((70.0, 60.0), on_server.offset());
    assert!(Rc::ptr_eq(&data, &item.data().expect("a drawing")));
    s.assert_hit_test(75.0, 65.0, None, &[&child]);
    s.assert_hit_test(50.0, 65.0, None, &[]);

    // Under a visual that has a composition visual the item is where it is in that one, which
    // is what moves.
    let (clipping, inner) = clipping_decorator_with_child();
    clipping.set_bounds(Rect::new(200.0, 200.0, 40.0, 30.0));
    s.canvas.add(&clipping);
    s.run_jobs();
    let inner_item = item_of(&inner);
    assert!(inner_item.is_held_by(&own_visual(&clipping)));
    assert_eq!((10.0, 10.0), inner_item.offset());
    assert_eq!(visuals(&[&child]), item_elements(&s.root));
    assert_eq!(visuals(&[&inner]), item_elements(&clipping));
    s.events.rects.borrow_mut().clear();
    clipping.set_bounds(Rect::new(300.0, 200.0, 40.0, 30.0));
    s.assert_rects(&[Rect::new(210.0, 210.0, 20.0, 10.0), Rect::new(310.0, 210.0, 20.0, 10.0)]);
    assert_eq!((10.0, 10.0), inner_item.offset());
    s.assert_hit_test(315.0, 215.0, None, &[&inner]);
    s.assert_hit_test(215.0, 215.0, None, &[]);
}

#[test]
fn an_item_moves_to_the_composition_visual_a_visual_above_it_gets() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_child();
    s.canvas.add(&control);
    s.run_jobs();
    let item = item_of(&child);
    let data = item.data().expect("a drawing");
    s.events.rects.borrow_mut().clear();

    control.set_opacity(0.5);
    s.run_jobs();
    assert!(control.has_composition_visual());
    assert!(Rc::ptr_eq(&item, &item_of(&child)));
    assert!(Rc::ptr_eq(&data, &item.data().expect("a drawing")));
    assert!(item.is_held_by(&own_visual(&control)));
    assert_eq!((10.0, 10.0), item.offset());
    assert!(item_elements(&s.root).is_empty());
    assert!(server_items(&s, &s.root).is_empty());
    assert_eq!(visuals(&[&child]), item_elements(&control));
    let on_server = server_items(&s, &control);
    assert_eq!(1, on_server.len());
    assert_eq!((10.0, 10.0), on_server[0].offset());
    s.assert_rects(&[Rect::new(40.0, 60.0, 20.0, 10.0)]);
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
    s.assert_hit_test(35.0, 55.0, None, &[]);

    // The new one moves, and the item with it.
    control.set_bounds(Rect::new(55.0, 50.0, 40.0, 30.0));
    s.assert_rects(&[Rect::new(40.0, 60.0, 20.0, 10.0), Rect::new(65.0, 60.0, 20.0, 10.0)]);
    assert_eq!((10.0, 10.0), item.offset());
    s.assert_hit_test(70.0, 65.0, None, &[&child]);
}

/// Where `visual` draws: the visual whose composition visual shows its drawing, and the offset of
/// the drawing in it.
fn place_of(
    visual: &Ref<TestBorder>,
    kept: &mut crate::visual::CompositionItemPlacements,
) -> Option<(Ref<Visual>, (f64, f64))> {
    visual.composition_item_placement(kept).map(|placement| (placement.holder, placement.position))
}

/// The composition visual that shows what a visual drew, and the place of the drawing in it, are
/// looked for once for the visuals above it that have no composition visual, and again after one
/// of them moves, gets a composition visual or leaves the tree (section 9.47). A debug build also
/// compares every answer with a walk up the parents, in every test that records a drawing.
#[test]
fn the_place_of_an_item_is_kept_for_the_visuals_above_it_until_one_of_them_changes() {
    let s = CompositorCanvas::new();
    let outer = TestBorder::new();
    outer.set_bounds(Rect::new(100.0, 200.0, 300.0, 300.0));
    let (control, child) = decorator_with_child();
    let sibling = TestBorder::filled(5.0, 15.0, 10.0, 10.0);
    control.add(&sibling);
    outer.add(&control);
    s.canvas.add(&outer);
    s.run_jobs();
    let root: Ref<Visual> = s.root.clone().upcast();
    let mut kept = crate::visual::CompositionItemPlacements::default();

    // The first visual walks up to the root: the three visuals in between are known from then on.
    assert_eq!(Some((root.clone(), (140.0, 260.0))), place_of(&child, &mut kept));
    assert_eq!(3, kept.count());
    assert_eq!(Some((root.clone(), (135.0, 265.0))), place_of(&sibling, &mut kept));
    assert_eq!(Some((root.clone(), (130.0, 250.0))), place_of(&control, &mut kept));
    assert_eq!(3, kept.count());

    // A visual in between moves: what was known is dropped.
    outer.set_bounds(Rect::new(110.0, 200.0, 300.0, 300.0));
    assert_eq!(Some((root.clone(), (145.0, 265.0))), place_of(&sibling, &mut kept));
    assert_eq!(Some((root.clone(), (150.0, 260.0))), place_of(&child, &mut kept));
    assert_eq!(3, kept.count());

    // One gets a composition visual: the visuals below it draw in that one.
    control.set_opacity(0.5);
    s.run_jobs();
    assert!(control.has_composition_visual());
    let holder: Ref<Visual> = control.clone().upcast();
    assert_eq!(Some((holder.clone(), (10.0, 10.0))), place_of(&child, &mut kept));
    assert_eq!(0, kept.count());
    assert_eq!(Some((root.clone(), (140.0, 250.0))), place_of(&control, &mut kept));
    assert_eq!(2, kept.count());

    // The visuals leave the tree: nothing is kept for a visual out of it, or through one.
    s.canvas.remove(&outer);
    let _ = place_of(&control, &mut kept);
    assert_eq!(0, kept.count());
    s.canvas.add(&outer);
    s.run_jobs();
    assert_eq!(Some((root, (140.0, 250.0))), place_of(&control, &mut kept));
    assert_eq!(2, kept.count());
    assert_eq!(Some((holder, (5.0, 15.0))), place_of(&sibling, &mut kept));

    // The renderer keeps nothing between its passes: the visuals it kept would stay alive.
    assert_eq!(0, s.renderer.kept_item_placements());
}

/// The questions a visual has for its place, and those of the visuals beside it, are one search, and the answers are those of the tree after each change (section 9.135).
#[test]
fn the_places_of_the_visuals_below_one_parent_are_found_with_one_search() {
    let s = CompositorCanvas::new();
    let groups: Vec<_> = (0..4)
        .map(|index| {
            let group = TestBorder::new();
            group.set_bounds(Rect::new(20.0 * f64::from(index), 10.0, 20.0, 20.0));
            let children: Vec<_> = (0..8).map(|child| TestBorder::filled(f64::from(child), 1.0, 5.0, 5.0)).collect();
            children.iter().for_each(|child| group.add(child));
            s.canvas.add(&group);
            (group, children)
        })
        .collect();
    s.run_jobs();
    let root: Ref<Visual> = s.root.clone().upcast();
    let mut kept = crate::visual::CompositionItemPlacements::default();
    let mut ask = |x: f64| {
        let before = kept.searches;
        for (index, (_, children)) in groups.iter().enumerate() {
            let left = if index == 0 { x } else { 20.0 * index as f64 };
            for (child, visual) in children.iter().enumerate() {
                for _ in 0..3 {
                    assert_eq!(Some((root.clone(), (left + child as f64, 11.0))), place_of(visual, &mut kept));
                }
            }
        }
        kept.searches - before
    };
    assert_eq!(groups.len(), ask(0.0));
    // The group that was asked for last moves, and the first one.
    groups[3].0.set_bounds(Rect::new(61.0, 10.0, 20.0, 20.0));
    groups[3].0.set_bounds(Rect::new(60.0, 10.0, 20.0, 20.0));
    groups[0].0.set_bounds(Rect::new(3.0, 10.0, 20.0, 20.0));
    assert_eq!(groups.len(), ask(3.0));
    // The parent that was asked for last gets a composition visual: what is below it is told from there.
    let (group, children) = &groups[3];
    group.set_opacity(0.5);
    s.run_jobs();
    let holder: Ref<Visual> = group.clone().upcast();
    assert_eq!(Some((holder, (2.0, 1.0))), place_of(&children[2], &mut kept));
}

/// What is drawn again frame after frame, where nothing moves, has the place it had (section 9.193).
#[test]
fn what_is_drawn_again_where_nothing_moved_is_not_looked_for_again() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_child();
    let sibling = TestBorder::filled(5.0, 15.0, 10.0, 10.0);
    control.add(&sibling);
    s.canvas.add(&control);
    s.run_jobs();
    let color = Cell::new(false);
    let draw = |visual: &Ref<TestBorder>| {
        let is_red = color.replace(!color.get());
        visual.set_background(Some(if is_red { Brushes::red() } else { Brushes::green() }));
        s.run_jobs();
        s.renderer.item_placement_searches()
    };
    let searches = draw(&child);
    for visual in [&child, &sibling, &child] {
        assert_eq!(searches, draw(visual));
    }
    // What is around them moves, and they are found again.
    let offset = |visual: &Ref<TestBorder>| visual.composition_item().unwrap().offset();
    let before = offset(&child);
    let bounds = control.bounds();
    control.set_bounds(Rect::new(bounds.x + 7.0, bounds.y, bounds.width, bounds.height));
    assert!(draw(&child) > searches);
    assert_eq!((before.0 + 7.0, before.1), offset(&child));
    let searches = draw(&sibling);
    assert_eq!(searches, draw(&child));
    // The one above them is on its own, and they are in it.
    control.set_opacity(0.5);
    draw(&child);
    assert_eq!((child.bounds().x, child.bounds().y), offset(&child));
    let searches = draw(&sibling);
    assert_eq!(searches, draw(&child));
    assert_eq!(0, s.renderer.kept_item_placements());
}

/// Emptying the map writes to all the room it has: it has an end, and the places are the same (section 9.129).
#[test]
fn the_places_that_are_kept_are_not_more_than_a_few_hundred() {
    let s = CompositorCanvas::new();
    let groups: Vec<_> = (0..1000)
        .map(|index| {
            let group = TestBorder::new();
            group.set_bounds(Rect::new(f64::from(index % 40) * 20.0, f64::from(index / 40) * 20.0, 20.0, 20.0));
            let child = TestBorder::filled(1.0, 1.0, 5.0, 5.0);
            group.add(&child);
            s.canvas.add(&group);
            child
        })
        .collect();
    s.run_jobs();
    let mut kept = crate::visual::CompositionItemPlacements::default();
    let mut most = 0;
    for child in &groups {
        // Compared with a walk in `composition_item_placement`.
        assert!(place_of(child, &mut kept).is_some());
        most = most.max(kept.count());
    }
    assert_eq!(crate::visual::CompositionItemPlacements::KEPT, most);
}

/// A list is made of a part of the window: a visual with many children, or with much below it, has a composition visual that lists what is
/// below it, and what changes there has that list made again and no other (section 9.129; a counter check `composition_work`).
#[test]
fn composition_work_of_a_change_is_the_list_of_its_part_of_the_window() {
    use crate::diagnostics::perf_counters::{self, PerfCounter};
    use crate::visual::{LISTED_CHILDREN, LISTED_VISUALS};

    let s = CompositorCanvas::new();
    let panel = |children: usize, below: usize| {
        let panel = TestBorder::new();
        panel.set_bounds(Rect::new(0.0, 0.0, 500.0, 500.0));
        for child in 0..children {
            let tile = TestBorder::filled(child as f64, 0.0, 10.0, 10.0);
            for _ in 0..below {
                tile.visual_children().add(TestBorder::filled(1.0, 1.0, 3.0, 3.0).upcast());
            }
            panel.visual_children().add(tile.upcast());
        }
        panel
    };
    // Few children with little below them, many children, and few children with much below them in all.
    let few = LISTED_VISUALS / 2 - 3;
    let (small, wide, tall) = (panel(few, 1), panel(LISTED_CHILDREN + 1, 0), panel(few, 2));
    let around = TestBorder::new();
    around.set_bounds(Rect::new(0.0, 0.0, 500.0, 500.0));
    for panel in [&small, &wide, &tall] {
        around.add(panel);
    }
    s.canvas.add(&around);
    s.run_jobs();
    assert!(!around.has_composition_visual() && !small.has_composition_visual());
    assert!(wide.has_composition_visual() && tall.has_composition_visual());
    assert_eq!(2 * few, server_items(&s, &s.root).len());
    assert_eq!(2, own_visual(&s.root).children().count());
    for (panel, count) in [(&wide, LISTED_CHILDREN + 1), (&tall, 3 * few)] {
        assert_eq!(count, server_items(&s, panel).len());
        assert_shows_what_is_below(&s, panel);
    }
    assert_shows_what_is_below(&s, &s.root);

    let added = TestBorder::filled(200.0, 200.0, 10.0, 10.0);
    let before = perf_counters::snapshot();
    wide.add(&added);
    s.run_jobs();
    if perf_counters::ENABLED {
        assert_eq!(1, perf_counters::snapshot().since(&before).get(PerfCounter::CompositionChildrenListed));
    }
    assert_eq!(LISTED_CHILDREN + 2, server_items(&s, &wide).len());
    s.assert_hit_test_first(205.0, 205.0, None, Some(&added));

    // One that grows is found when it is listed.
    for _ in 0..LISTED_CHILDREN {
        small.add(&TestBorder::filled(300.0, 300.0, 10.0, 10.0));
    }
    s.run_jobs();
    assert!(small.has_composition_visual());
    assert_eq!(0, server_items(&s, &s.root).len());
    assert_shows_what_is_below(&s, &small);
    assert_shows_what_is_below(&s, &s.root);
}

/// A row that leaves a list at one end while another comes in at the other end is a change of the list of rows and the list of the new row: what
/// the rows between show is neither looked at nor told again.
#[test]
fn a_row_that_comes_is_one_entry_of_the_list_around_it() {
    use crate::visual::LISTED_VISUALS;

    let s = CompositorCanvas::new();
    let row = |index: usize| {
        let row = TestBorder::new();
        row.set_bounds(Rect::new(0.0, index as f64 * 10.0, 400.0, 10.0));
        for tile in 0..LISTED_VISUALS / 2 {
            let tile = TestBorder::filled(tile as f64 * 10.0, 0.0, 9.0, 9.0);
            tile.visual_children().add(TestBorder::filled(1.0, 1.0, 3.0, 3.0).upcast());
            row.visual_children().add(tile.upcast());
        }
        // One more than a list may have below one of its entries.
        row.visual_children().add(TestBorder::filled(390.0, 0.0, 5.0, 5.0).upcast());
        row
    };
    let rows: Vec<_> = (0..8).map(row).collect();
    let list = TestBorder::new();
    list.set_bounds(Rect::new(0.0, 0.0, 400.0, 100.0));
    rows.iter().for_each(|row| list.visual_children().add(row.clone().upcast()));
    s.canvas.add(&list);
    s.run_jobs();
    assert!(rows.iter().all(|row| row.has_composition_visual()) && !list.has_composition_visual());
    let kept = server_items(&s, &rows[3]);
    assert_eq!(2 * (LISTED_VISUALS / 2) + 1, kept.len());

    list.remove(&rows[0]);
    let last = row(8);
    list.add(&last);
    s.run_jobs();
    assert!(last.has_composition_visual());
    assert_eq!(8, own_visual(&s.root).children().count());
    assert!(server_items(&s, &rows[3]).iter().zip(&kept).all(|(now, before)| Rc::ptr_eq(now, before)));
    assert_shows_what_is_below(&s, &last);
    assert_shows_what_is_below(&s, &s.root);
}

/// A panel that draws nothing and gets another size, while nothing in it moves, has nothing drawn again, though it has a composition visual (section
/// 9.131). What its size does show is drawn: its background, its clip and the mask over it.
#[test]
fn another_size_is_drawn_where_it_is_seen() {
    use crate::visual::LISTED_CHILDREN;

    let s = CompositorCanvas::new();
    let panel = TestBorder::new();
    let size = |width: f64| panel.set_bounds(Rect::new(10.0, 10.0, width, 50.0));
    size(300.0);
    let children: Vec<_> = (0..=LISTED_CHILDREN).map(|index| TestBorder::filled(index as f64 * 2.0, 0.0, 1.0, 10.0)).collect();
    children.iter().for_each(|child| panel.add(child));
    s.canvas.add(&panel);
    s.run_jobs();
    assert!(panel.has_composition_visual());
    let drawn = |change: &dyn Fn()| {
        s.events.rects.borrow_mut().clear();
        change();
        s.run_jobs();
        let rects = s.events.rects.borrow().clone();
        rects
    };
    assert!(!drawn(&|| panel.set_background(Some(Brushes::red()))).is_empty());
    assert!(!drawn(&|| size(290.0)).is_empty(), "its background is narrower");
    assert!(!drawn(&|| panel.set_background(None)).is_empty());
    for width in [280.0, 310.0, 50.0] {
        assert_eq!(drawn(&|| size(width)), [], "nothing of it is seen");
        assert_shows_what_is_below(&s, &panel);
    }
    // It is where it is with any size, and a child that moves is drawn with it.
    s.assert_hit_test_first(12.5, 15.0, None, Some(&children[1]));
    assert!(!drawn(&|| children[1].set_bounds(Rect::new(2.0, 5.0, 1.0, 10.0))).is_empty());

    assert!(!drawn(&|| panel.set_clip_to_bounds(true)).is_empty());
    assert!(!drawn(&|| size(60.0)).is_empty(), "its clip is wider");
    assert!(!drawn(&|| panel.set_clip_to_bounds(false)).is_empty());
    assert_eq!(drawn(&|| size(70.0)), []);
    assert!(!drawn(&|| panel.set_opacity_mask(Some(Brushes::red()))).is_empty());
    assert!(!drawn(&|| size(80.0)).is_empty(), "its mask is of its size");
    assert!(!drawn(&|| panel.set_opacity_mask(None)).is_empty());

    // Turned around its middle, it is elsewhere with another size.
    let turned = Matrix::create_rotation(std::f64::consts::FRAC_PI_2);
    panel.set_render_transform(Some(Rc::new(crate::media::immutable::ImmutableTransform::new(turned))));
    s.run_jobs();
    assert!(!drawn(&|| size(90.0)).is_empty(), "its middle is elsewhere");
}

/// What is far outside the clip above is drawn when it comes near: also below a visual that has a composition visual for the number of its
/// children alone (section 9.129), and not below one whose composition visual was given out, which may be shown elsewhere.
#[test]
fn what_is_far_outside_the_clip_is_not_drawn_below_a_long_list() {
    for given_out in [false, true] {
        let s = CompositorCanvas::new();
        let viewport = TestBorder::new();
        viewport.set_bounds(Rect::new(0.0, 0.0, 100.0, 200.0));
        viewport.set_clip_to_bounds(true);
        let list = TestBorder::new();
        list.set_bounds(Rect::new(0.0, 0.0, 100.0, 3000.0));
        let rows: Vec<_> = (0..300)
            .map(|index| {
                let row = TestBorder::filled(0.0, f64::from(index) * 10.0, 100.0, 9.0);
                list.visual_children().add(row.clone().upcast());
                row
            })
            .collect();
        viewport.add(&list);
        s.canvas.add(&viewport);
        if given_out {
            list.composition_visual().expect("in a tree");
        }
        s.run_jobs();
        assert!(list.has_composition_visual());
        if given_out {
            assert_eq!(300, server_items(&s, &list).len());
            continue;
        }
        // The clip and 256 around it.
        assert_eq!(46, server_items(&s, &list).len());
        s.assert_hit_test_first(5.0, 55.0, None, Some(&rows[5]));
        list.set_bounds(Rect::new(0.0, -1000.0, 100.0, 3000.0));
        s.run_jobs();
        // And the 72 near the clip now: the rows between were never near it.
        assert_eq!(46 + 72, server_items(&s, &list).len());
        assert_shows_what_is_below(&s, &list);
        s.assert_hit_test_first(5.0, 55.0, None, Some(&rows[105]));
    }
}

/// The bounds and changes of a list of many items are asked for by blocks of ranges: what is drawn, what is dirty and where a list ends are
/// those of the items, at the borders of the blocks as well.
#[test]
fn a_list_of_more_items_than_a_block_draws_what_changed() {
    let s = CompositorCanvas::new();
    let tiles: Vec<_> = (0..9000)
        .map(|index| {
            let tile = TestBorder::filled(f64::from(index % 100) * 10.0, f64::from(index / 100) * 10.0, 8.0, 8.0);
            s.canvas.visual_children().add(tile.clone().upcast());
            tile
        })
        .collect();
    s.renderer.recalculate_children(&s.canvas);
    s.run_jobs();
    assert_eq!(9000, server_items(&s, &s.canvas).len());
    for index in [0, 63, 64, 4095, 4096, 4097, 8191, 8192, 8999] {
        s.events.rects.borrow_mut().clear();
        tiles[index].set_background(Some(Brushes::blue()));
        let (x, y) = ((index % 100) as f64 * 10.0, (index / 100) as f64 * 10.0);
        s.assert_rects(&[Rect::new(x, y, 8.0, 8.0)]);
        s.events.rects.borrow_mut().clear();
        s.assert_rects(&[]);
    }
    // One less, at the end of a block: the ones after it are in other ranges, and in another block.
    s.events.rects.borrow_mut().clear();
    s.canvas.remove(&tiles[4095]);
    s.assert_rects(&[Rect::new(950.0, 400.0, 8.0, 8.0)]);
    s.events.rects.borrow_mut().clear();
    tiles[4096].set_background(Some(Brushes::green()));
    s.assert_rects(&[Rect::new(960.0, 400.0, 8.0, 8.0)]);
    assert_shows_what_is_below(&s, &s.canvas);
}

#[test]
fn a_visual_that_is_an_item_gets_a_composition_visual_with_its_drawing() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_child();
    s.canvas.add(&control);
    s.run_jobs();
    let item = item_of(&child);
    let data = item.data().expect("a drawing");

    // Asked for: the drawing of the item is the one of the composition visual.
    let child_visual: Rc<super::CompositionVisual> = (*child.composition_visual().expect("in a tree")).clone();
    assert!(child.composition_item().is_none());
    assert!(item.data().is_none());
    assert!(Rc::ptr_eq(&data, &draw_list_of(&child_visual).expect("the drawing of the item")));
    // It is hit where it is before a frame is rendered with the composition visual.
    let hit = vec![child.clone().upcast::<Visual>()];
    let first = Some(child.clone().upcast::<Visual>());
    assert_eq!(hit, s.renderer.hit_test(Point::new(45.0, 65.0), &s.root, None));
    assert_eq!(first, s.renderer.hit_test_first(Point::new(45.0, 65.0), &s.root, None));
    assert_eq!(hit, s.renderer.hit_test(Point::new(15.0, 15.0), &control, None));
    assert_eq!(first, s.renderer.hit_test_first(Point::new(15.0, 15.0), &control, None));
    assert_eq!(hit, s.renderer.hit_test(Point::new(5.0, 5.0), &child, None));
    assert!(s.renderer.hit_test(Point::new(35.0, 55.0), &s.root, None).is_empty());

    s.events.rects.borrow_mut().clear();
    s.assert_rects(&[Rect::new(40.0, 60.0, 20.0, 10.0)]);
    assert!(item_elements(&s.root).is_empty());
    assert!(server_items(&s, &s.root).is_empty());
    assert!(Rc::ptr_eq(&composition_parent(&child), &own_visual(&control)));
    assert_eq!(Vector3D::new(10.0, 10.0, 0.0), child_visual.offset());
    assert!(Rc::ptr_eq(&data, &draw_list_of(&child_visual).expect("the drawing of the item")));
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
    s.assert_hit_test_first(45.0, 65.0, None, Some(&child));

    // It is not an item again for as long as it is in the tree.
    child.set_background(Some(Brushes::blue()));
    s.run_jobs();
    assert!(child.composition_item().is_none());
    assert!(Rc::ptr_eq(&child_visual, &own_visual(&child)));
    assert!(item_elements(&control).is_empty());

    // One that sets what the compositor applies gets its composition visual in the update
    // pass, with the drawing it has.
    let other = TestBorder::filled(200.0, 200.0, 20.0, 10.0);
    s.canvas.add(&other);
    s.run_jobs();
    let other_data = item_of(&other).data().expect("a drawing");
    s.events.rects.borrow_mut().clear();
    other.set_opacity(0.5);
    s.assert_rects(&[Rect::new(200.0, 200.0, 20.0, 10.0)]);
    assert!(other.has_composition_visual());
    assert!(other.composition_item().is_none());
    assert!(Rc::ptr_eq(&other_data, &draw_list_of(&own_visual(&other)).expect("the drawing of the item")));
    assert_eq!(0.5, own_visual(&other).opacity());
    s.assert_hit_test(205.0, 205.0, None, &[&other]);

    // Hidden, it is neither shown nor hit. It stays an item, one that is hidden: its
    // visibility is not something it needs a composition visual of its own for.
    let hidden = TestBorder::filled(300.0, 300.0, 20.0, 10.0);
    s.canvas.add(&hidden);
    s.assert_hit_test(305.0, 305.0, None, &[&hidden]);
    s.events.rects.borrow_mut().clear();
    hidden.set_is_visible(false);
    s.assert_rects(&[Rect::new(300.0, 300.0, 20.0, 10.0)]);
    s.assert_hit_test(305.0, 305.0, None, &[]);
    assert!(!hidden.has_composition_visual());
    assert!(!item_of(&hidden).is_visible());

    // Shown again, the item is shown and hit where it was.
    hidden.set_is_visible(true);
    s.assert_rects(&[Rect::new(300.0, 300.0, 20.0, 10.0)]);
    s.assert_hit_test(305.0, 305.0, None, &[&hidden]);
    assert!(item_of(&hidden).is_visible());
}

#[test]
fn an_item_of_a_visual_that_leaves_and_returns_is_kept_as_a_composition_visual_is() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_child();
    s.canvas.add(&control);
    s.run_jobs();
    let item = item_of(&child);
    let data = item.data().expect("a drawing");
    let on_server = server_items(&s, &s.root)[0].clone();
    let objects = s.compositor.server().object_count();

    // Back in the same pass: the item is the one it was, and nothing of it is sent.
    s.canvas.remove(&control);
    assert!(item.is_departed());
    // A visual that is out of the tree is not hit through what is kept for it.
    assert!(s.renderer.hit_test(Point::new(45.0, 65.0), &s.root, None).is_empty());
    assert!(s.renderer.hit_test_first(Point::new(45.0, 65.0), &s.root, None).is_none());
    s.canvas.add(&control);
    assert!(!item.is_departed());
    s.run_jobs();
    assert!(Rc::ptr_eq(&item, &item_of(&child)));
    assert!(Rc::ptr_eq(&data, &item.data().expect("a drawing")));
    assert!(item.is_held_by(&own_visual(&s.root)));
    assert!(Rc::ptr_eq(&on_server, &server_items(&s, &s.root)[0]));
    assert_eq!(objects, s.compositor.server().object_count());
    s.assert_hit_test(45.0, 65.0, None, &[&child]);

    // Out for a pass: it is released, and what is shown when the visual is back is new.
    s.canvas.remove(&control);
    s.run_jobs();
    assert!(child.composition_item().is_none());
    assert!(item.data().is_none());
    assert!(item_elements(&s.root).is_empty());
    assert!(server_items(&s, &s.root).is_empty());
    s.assert_hit_test(45.0, 65.0, None, &[]);
    s.canvas.add(&control);
    s.run_jobs();
    let item = item_of(&child);
    assert_eq!((40.0, 60.0), item.offset());
    // The disposal of dropped objects rides on a later batch.
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert_eq!(objects, s.compositor.server().object_count());
    s.assert_hit_test(45.0, 65.0, None, &[&child]);

    // Taken out for a pool: it is kept for as many passes as the pool has it, and is not shown.
    let data = item.data().expect("a drawing");
    let kept = take_out_for_a_pool(&s, &control);
    assert!(kept.is_some());
    for _ in 0..3 {
        s.canvas.invalidate_visual();
        s.run_jobs();
    }
    assert!(item.is_departed());
    assert!(Rc::ptr_eq(&item, &child.composition_item().expect("kept")));
    assert!(item_elements(&s.root).is_empty());
    assert!(server_items(&s, &s.root).is_empty());
    s.assert_hit_test(45.0, 65.0, None, &[]);
    s.canvas.add(&control);
    drop(kept);
    s.run_jobs();
    assert!(!item.is_departed());
    assert!(Rc::ptr_eq(&item, &item_of(&child)));
    assert!(Rc::ptr_eq(&data, &item.data().expect("a drawing")));
    assert_eq!(visuals(&[&child]), item_elements(&s.root));
    assert_eq!(1, server_items(&s, &s.root).len());
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert_eq!(objects, s.compositor.server().object_count());
    s.assert_hit_test(45.0, 65.0, None, &[&child]);

    // What the pool lets go of while the visual is out is released.
    let kept = take_out_for_a_pool(&s, &control);
    s.run_jobs();
    assert!(child.composition_item().is_some());
    drop(kept);
    s.run_jobs();
    assert!(child.composition_item().is_none());
    assert!(item.data().is_none());
    s.canvas.add(&control);
    s.run_jobs();
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert_eq!(objects, s.compositor.server().object_count());
    s.assert_hit_test(45.0, 65.0, None, &[&child]);
}

/// The row of `composition_work_of_a_row_taken_out_of_the_tree_and_put_back` with a cell that
/// is an item: the one composition visual of the row is what is kept, and made again.
#[test]
fn composition_work_of_a_row_of_items_taken_out_of_the_tree_and_put_back() {
    use crate::diagnostics::perf_counters::{self, PerfCounter};

    let s = CompositorCanvas::new();
    let (row, cell) = clipping_decorator_with_child();
    s.canvas.add(&row);
    s.run_jobs();
    s.canvas.invalidate_visual();
    s.run_jobs();
    let objects = s.compositor.server().object_count();
    let item = item_of(&cell);

    let before = perf_counters::snapshot();
    for _ in 0..8 {
        s.canvas.remove(&row);
        s.canvas.add(&row);
        s.run_jobs();
    }
    let work = perf_counters::snapshot().since(&before);
    assert_eq!(objects, s.compositor.server().object_count());
    assert!(Rc::ptr_eq(&item, &item_of(&cell)));
    assert!(!cell.has_composition_visual());
    if perf_counters::ENABLED {
        assert_eq!(0, work.get(PerfCounter::CompositionVisualsCreated));
        assert_eq!(8, work.get(PerfCounter::CompositionVisualsKept));
        assert_eq!(8, work.get(PerfCounter::DrawingItemsKept));
    }

    let before = perf_counters::snapshot();
    s.canvas.remove(&row);
    s.run_jobs();
    s.canvas.add(&row);
    s.run_jobs();
    s.canvas.invalidate_visual();
    s.run_jobs();
    let work = perf_counters::snapshot().since(&before);
    assert_eq!(objects, s.compositor.server().object_count());
    assert!(!cell.has_composition_visual());
    if perf_counters::ENABLED {
        assert_eq!(1, work.get(PerfCounter::CompositionVisualsCreated));
        assert_eq!(0, work.get(PerfCounter::CompositionVisualsKept));
        assert_eq!(0, work.get(PerfCounter::DrawingItemsKept));
    }

    let item = item_of(&cell);
    let before = perf_counters::snapshot();
    for _ in 0..8 {
        let kept = row.leave_tree_keeping_composition_visuals(|| s.canvas.remove(&row));
        for _ in 0..3 {
            s.canvas.invalidate_visual();
            s.run_jobs();
        }
        s.canvas.add(&row);
        drop(kept);
        s.run_jobs();
    }
    let work = perf_counters::snapshot().since(&before);
    assert_eq!(objects, s.compositor.server().object_count());
    assert!(Rc::ptr_eq(&item, &item_of(&cell)));
    if perf_counters::ENABLED {
        assert_eq!(0, work.get(PerfCounter::CompositionVisualsCreated));
        assert_eq!(8, work.get(PerfCounter::CompositionVisualsKept));
        assert_eq!(8, work.get(PerfCounter::DrawingItemsKept));
    }
}

/// What the composition visual of `holder` shows, on both threads, is what is under it now: as many items and child visuals as a walk of the
/// tree finds, in its order, with the clips around them.
fn assert_shows_what_is_below(s: &CompositorCanvas, holder: &Visual) {
    use super::ScopedItem;
    use super::CompositionEntry;

    let shown = own_visual(holder);
    let mut entries = Vec::new();
    holder.collect_composition_entries(&mut entries);
    let (mut items, mut positions) = (Vec::new(), Vec::new());
    for entry in &entries {
        match entry {
            CompositionEntry::Item(_, item) => items.push(item.clone()),
            CompositionEntry::Visual(_) => positions.push(items.len()),
        }
    }
    let list = shown.draw_items();
    let count = list.map_or(0, |list| list.count());
    let on_server = server_items(s, holder);
    assert_eq!((items.len(), items.len()), (count, on_server.len()));
    for (index, item) in items.iter().enumerate() {
        let listed = list.and_then(|list| list.item_at(index)).expect("an item of the list");
        assert!(Rc::ptr_eq(item, &listed), "the item {index} is another one");
        assert_eq!(index as u32, item.index());
        let there = &on_server[index];
        assert_eq!((item.offset(), item.clip()), (there.place_in_clip(), there.clip()), "the item {index}");
        assert_eq!(item.position(), there.offset(), "where the item {index} is");
        assert_eq!((item.below(), item.scope()), (there.below(), there.scope()), "the clips around the item {index}");
        // The nearest item before it that says it cuts it.
        let around = (0..index).rev().find(|&around| around + items[around].below() as usize >= index);
        assert_eq!(around.map_or(u32::MAX, |around| around as u32), item.scope(), "the clip around the item {index}");
    }
    let children = shown.children();
    assert_eq!(positions.len(), children.count());
    if let Some(list) = list {
        assert_eq!(positions, (0..children.count()).map(|child| list.position(child)).collect::<Vec<_>>());
    }
}

/// Children that change places have what they drew change places in the list that shows it, and nothing is listed again (section 9.128, not
/// from upstream; a counter check `composition_work`).
#[test]
fn composition_work_of_children_that_change_places() {
    use crate::diagnostics::perf_counters::{self, PerfCounter};

    let s = CompositorCanvas::new();
    // Without a composition visual, as a panel without a background: the root shows the tiles.
    let panel = TestBorder::new();
    panel.set_bounds(Rect::new(0.0, 0.0, 400.0, 100.0));
    let tiles: Vec<(Ref<TestBorder>, Ref<TestBorder>)> = (0..6)
        .map(|index| {
            let tile = TestBorder::filled(f64::from(index) * 10.0, 0.0, 30.0, 20.0);
            tile.set_clip_to_bounds(true);
            let label = TestBorder::filled(5.0, 5.0, 50.0, 5.0);
            tile.add(&label);
            panel.add(&tile);
            (tile, label)
        })
        .collect();
    s.canvas.add(&panel);
    s.run_jobs();
    assert!(!panel.has_composition_visual() && !tiles[0].0.has_composition_visual());

    let listed = |change: &dyn Fn()| {
        let before = perf_counters::snapshot();
        change();
        s.run_jobs();
        perf_counters::snapshot().since(&before).get(PerfCounter::CompositionChildrenListed)
    };
    let assert_listed = |expected, count| {
        if perf_counters::ENABLED {
            assert_eq!(expected, count);
        }
    };
    let assert_order = |order: &[usize]| {
        let expected: Vec<_> = order.iter().flat_map(|&tile| [&tiles[tile].0, &tiles[tile].1]).collect();
        assert_eq!(visuals(&expected), item_elements(&s.root));
        assert_shows_what_is_below(&s, &s.root);
    };
    assert_order(&[0, 1, 2, 3, 4, 5]);
    let children = panel.visual_children();

    s.events.rects.borrow_mut().clear();
    assert_listed(0, listed(&|| children.move_item(1, 2)));
    assert_order(&[0, 2, 1, 3, 4, 5]);
    // The one that is over the other now is drawn there.
    s.assert_hit_test_first(25.0, 2.0, None, Some(&tiles[1].0));
    assert!(!s.events.rects.borrow().is_empty(), "what changed places is drawn again");
    // To the front, to the back, more than one, and more than once in a frame.
    assert_listed(0, listed(&|| children.move_item(5, 0)));
    assert_order(&[5, 0, 2, 1, 3, 4]);
    assert_listed(0, listed(&|| children.move_range(0, 2, 4)));
    assert_order(&[2, 1, 3, 5, 0, 4]);
    // More of them than the places they move on by: the first of them is before its old place.
    assert_listed(0, listed(&|| children.move_range(2, 3, 3)));
    assert_order(&[2, 3, 5, 0, 1, 4]);
    assert_listed(0, listed(&|| children.move_range(1, 3, 4)));
    assert_order(&[2, 1, 3, 5, 0, 4]);
    assert_listed(0, listed(&|| {
        children.move_item(0, 1);
        children.move_item(4, 5);
        children.move_item(1, 3);
    }));
    assert_order(&[1, 3, 5, 2, 4, 0]);
    // There and back.
    assert_listed(0, listed(&|| {
        children.move_item(0, 5);
        children.move_item(5, 0);
    }));
    assert_order(&[1, 3, 5, 2, 4, 0]);

    // With another change in the same frame the list is made anew, once.
    assert_listed(1, listed(&|| {
        children.move_item(0, 1);
        panel.remove(&tiles[2].0);
        children.move_item(3, 4);
    }));
    assert_order(&[3, 1, 5, 0, 4]);
    // One with a composition visual is not in the list of items: children that change places around it are listed.
    tiles[5].0.composition_visual().expect("in a tree");
    s.run_jobs();
    assert_shows_what_is_below(&s, &s.root);
    let before = perf_counters::snapshot();
    children.move_item(2, 0);
    s.run_jobs();
    if perf_counters::ENABLED {
        assert_ne!(0, perf_counters::snapshot().since(&before).get(PerfCounter::CompositionChildrenListed));
    }
    assert_shows_what_is_below(&s, &s.root);
}

/// Any changes of any tree: what is shown is what is below, whether the lists were made anew or children changed places in them.
#[test]
fn what_is_shown_is_what_is_below_after_any_moves() {
    fn next(seed: &mut u64, below: usize) -> usize {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*seed >> 33) as usize % below
    }
    fn border(seed: &mut u64) -> Ref<TestBorder> {
        let place = |seed: &mut u64| next(seed, 60) as f64;
        let bounds = Rect::new(place(seed), place(seed), 20.0 + place(seed), 20.0 + place(seed));
        let border = TestBorder::new();
        border.set_bounds(bounds);
        border.layer.set(next(seed, 12) == 0);
        if next(seed, 3) != 0 {
            border.set_background(Some(Brushes::red()));
        }
        border.set_clip_to_bounds(next(seed, 3) == 0);
        border
    }

    for seed in 1..=60u64 {
        let mut seed = seed;
        let s = CompositorCanvas::new();
        let mut all = vec![border(&mut seed)];
        s.canvas.add(&all[0]);
        for _ in 0..40 {
            let child = border(&mut seed);
            // Under one of the first of them, so that some have many children.
            let parent = next(&mut seed, all.len().min(12));
            all[parent].add(&child);
            all.push(child);
        }
        s.run_jobs();
        for _ in 0..60 {
            for _ in 0..1 + next(&mut seed, 3) {
                let changed = all[next(&mut seed, 12)].clone();
                let children = changed.visual_children();
                let count = children.count();
                match next(&mut seed, 16) {
                    0..=8 if count > 1 => children.move_item(next(&mut seed, count), next(&mut seed, count)),
                    9 | 10 if count > 2 => {
                        let from = next(&mut seed, count - 1);
                        let (moved, to) = (1 + next(&mut seed, count - from), next(&mut seed, count));
                        // Towards the end the place is that of the last of them, which has the others before it.
                        if to <= from || to + 1 >= moved {
                            children.move_range(from, moved, to);
                        }
                    }
                    11 => changed.set_clip_to_bounds(!changed.clip_to_bounds()),
                    12 => changed.set_background(if next(&mut seed, 2) == 0 { None } else { Some(Brushes::blue()) }),
                    13 => changed.set_bounds(Rect::new(next(&mut seed, 60) as f64, 3.0, 40.0, 30.0)),
                    14 if count > 1 => {
                        let child = children.get(next(&mut seed, count));
                        children.remove(&child);
                        children.add(child);
                    }
                    15 if next(&mut seed, 4) == 0 && count > 0 => children.get(next(&mut seed, count)).set_z_index(1),
                    _ => {}
                }
            }
            s.run_jobs();
            for shown in all.iter().map(|border| -> &Visual { border }).chain([&*s.root as &Visual]) {
                if shown.is_attached_to_visual_tree() && shown.has_composition_visual() {
                    assert_shows_what_is_below(&s, shown);
                }
            }
        }
    }
}

/// Children that come to a long panel, leave it or show something else are the ones that are listed again: the list keeps what the others show
/// (section 9.134, not from upstream).
#[test]
fn composition_work_of_children_that_come_and_leave_is_theirs() {
    use crate::visual::{LISTED_CHILDREN, LISTED_FOR_TESTS};

    const CHILDREN: usize = 40 * LISTED_CHILDREN;
    let s = CompositorCanvas::new();
    let panel = TestBorder::new();
    panel.set_bounds(Rect::new(0.0, 0.0, 400.0, 100.0));
    let tile = |index: usize| TestBorder::filled((index % 100) as f64 * 4.0, (index / 100) as f64 * 4.0, 3.0, 3.0);
    let tiles: Vec<_> = (0..CHILDREN).map(tile).collect();
    let children = panel.visual_children();
    children.add_range(tiles.iter().map(|tile| tile.clone().upcast()));
    s.canvas.add(&panel);
    s.run_jobs();
    let items: Vec<_> = tiles.iter().map(|tile| item_of(tile)).collect();

    // How many visuals are looked at to list what a change changed.
    let of_change = |change: &dyn Fn()| {
        LISTED_FOR_TESTS.set(0);
        change();
        s.run_jobs();
        let listed = LISTED_FOR_TESTS.get();
        assert_shows_what_is_below(&s, &panel);
        listed
    };

    // One that comes in the middle, one that leaves, one that leaves and comes back at the end.
    let new = tile(7);
    assert!(of_change(&|| children.insert(CHILDREN / 2, new.clone().upcast())) <= 1);
    assert!(of_change(&|| assert!(children.remove(&tiles[3].clone().upcast()))) <= 1);
    assert!(of_change(&|| {
        children.remove(&tiles[5].clone().upcast());
        children.add(tiles[5].clone().upcast());
    }) <= 2);
    // One that draws from now on, one that draws no more, one that gets something below it.
    assert!(of_change(&|| tiles[9].set_background(None)) <= 1);
    assert!(of_change(&|| tiles[9].set_background(Some(Brushes::blue()))) <= 1);
    let below = TestBorder::filled(1.0, 1.0, 1.0, 1.0);
    assert!(of_change(&|| tiles[11].visual_children().add(below.clone().upcast())) <= 2);
    assert!(of_change(&|| tiles[11].set_clip_to_bounds(true)) <= 2);
    // Many of them: the first ones to the end, in one frame.
    assert!(of_change(&|| {
        for tile in &tiles[20..60] {
            children.remove(&tile.clone().upcast());
            children.add(tile.clone().upcast());
        }
    }) <= 40);
    // The drawings of all that stayed are the ones they were, and those that came back have theirs.
    for (index, (tile, item)) in tiles.iter().zip(&items).enumerate().filter(|(index, _)| ![3, 9].contains(index)) {
        assert!(Rc::ptr_eq(item, &item_of(tile)), "the item of the tile {index} is another one");
    }
    // One that gets a composition visual is an entry of another kind.
    tiles[100].composition_visual().expect("in a tree");
    s.run_jobs();
    assert_shows_what_is_below(&s, &panel);
    // What comes around it is painted before it or after it.
    assert!(of_change(&|| {
        let at = children.index_of(&tiles[100].clone().upcast()).expect("a child");
        children.insert(at, tile(300).upcast());
        children.insert(at + 2, tile(301).upcast());
        children.add(tile(302).upcast());
        children.insert(0, tile(303).upcast());
    }) <= 4);
}

/// One of 100 children that gets a composition visual of its own, or leaves with it and comes back, is the only one that is listed and that the render thread
/// is told of; so it is where one below it gets it, where the others have one too, and for its shadow (section 9.230, not from upstream).
#[test]
fn composition_work_of_a_child_that_gets_a_visual_of_its_own_is_its_own() {
    use super::transport::ITEMS_WRITTEN_FOR_TESTS;
    use crate::visual::LISTED_FOR_TESTS;

    const CHILDREN: usize = 100;
    let s = CompositorCanvas::new();
    let panel = TestBorder::new();
    panel.set_bounds(Rect::new(0.0, 0.0, 400.0, 100.0));
    // Rows, with something to focus in each of them.
    let part = |index: usize| TestBorder::filled((index % 10) as f64 * 2.0, 1.0, 1.0, 1.0);
    let rows: Vec<_> = (0..CHILDREN).map(|index| TestBorder::filled((index % 20) as f64 * 20.0, (index / 20) as f64 * 10.0, 18.0, 8.0)).collect();
    let parts: Vec<_> = rows.iter().enumerate().map(|(index, row)| {
        let parts = [part(index), part(index + 1)];
        parts.iter().for_each(|part| row.add(part));
        parts
    }).collect();
    let children = panel.visual_children();
    children.add_range(rows.iter().map(|row| row.clone().upcast()));
    s.canvas.add(&panel);
    s.run_jobs();
    // The panel shows them.
    own(&panel);
    s.run_jobs();

    // How many visuals are looked at to list what changed, and how many child visuals the render thread is told.
    fn own(visual: &Visual) -> Rc<super::CompositionVisual> {
        (*visual.composition_visual().expect("in a tree")).clone()
    }
    let of_change = |change: &dyn Fn()| {
        LISTED_FOR_TESTS.set(0);
        ITEMS_WRITTEN_FOR_TESTS.set(0);
        change();
        s.run_jobs();
        let work = (LISTED_FOR_TESTS.get(), ITEMS_WRITTEN_FOR_TESTS.get());
        assert_shows_what_is_below(&s, &panel);
        work
    };
    let is_few = |work: (usize, usize)| assert!(work.0 <= 6 && work.1 <= 2, "{work:?}");
    // The render thread is told of one range of the list: from where a child was to where it is.
    let is_from_here_to_there = |work: (usize, usize)| assert!(work.0 <= 6 && work.1 <= 8, "{work:?}");
    let leave = |row: usize| assert!(children.remove(&rows[row].clone().upcast()));
    let come = |row: usize, at: usize| children.insert(at, rows[row].clone().upcast());

    // The first one of all, and then others before, after and beside it.
    for row in [50, 0, 99, 51, 49, 20] {
        is_few(of_change(&|| drop(own(&rows[row]))));
    }
    // One below a child, and then the other one.
    for part in [&parts[30][1], &parts[30][0], &parts[31][0], &parts[98][1]] {
        is_few(of_change(&|| drop(own(part))));
    }
    // They leave with it and come back: where they were, somewhere else, and in one frame.
    for (row, at) in [(50, 50), (0, 0), (99, 99), (30, 30), (51, 7), (20, 80)] {
        is_few(of_change(&|| leave(row)));
        is_few(of_change(&|| come(row, at)));
    }
    is_from_here_to_there(of_change(&|| {
        leave(49);
        come(49, 3);
    }));
    is_from_here_to_there(of_change(&|| {
        leave(31);
        come(31, 60);
    }));
    // One that gets it and leaves before a frame, with what it drew.
    is_few(of_change(&|| {
        own(&rows[70]);
        leave(70);
    }));
    is_few(of_change(&|| come(70, 70)));

    // All of them have one.
    rows.iter().for_each(|row| drop(own(row)));
    s.run_jobs();
    for (row, at) in [(50, 50), (0, 99), (99, 1), (30, 30)] {
        is_few(of_change(&|| leave(row)));
        is_few(of_change(&|| come(row, at)));
    }
}

/// A hidden visual lets go of a drawing that holds a brush, and the list it was in keeps what the others show (section 9.134).
#[test]
fn a_hidden_visual_that_lets_its_drawing_go_leaves_the_rest_of_the_list() {
    use crate::visual::{LISTED_CHILDREN, LISTED_FOR_TESTS};

    let s = CompositorCanvas::new();
    let geometry = RectangleGeometry::with_rect(Rect::new(0.0, 0.0, 10.0, 10.0));
    let brush = DrawingBrush::with_drawing(&rectangle_drawing(Brushes::red(), &geometry));
    let tiles: Vec<_> = (0..10 * LISTED_CHILDREN)
        .map(|index| TestBorder::filled((index % 40) as f64 * 5.0, (index / 40) as f64 * 5.0, 4.0, 4.0))
        .collect();
    tiles.iter().for_each(|tile| s.canvas.add(tile));
    let hidden = &tiles[70];
    hidden.set_background(Some((&brush).into()));
    s.run_jobs();
    assert!(item_of(hidden).data().is_some_and(|data| data.has_retained_resources()));

    LISTED_FOR_TESTS.set(0);
    hidden.set_is_visible(false);
    hidden.invalidate_visual();
    s.run_jobs();
    assert!(LISTED_FOR_TESTS.get() <= 1);
    assert!(hidden.composition_item().is_none());
    assert_shows_what_is_below(&s, &s.root);
}

/// A list whose items change in every frame has the room for them from the frame before, and gives it back when far fewer change.
#[test]
fn the_room_for_changed_items_is_kept_while_as_many_change() {
    const TILES: usize = 300;
    let s = CompositorCanvas::new();
    let tiles: Vec<_> = (0..TILES).map(|index| TestBorder::filled((index % 40) as f64 * 5.0, (index / 40) as f64 * 5.0, 4.0, 4.0)).collect();
    tiles.iter().for_each(|tile| s.canvas.add(tile));
    s.run_jobs();
    let holder = item_of(&tiles[0]).holder().expect("in a list");
    let room = || holder.draw_items().expect("a list").room_for_changes();
    let recolor = |count: usize, brush: Rc<dyn IBrush>| {
        tiles[..count].iter().for_each(|tile| tile.set_background(Some(brush.clone())));
        s.run_jobs();
        room()
    };

    let first = recolor(TILES, Brushes::blue());
    assert!((TILES..=4 * TILES).contains(&first), "room for {first}");
    // As many, and somewhat fewer: nothing grows.
    assert_eq!(first, recolor(TILES, Brushes::red()));
    assert_eq!(first, recolor(TILES / 2, Brushes::blue()));
    // One: the room is given back.
    assert!(recolor(1, Brushes::red()) <= 4);
    assert_shows_what_is_below(&s, &s.root);
}

/// The children that are to be listed again are found in a long panel by no more than two walks over it, however many they are and in which order
/// they changed, also where nothing says where they are: a row that draws nothing itself gets something below it (section 9.134).
#[test]
fn children_that_change_in_a_long_panel_are_found_together() {
    use crate::visual::{LISTED_FOR_TESTS, SEARCHED_FOR_TESTS};

    const ROWS: usize = 3000;
    const CHANGED: usize = ROWS / 5;
    let s = CompositorCanvas::new();
    let panel = TestBorder::new();
    panel.set_bounds(Rect::new(0.0, 0.0, 400.0, 100.0));
    let rows: Vec<_> = (0..ROWS).map(|_| TestBorder::new()).collect();
    for (index, row) in rows.iter().enumerate() {
        row.set_bounds(Rect::new((index % 100) as f64 * 4.0, (index / 100) as f64 * 3.0, 3.0, 3.0));
    }
    panel.visual_children().add_range(rows.iter().map(|row| row.clone().upcast()));
    s.canvas.add(&panel);
    s.run_jobs();

    let add_below = |changed: &mut dyn Iterator<Item = usize>| {
        SEARCHED_FOR_TESTS.set(0);
        LISTED_FOR_TESTS.set(0);
        for row in changed {
            rows[row].visual_children().add(TestBorder::filled(0.0, 0.0, 2.0, 2.0).upcast());
        }
        s.run_jobs();
        assert!(LISTED_FOR_TESTS.get() < ROWS, "the whole list was made again");
        assert!(SEARCHED_FOR_TESTS.get() <= 2 * ROWS, "{} looks", SEARCHED_FOR_TESTS.get());
        assert_shows_what_is_below(&s, &panel);
    };
    // From the first to the last one, from the last to the first one, and in no order at all.
    add_below(&mut (0..CHANGED).map(|index| index * 5));
    add_below(&mut (0..CHANGED).rev().map(|index| index * 5));
    add_below(&mut (0..CHANGED).map(|index| index * 1001 % ROWS));
}

/// A hidden visual that clips from now on, or does not any more, is listed again like one that is seen: the list has an item for a clip, and what
/// else changes in it is put where the list says it is (section 9.134).
#[test]
fn a_clip_that_begins_or_ends_below_a_hidden_visual_is_listed() {
    let s = CompositorCanvas::new();
    // Neither of the two draws: the inner one has an item while it clips.
    let (hidden, clips) = (TestBorder::new(), TestBorder::new());
    hidden.set_bounds(Rect::new(0.0, 0.0, 40.0, 40.0));
    clips.set_bounds(Rect::new(5.0, 5.0, 10.0, 10.0));
    clips.visual_children().add(TestBorder::filled(5.0, 5.0, 20.0, 20.0).upcast());
    hidden.visual_children().add(clips.clone().upcast());
    s.canvas.add(&hidden);
    for index in 0..3 {
        s.canvas.add(&TestBorder::filled(f64::from(index) * 10.0, 50.0, 15.0, 15.0));
    }
    s.run_jobs();
    hidden.set_is_visible(false);
    s.run_jobs();

    for is_clipping in [true, false, true] {
        clips.set_clip_to_bounds(is_clipping);
        // Another change of the same list, which is not made anew for it.
        s.canvas.visual_children().move_item(1, 3);
        s.run_jobs();
        assert_eq!(is_clipping, clips.composition_item().is_some());
        assert_shows_what_is_below(&s, &s.root);
    }
    hidden.set_is_visible(true);
    s.run_jobs();
    assert_eq!(Some((10.0, 10.0)), item_of(&clips).clip());
    assert_shows_what_is_below(&s, &s.root);
}

/// Any children that come, leave, return and change what they show, in long panels and in short ones: what is shown is what is below.
#[test]
fn what_is_shown_is_what_is_below_after_children_come_and_leave() {
    use crate::visual::LISTED_CHILDREN;

    fn next(seed: &mut u64, below: usize) -> usize {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*seed >> 33) as usize % below
    }
    fn border(seed: &mut u64) -> Ref<TestBorder> {
        let border = TestBorder::new();
        border.set_bounds(Rect::new(next(seed, 300) as f64, next(seed, 90) as f64, 5.0 + next(seed, 20) as f64, 8.0));
        if next(seed, 4) != 0 {
            border.set_background(Some(Brushes::red()));
        }
        border.set_clip_to_bounds(next(seed, 5) == 0);
        for _ in 0..next(seed, 4).saturating_sub(1) {
            border.visual_children().add(TestBorder::filled(1.0, next(seed, 5) as f64, 4.0, 4.0).upcast());
        }
        border
    }

    for seed in 1..=40u64 {
        let mut seed = seed;
        let s = CompositorCanvas::new();
        // Two panels, so that children go from one list to another; the second one is a part of the list of the root in some of the rounds.
        let counts = [2 * LISTED_CHILDREN, [LISTED_CHILDREN / 4, 2 * LISTED_CHILDREN][next(&mut seed, 2)]];
        let panels = counts.map(|count| {
            let panel = TestBorder::new();
            panel.set_bounds(Rect::new(0.0, 0.0, 400.0, 100.0));
            (0..count).for_each(|_| panel.visual_children().add(border(&mut seed).upcast()));
            s.canvas.add(&panel);
            panel
        });
        s.run_jobs();
        let mut out: Vec<Ref<Visual>> = Vec::new();
        for _ in 0..60 {
            for _ in 0..1 + next(&mut seed, 6) {
                let children = panels[next(&mut seed, 2)].visual_children();
                let count = children.count();
                if count == 0 {
                    continue;
                }
                let at = next(&mut seed, count);
                let child = children.get(at);
                match next(&mut seed, 20) {
                    0..=2 => {
                        children.remove_at(at);
                        out.push(child);
                    }
                    3..=5 if !out.is_empty() => {
                        let child = out.swap_remove(next(&mut seed, out.len()));
                        children.insert(at, child);
                    }
                    6 | 7 => children.insert(at, border(&mut seed).upcast()),
                    8 => {
                        children.remove_at(at);
                        children.add(child);
                    }
                    9 => {
                        children.remove_at(at);
                        panels[next(&mut seed, 2)].visual_children().insert(0, child);
                    }
                    10 => {
                        let (moved, to) = (1 + next(&mut seed, (count - at).min(6)), next(&mut seed, count));
                        // Towards the end the place is that of the last of them, which has the others before it.
                        if to <= at || to + 1 >= moved {
                            children.move_range(at, moved, to);
                        }
                    }
                    11 => child.set_clip_to_bounds(!child.clip_to_bounds()),
                    12 => {
                        let child = child.downcast_ref::<TestBorder>().expect("a border");
                        child.set_background(if next(&mut seed, 2) == 0 { None } else { Some(Brushes::blue()) });
                    }
                    13 => child.visual_children().add(TestBorder::filled(2.0, 2.0, 3.0, 3.0).upcast()),
                    14 if child.visual_children().count() != 0 => child.visual_children().remove_at(0),
                    15 if next(&mut seed, 6) == 0 => drop(child.composition_visual()),
                    16 if next(&mut seed, 6) == 0 => child.set_opacity(0.5),
                    17 => child.set_is_visible(!child.is_visible()),
                    18 if next(&mut seed, 20) == 0 => child.set_z_index(1),
                    // A frame between two changes of others: some have several before one frame.
                    19 => s.run_jobs(),
                    _ => {}
                }
            }
            s.run_jobs();
            for shown in panels.iter().map(|panel| -> &Visual { panel }).chain([&*s.root as &Visual]) {
                if shown.has_composition_visual() {
                    assert_shows_what_is_below(&s, shown);
                }
            }
        }
    }
}

/// Lists that change again before the render thread has read what changed of them, in several commits, and lists that are gone by then: an
/// item is told by where it is in the list of the server, which is that of the last commit (section 9.145).
#[test]
fn what_is_shown_is_what_is_below_after_commits_that_are_read_together() {
    use crate::visual::LISTED_CHILDREN;

    for seed in 1..=30u64 {
        let mut seed = seed;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % below
        };
        let tile = |at: usize| TestBorder::filled((at % 80) as f64 * 5.0, (at % 13) as f64 * 5.0, 7.0, 7.0);
        let s = CompositorCanvas::new();
        let panels = [0, 1].map(|panel| {
            let shown = TestBorder::new();
            shown.set_bounds(Rect::new(0.0, 100.0 * f64::from(panel), 400.0, 100.0));
            (0..2 * LISTED_CHILDREN).for_each(|at| shown.visual_children().add(tile(at).upcast()));
            s.canvas.add(&shown);
            shown
        });
        s.run_jobs();
        for _ in 0..40 {
            for _ in 0..1 + next(3) {
                for _ in 0..1 + next(6) {
                    let children = panels[next(2)].visual_children();
                    let count = children.count();
                    if count == 0 {
                        continue;
                    }
                    let at = next(count);
                    let child = children.get(at);
                    match next(7) {
                        0 => children.move_item(at, next(count)),
                        1 => {
                            children.remove_at(at);
                            children.add(child);
                        }
                        2 => {
                            children.remove_at(at);
                            panels[next(2)].visual_children().insert(0, child);
                        }
                        3 if count > LISTED_CHILDREN => children.remove_at(at),
                        4 => children.insert(at, tile(next(80)).upcast()),
                        5 => child.set_clip_to_bounds(!child.clip_to_bounds()),
                        _ => child.set_bounds(Rect::new(next(300) as f64, next(90) as f64, 9.0, 5.0)),
                    }
                }
                // What was to be told of the list of a panel that leaves goes with it.
                if next(8) == 0 {
                    let panel = &panels[next(2)];
                    match panel.is_attached_to_visual_tree() {
                        true => s.canvas.remove(panel),
                        false => s.canvas.add(panel),
                    };
                }
                drop(s.compositor.commit());
            }
            s.run_jobs();
            for panel in panels.iter().filter(|panel| panel.is_attached_to_visual_tree() && panel.has_composition_visual()) {
                assert_shows_what_is_below(&s, panel);
            }
        }
    }
}

/// A holder that is drawn again keeps the lists of what is below it, and whatever changes what
/// is below it has them made again (not from upstream; a counter check `composition_work` of
/// `scripts/perf/gate.py`: the counts are asserted with the feature `perf-counters`, and a
/// debug build without it lists a holder that is drawn again and fails when a list changed).
#[test]
fn composition_work_of_a_holder_that_is_drawn_again() {
    use crate::diagnostics::perf_counters::{self, PerfCounter};

    let s = CompositorCanvas::new();
    let holder = TestBorder::layer(0.0, 0.0, 400.0, 400.0);
    // Without a composition visual: what is under it is shown by the holder.
    let group = TestBorder::new();
    group.set_bounds(Rect::new(10.0, 10.0, 300.0, 300.0));
    let first = TestBorder::filled(0.0, 0.0, 20.0, 10.0);
    let layer = TestBorder::layer(0.0, 20.0, 20.0, 10.0);
    layer.set_background(Some(Brushes::blue()));
    let second = TestBorder::filled(0.0, 40.0, 20.0, 10.0);
    second.set_background(Some(Brushes::green()));
    let third = TestBorder::filled(350.0, 350.0, 20.0, 10.0);
    third.set_background(Some(Brushes::yellow()));
    group.add(&first);
    group.add(&layer);
    group.add(&second);
    holder.add(&group);
    holder.add(&third);
    s.canvas.add(&holder);
    s.run_jobs();
    let holder_visual = own_visual(&holder);
    let positions = || {
        let items = holder_visual.draw_items().expect("items");
        (0..holder_visual.children().count()).map(|child| items.position(child)).collect::<Vec<_>>()
    };
    assert_eq!(visuals(&[&first, &second, &third]), item_elements(&holder));
    assert_eq!(vec![1], positions());

    // The holder is drawn again after `change`: how many composition visuals listed what is
    // below them.
    let listed = |change: &dyn Fn()| {
        let before = perf_counters::snapshot();
        change();
        holder.invalidate_visual();
        s.run_jobs();
        perf_counters::snapshot().since(&before).get(PerfCounter::CompositionChildrenListed)
    };
    let assert_listed = |expected, count| {
        if perf_counters::ENABLED {
            assert_eq!(expected, count);
        }
    };

    // Drawn again, and an item of it drawn again: the lists are the ones it has.
    for _ in 0..8 {
        assert_listed(0, listed(&|| {}));
    }
    assert_listed(0, listed(&|| second.set_background(Some(Brushes::red()))));
    assert_eq!(visuals(&[&first, &second, &third]), item_elements(&holder));

    // A child that leaves it, comes back and moves, without a notice to the renderer.
    let third_visual: Ref<Visual> = third.clone().upcast();
    assert_listed(1, listed(&|| {
        holder.visual_children().remove(&third_visual);
    }));
    assert_eq!(visuals(&[&first, &second]), item_elements(&holder));
    assert_listed(1, listed(&|| holder.visual_children().add(third_visual.clone())));
    assert_eq!(visuals(&[&first, &second, &third]), item_elements(&holder));
    assert_listed(1, listed(&|| holder.visual_children().move_item(1, 0)));
    assert_eq!(visuals(&[&third, &first, &second]), item_elements(&holder));
    assert_eq!(vec![2], positions());
    assert_listed(0, listed(&|| {}));

    // A visual under one that has no composition visual leaves and comes back.
    assert_listed(1, listed(&|| group.remove(&second)));
    assert_eq!(visuals(&[&third, &first]), item_elements(&holder));
    assert_listed(1, listed(&|| group.add(&second)));
    assert_eq!(visuals(&[&third, &first, &second]), item_elements(&holder));
    assert_listed(0, listed(&|| {}));

    // The Z order of what is below.
    assert_listed(1, listed(&|| layer.set_z_index(-1)));
    assert_eq!(visuals(&[&third, &first, &second]), item_elements(&holder));
    assert_eq!(vec![1], positions());
    assert_listed(0, listed(&|| {}));

    // An item that is no longer drawn, and is drawn again.
    assert_listed(1, listed(&|| second.set_background(None)));
    assert_eq!(visuals(&[&third, &first]), item_elements(&holder));
    assert_listed(1, listed(&|| second.set_background(Some(Brushes::green()))));
    assert_eq!(visuals(&[&third, &first, &second]), item_elements(&holder));
    assert_listed(0, listed(&|| {}));

    // A child with a composition visual that comes and leaves without a notice.
    let extra = TestBorder::layer(100.0, 100.0, 20.0, 10.0);
    let extra_visual: Ref<Visual> = extra.clone().upcast();
    listed(&|| holder.visual_children().add(extra_visual.clone()));
    assert_eq!(2, holder_visual.children().count());
    assert!(Rc::ptr_eq(&composition_parent(&extra), &holder_visual));
    assert_listed(0, listed(&|| {}));
    assert_listed(1, listed(&|| {
        holder.visual_children().remove(&extra_visual);
    }));
    assert_eq!(1, holder_visual.children().count());
    assert_listed(0, listed(&|| {}));

    // An item that becomes a composition visual, and the visual above it with it: that one
    // shows what is below it from then on.
    listed(&|| {
        first.composition_visual().expect("in a tree");
    });
    assert_eq!(visuals(&[&third]), item_elements(&holder));
    assert_eq!(visuals(&[&second]), item_elements(&group));
    assert_eq!(1, holder_visual.children().count());
    assert!(Rc::ptr_eq(&composition_parent(&group), &holder_visual));
    assert!(Rc::ptr_eq(&composition_parent(&first), &own_visual(&group)));
    assert!(Rc::ptr_eq(&composition_parent(&layer), &own_visual(&group)));
    assert_listed(0, listed(&|| {}));
}

#[test]
fn removed_items_invalidate_their_own_rects() {
    let s = CompositorCanvas::new();
    let control = TestBorder::filled(30.0, 10.0, 20.0, 10.0);
    let control2 = TestBorder::filled(30.0, 50.0, 20.0, 10.0);
    control2.set_background(Some(Brushes::blue()));
    s.canvas.add(&control);
    s.canvas.add(&control2);
    s.run_jobs();
    s.events.rects.borrow_mut().clear();
    s.canvas.remove(&control);
    s.canvas.remove(&control2);
    // Not the union of the two, which is what the bounds of one composition visual would give.
    s.assert_rects(&[Rect::new(30.0, 10.0, 20.0, 10.0), Rect::new(30.0, 50.0, 20.0, 10.0)]);
    assert!(server_items(&s, &s.root).is_empty());
}

#[test]
fn only_the_items_in_the_dirty_area_are_drawn_again() {
    use crate::diagnostics::perf_counters::{self, PerfCounter};

    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let near = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    let far = TestBorder::filled(500.0, 500.0, 20.0, 20.0);
    far.set_background(Some(Brushes::blue()));
    s.canvas.add(&near);
    s.canvas.add(&far);
    log.clear();
    s.run_jobs();
    assert_eq!(vec!["Red", "Blue"], drawn(&log));
    s.events.rects.borrow_mut().clear();

    // A drawing that changed: the item alone is drawn, with the one composition visual.
    let before = perf_counters::snapshot();
    log.clear();
    near.set_background(Some(Brushes::green()));
    s.assert_rects(&[Rect::new(10.0, 10.0, 20.0, 20.0)]);
    assert_eq!(vec!["Green"], drawn(&log));
    let work = perf_counters::snapshot().since(&before);
    if perf_counters::ENABLED {
        assert_eq!(1, work.get(PerfCounter::RenderItemsDrawn));
        assert_eq!(1, work.get(PerfCounter::VisualsRecordedAsItems));
    }

    // The same drawing drawn again (section 9.14): its area alone.
    log.clear();
    far.invalidate_visual();
    s.assert_rects(&[Rect::new(500.0, 500.0, 20.0, 20.0)]);
    assert_eq!(vec!["Blue"], drawn(&log));

    // One over the other: both are drawn, in their order.
    log.clear();
    far.set_bounds(Rect::new(20.0, 20.0, 20.0, 20.0));
    s.assert_rects(&[Rect::new(500.0, 500.0, 20.0, 20.0), Rect::new(20.0, 20.0, 20.0, 20.0)]);
    assert_eq!(vec!["Green", "Blue"], drawn(&log));
}

/// Section 9.53.
#[test]
fn a_visual_invalidated_with_its_layout_alone_is_drawn_again_only_when_it_draws_something_else() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    // One whose drawing is an item, and one with a composition visual of its own.
    let item = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    let layer = TestBorder::layer(100.0, 100.0, 20.0, 20.0);
    layer.set_background(Some(Brushes::blue()));
    s.canvas.add(&item);
    s.canvas.add(&layer);
    s.run_jobs();
    assert!(item.composition_item().is_some());
    assert!(layer.composition_item().is_none());
    s.events.rects.borrow_mut().clear();

    for border in [&item, &layer] {
        let bounds = border.bounds();

        // The same drawing: it is recorded, and nothing is drawn.
        log.clear();
        border.invalidate_visual_for_layout();
        s.assert_rects(&[]);
        assert!(drawn(&log).is_empty());

        // Invalidated itself as well, before or after: its area is drawn again (section 9.14).
        border.invalidate_visual_for_layout();
        border.invalidate_visual();
        s.assert_rects(&[bounds]);
        border.invalidate_visual();
        border.invalidate_visual_for_layout();
        s.assert_rects(&[bounds]);

        // Which holds for the pass it was asked for, not for the next one.
        border.invalidate_visual_for_layout();
        s.assert_rects(&[]);

        // Another drawing is drawn.
        log.clear();
        *border.background.borrow_mut() = Some(Brushes::green());
        border.invalidate_visual_for_layout();
        s.assert_rects(&[bounds]);
        assert_eq!(vec!["Green"], drawn(&log));
    }
}

#[test]
fn a_bitmap_cache_is_rendered_again_when_an_item_below_it_changes() {
    use crate::media::{BitmapCache, CacheMode};

    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let (control, child) = decorator_with_child();
    let other = TestBorder::filled(0.0, 0.0, 5.0, 5.0);
    other.set_background(Some(Brushes::blue()));
    control.add(&other);
    // A visual below the cached one that has no composition visual and shows an item.
    let nested = TestBorder::new();
    nested.set_bounds(Rect::new(30.0, 20.0, 10.0, 10.0));
    let deep = TestBorder::filled(2.0, 2.0, 5.0, 5.0);
    deep.set_background(Some(Brushes::green()));
    nested.add(&deep);
    control.add(&nested);
    control.set_cache_mode(BitmapCache::new().upcast::<CacheMode>());
    s.canvas.add(&control);
    s.run_jobs();
    assert!(control.has_composition_visual());
    assert_eq!(visuals(&[&child, &other, &deep]), item_elements(&control));
    assert_eq!(vec!["Red", "Blue", "Green"], drawn(&log));
    log.clear();

    // Nothing changed: the cache is drawn, not what is under it.
    s.canvas.invalidate_visual();
    s.run_jobs();
    assert!(drawn(&log).is_empty(), "{:?}", log.entries());
    log.clear();

    // An item that moves: the cache is rendered again where the item was and is, with the
    // items that are there.
    child.set_bounds(Rect::new(15.0, 10.0, 20.0, 10.0));
    s.run_jobs();
    assert_eq!(vec!["Red"], rectangles(&log));
    log.clear();

    // One that moves with a visual above it: what is cached is of another size, and all of it
    // is rendered again.
    nested.set_bounds(Rect::new(30.0, 15.0, 10.0, 10.0));
    s.run_jobs();
    assert_eq!(vec!["Red", "Blue", "Green"], rectangles(&log));
    assert_eq!(1, log.count("DrawBitmap 1 0, 0, 37, 22 0, 0, 37, 22"));
    log.clear();

    // One that is removed.
    control.remove(&child);
    s.run_jobs();
    assert_eq!(vec!["Green"], rectangles(&log));
    log.clear();

    // One that is added: it is the last of the items.
    control.add(&child);
    s.run_jobs();
    assert_eq!(visuals(&[&other, &deep, &child]), item_elements(&control));
    assert_eq!(vec!["Green", "Red"], rectangles(&log));
    log.clear();

    // One whose drawing is another one.
    other.set_background(Some(Brushes::yellow()));
    s.run_jobs();
    assert_eq!(vec!["Yellow"], rectangles(&log));
}

/// A small deterministic generator (the tests need no randomness from the system).
struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below.max(1) as u64) as usize
    }

    fn rect(&mut self) -> Rect {
        let (x, y) = (self.next(1400) as f64 - 200.0, self.next(1400) as f64 - 200.0);
        Rect::new(x, y, 5.0 + self.next(60) as f64, 5.0 + self.next(60) as f64)
    }
}

/// Frames of a holder with `count` children that have composition visuals of their own, with
/// random moves, additions, removals and changes of visibility, drawing and opacity, of
/// children nested in them, and moves of the holder itself: what every frame invalidated,
/// visited, rendered and drew and the bounds the server keeps for the holder, and how many
/// children the update pass and the render walk left out over the run.
fn many_children_frames(
    count: usize,
    clip: bool,
    transform: Option<Matrix>,
    without_tables: bool,
) -> (Vec<String>, (usize, usize)) {
    super::server::set_without_children_tables(without_tables);
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let holder = TestBorder::layer(20.0, 10.0, 900.0, 800.0);
    holder.set_clip_to_bounds(clip);
    if let Some(transform) = transform {
        holder.set_render_transform(Some(Rc::new(crate::media::immutable::ImmutableTransform::new(transform))));
    }
    s.canvas.add(&holder);
    let mut random = Xorshift(0x9E37_79B9_7F4A_7C15 ^ count as u64);
    let brushes = [Brushes::red(), Brushes::blue(), Brushes::green(), Brushes::yellow()];
    let mut children = Vec::new();
    for _ in 0..count {
        let bounds = random.rect();
        let child = TestBorder::layer(bounds.x, bounds.y, bounds.width, bounds.height);
        holder.add(&child);
        children.push(child);
    }
    s.run_jobs();
    s.events.reset();
    log.clear();
    super::server::take_children_left_out();

    let mut frames = Vec::new();
    for frame in 0..160 {
        for _ in 0..random.next(3) + usize::from(frame % 7 != 0) {
            let at = random.next(children.len());
            match random.next(10) {
                0..=2 => children[at].set_bounds(random.rect()),
                3 => children[at].set_is_visible(!children[at].is_visible()),
                4 => children[at].set_background(Some(brushes[random.next(brushes.len())].clone())),
                5 => {
                    let bounds = random.rect();
                    let child = TestBorder::layer(bounds.x, bounds.y, bounds.width, bounds.height);
                    holder.add(&child);
                    children.push(child);
                }
                6 if children.len() + 6 > count => {
                    holder.remove(&children.remove(at));
                }
                7 => children[at].set_opacity(0.25 + random.next(4) as f64 * 0.25),
                8 => {
                    // One nested in a child: the bounds of the child's subtree are other ones.
                    let bounds = random.rect();
                    let (x, y) = (bounds.x / 10.0, bounds.y / 10.0);
                    children[at].add(&TestBorder::layer(x, y, bounds.width, bounds.height));
                }
                _ if frame % 5 == 0 => {
                    holder.set_bounds(Rect::new(random.next(60) as f64, random.next(60) as f64, 900.0, 800.0));
                }
                _ => {}
            }
        }
        s.run_jobs();
        let mut rects: Vec<String> = s.events.rects.borrow().iter().map(|rect| rect.to_string()).collect();
        rects.sort();
        let server = s.server_visual(&holder);
        frames.push(format!(
            "frame {frame}: rects {rects:?}, visited {}, rendered {}, bounds {:?} / {:?}, drawn {:?}",
            s.events.visited_visuals.get(),
            s.events.rendered_visuals.get(),
            server.sub_tree_bounds(),
            server.transformed_sub_tree_bounds(),
            log.take(),
        ));
        s.events.reset();
    }
    let left_out = super::server::take_children_left_out();
    super::server::set_without_children_tables(false);
    (frames, left_out)
}

#[test]
fn many_children_are_updated_and_rendered_as_without_their_table() {
    // Children tables (docs/porting/desktop-performance.md, section 9.48) leave out children
    // that have nothing to update and children outside what is rendered: every frame is the
    // frame a walk of all the children gives. 36 children go below the count a table is kept
    // from and above it again. A holder that is scaled or mirrored has what is rendered mapped
    // into its space; one that is turned has all its children walked.
    let scaled = Matrix::new(1.5, 0.0, 0.0, 0.6, 30.0, -20.0);
    let mirrored = Matrix::new(-1.0, 0.0, 0.0, 1.25, 900.0, 0.0);
    let turned = Matrix::create_rotation(0.3);
    let cases = [
        (36, false, None),
        (36, true, None),
        (120, false, None),
        (120, true, None),
        (400, true, None),
        (120, true, Some(scaled)),
        (120, false, Some(mirrored)),
        (120, true, Some(turned)),
    ];
    for (count, clip, transform) in cases {
        let (with_tables, left_out) = many_children_frames(count, clip, transform, false);
        let (without_tables, none_left_out) = many_children_frames(count, clip, transform, true);
        assert_eq!((0, 0), none_left_out);
        let culled = transform != Some(turned);
        assert!(left_out.0 > 0 && (left_out.1 > 0) == culled, "{count} children, {transform:?}: {left_out:?} left out");
        for (with, without) in with_tables.iter().zip(&without_tables) {
            assert_eq!(without, with, "{count} children, clip {clip}, transform {transform:?}");
        }
        assert_eq!(without_tables.len(), with_tables.len());
    }
}

#[test]
fn one_child_that_changes_leaves_the_other_children_out_of_both_passes() {
    let s = CompositorCanvas::new();
    let mut children = Vec::new();
    for i in 0..200 {
        let child = TestBorder::layer(100.0 + (i % 20) as f64 * 40.0, 100.0 + (i / 20) as f64 * 50.0, 30.0, 40.0);
        s.canvas.add(&child);
        children.push(child);
    }
    s.run_jobs();
    super::server::take_children_left_out();

    // A frame in which nothing changed walks no child.
    s.run_jobs();
    assert_eq!((0, 0), super::server::take_children_left_out());

    children[117].set_background(Some(Brushes::blue()));
    s.run_jobs();
    let (update, render) = super::server::take_children_left_out();
    assert_eq!((199, 199), (update, render));

    // One that moves over the child below it: the two are walked, no other.
    children[5].set_bounds(Rect::new(300.0, 120.0, 30.0, 40.0));
    s.run_jobs();
    assert_eq!((199, 198), super::server::take_children_left_out());
}

// --- the hit test index hears which children were written (section 9.49) ----------------

/// Frames of a holder with `count` children that have composition visuals of their own, with
/// random moves, additions, removals and changes of visibility, and now and then a move of every
/// child, each followed by hit tests: what every hit test found (the children by the order they
/// were made in), and how many times the index read all the children of a bucket.
fn hit_test_frames(count: usize, frames: usize, changes: usize, hears: bool) -> (Vec<Vec<usize>>, usize) {
    super::hit_testing::HEARS_WRITTEN.set(hears);
    let s = CompositorCanvas::new();
    let mut random = Xorshift(0x2545_F491_4F6C_DD1D);
    let mut made: Vec<Ref<Visual>> = Vec::new();
    let mut children = Vec::new();
    let add = |random: &mut Xorshift, children: &mut Vec<Ref<TestBorder>>, made: &mut Vec<Ref<Visual>>| {
        let rect = random.rect();
        let child = TestBorder::layer(rect.x, rect.y, rect.width, rect.height);
        s.canvas.add(&child);
        made.push(child.clone().upcast());
        children.push(child);
    };
    for _ in 0..count {
        add(&mut random, &mut children, &mut made);
    }
    s.run_jobs();

    let mut found = Vec::new();
    for frame in 0..frames {
        if frame % 16 == 7 {
            children.iter().for_each(|child| child.set_bounds(random.rect()));
        }
        for _ in 0..random.next(changes + 1) {
            let at = random.next(children.len());
            match random.next(8) {
                0 if children.len() > 40 => s.canvas.remove(&children.remove(at)),
                1 => add(&mut random, &mut children, &mut made),
                2 => children[at].set_is_visible(!children[at].is_visible()),
                _ => children[at].set_bounds(random.rect()),
            }
        }
        // A frame in three in which nothing changed, and one in which the hit tests are asked
        // twice before the next frame.
        if frame % 3 != 2 {
            s.run_jobs();
        }
        for test in 0..4 {
            let point = Point::new(random.next(1000) as f64, random.next(1000) as f64);
            let hit = match test % 2 {
                0 => s.renderer.hit_test(point, &s.root, None),
                _ => s.renderer.hit_test_first(point, &s.root, None).into_iter().collect(),
            };
            let order = |visual: &Ref<Visual>| made.iter().position(|made| made == visual).unwrap_or(usize::MAX);
            found.push(hit.iter().map(order).collect());
        }
    }
    // The holder draws nothing and has no composition visual: the children are children of the
    // composition visual of the root (section 9.41).
    let holder = own_visual(&children[0]).parent().expect("the composition visual of the root");
    let walks = holder.hit_test_children().borrow().as_ref().expect("the children are indexed").bucket_walks;
    super::hit_testing::HEARS_WRITTEN.set(true);
    (found, walks)
}

#[test]
fn a_hit_test_index_that_hears_the_written_children_finds_what_one_that_reads_every_child_finds() {
    // 200 children: every pass is listed. 1 200: a pass that writes every child (a child added or
    // removed has the children listed again, and all of them written) is not, and the index reads
    // the buckets after it.
    for (count, frames, changes) in [(200, 120, 6), (1_200, 40, 4), (40, 80, 3)] {
        let (reads_all, walks_of_all) = hit_test_frames(count, frames, changes, false);
        let (hears, walks) = hit_test_frames(count, frames, changes, true);
        assert_eq!(reads_all.len(), hears.len());
        for (index, (reads_all, hears)) in reads_all.iter().zip(&hears).enumerate() {
            assert_eq!(reads_all, hears, "{count} children, hit test {index}");
        }
        assert!(reads_all.iter().any(|found| !found.is_empty()), "{count} children: the hit tests find children");
        let fewer = if count == 1_200 { walks < walks_of_all } else { walks == 0 };
        assert!(fewer && walks_of_all > 0, "{count} children: {walks} bucket walks, {walks_of_all} without");
    }
}

/// An index reads its children at the revision that was read last. What was written since, and is not read yet, it hears of like all that comes after: from the
/// list where another reader had it listed, and else by being told that the list does not know.
#[test]
fn an_index_that_is_made_between_a_write_and_its_reading_hears_of_the_write() {
    for is_listed in [false, true] {
        let s = CompositorCanvas::new();
        let children: Vec<_> = (0..40).map(|i| TestBorder::layer(f64::from(i) * 20.0, 0.0, 15.0, 15.0)).collect();
        children.iter().for_each(|child| s.canvas.add(child));
        s.run_jobs();
        let indices = s.compositor.readback();
        indices.next_read();
        let other = is_listed.then(|| indices.reader());

        children[7].set_bounds(Rect::new(500.0, 500.0, 15.0, 15.0));
        s.run_jobs();
        assert!(indices.read_revision() < indices.last_completed_write(), "nobody has read it");
        let holder = own_visual(&children[0]).parent().expect("the composition visual of the root");
        let mut tree = CompositionHitTestAabbTree::new(holder.children().clone());

        indices.next_read();
        let revision = indices.read_revision();
        tree.hear_written(revision, indices);
        let mut find = |x: f64, y: f64| {
            let mut found = Vec::new();
            tree.query::<PointCompositionHitTester>(&Point::new(x, y), &mut found, revision);
            found
        };
        assert!(find(145.0, 5.0).is_empty(), "listed: {is_listed}");
        assert!(find(505.0, 505.0).iter().any(|found| Rc::ptr_eq(found, &own_visual(&children[7]))), "listed: {is_listed}");
        drop(other);
    }
}

#[test]
fn a_child_that_changes_among_many_does_not_have_the_index_read_the_other_children() {
    let s = CompositorCanvas::new();
    let mut children = Vec::new();
    for i in 0..2_000 {
        let child = TestBorder::layer((i % 50) as f64 * 20.0, (i / 50) as f64 * 25.0, 18.0, 23.0);
        s.canvas.add(&child);
        children.push(child);
    }
    s.run_jobs();
    let holder = own_visual(&children[0]).parent().expect("the composition visual of the root");
    let walks = || holder.hit_test_children().borrow().as_ref().map_or(0, |tree| tree.bucket_walks);

    // The first hit test makes the index of what every child says: no bucket is read after that.
    s.assert_hit_test(5.0, 5.0, None, &[&children[0]]);
    let read_once = walks();
    assert_eq!(0, read_once);

    for frame in 0..20 {
        let moved = &children[(frame * 97) % 2_000];
        moved.set_bounds(Rect::new(1.0, 1.0, 8.0, 8.0));
        s.run_jobs();
        let hit = s.renderer.hit_test(Point::new(5.0, 5.0), &s.root, None);
        assert!(hit.contains(&moved.clone().upcast()), "frame {frame}: the child is found where it moved to");
        let last = s.renderer.hit_test_first(Point::new(985.0, 985.0), &s.root, None);
        assert_eq!(Some(children[1_999].clone().upcast()), last);
        assert_eq!(read_once, walks(), "frame {frame}");
    }
}

#[test]
fn the_list_of_written_readbacks_is_as_long_as_what_was_not_heard_of() {
    // However many frames there were: 20 children that move in each of 400 frames are 8 000 entries. With 40 children there is an index that hears of them, with 20 there is none.
    for (count, rooms) in [(20, 0..1), (40, 20..129)] {
        list_of_moving_children(count, rooms);
    }
}

fn list_of_moving_children(count: i32, rooms: std::ops::Range<usize>) {
    let s = CompositorCanvas::new();
    let mut children = Vec::new();
    for i in 0..count {
        let child = TestBorder::layer(f64::from(i) * 40.0, 10.0, 30.0, 30.0);
        s.canvas.add(&child);
        children.push(child);
    }
    s.run_jobs();
    for frame in 0..400 {
        let top = f64::from(frame % 50) * 10.0;
        children.iter().zip(0..20).for_each(|(child, i)| child.set_bounds(Rect::new(f64::from(i) * 40.0, top, 30.0, 30.0)));
        s.run_jobs();
        s.assert_hit_test(45.0, top + 5.0, None, &[&children[1]]);
    }
    let room = s.compositor.server().readback().room_of_written();
    assert!(rooms.contains(&room), "{count} children: room for {room} entries");
}

#[test]
fn a_reader_that_sleeps_through_many_frames_misses_no_readback() {
    let s = CompositorCanvas::new();
    let mut children = Vec::new();
    for i in 0..100 {
        let child = TestBorder::layer((i % 10) as f64 * 20.0, (i / 10) as f64 * 25.0, 18.0, 23.0);
        s.canvas.add(&child);
        children.push(child);
    }
    s.run_jobs();
    s.assert_hit_test(145.0, 5.0, None, &[&children[7]]);
    let holder = own_visual(&children[0]).parent().expect("the composition visual of the root");
    let walks = || holder.hit_test_children().borrow().as_ref().map_or(0, |tree| tree.bucket_walks);
    let (heard, read_once) = (s.compositor.server().readback().last_completed_write(), walks());

    // One child moves, and others do in 600 frames after it, in which nobody asks what is where.
    children[7].set_bounds(Rect::new(900.0, 900.0, 18.0, 18.0));
    s.run_jobs();
    for frame in 0..600 {
        let at = 20 + frame % 50;
        children[at].set_bounds(Rect::new((at % 10) as f64 * 20.0, 500.0 + (frame / 50) as f64, 18.0, 1.0));
        s.run_jobs();
    }
    // The move of the first has left the list, which says so: the reader reads the children, not the list.
    let indices = s.compositor.server().readback();
    let mut keys = Vec::new();
    assert!(!indices.written_between(heard, indices.last_completed_write(), &mut keys) && keys.is_empty());
    s.assert_hit_test(905.0, 905.0, None, &[&children[7]]);
    s.assert_hit_test(145.0, 5.0, None, &[]);
    s.assert_hit_test(185.0, 511.5, None, &[&children[69], &children[59], &children[49], &children[39], &children[29]]);
    let read_again = walks();
    assert!(read_again > read_once);

    // Awake again, it hears of what moves from the list alone.
    children[3].set_bounds(Rect::new(900.0, 100.0, 18.0, 18.0));
    s.run_jobs();
    s.assert_hit_test(905.0, 105.0, None, &[&children[3]]);
    s.assert_hit_test(65.0, 5.0, None, &[]);
    assert_eq!(read_again, walks());
}

#[test]
fn stale_layer_after_draw_ahead_performs_full_redraw_into_replacement() {
    use crate::media::Color;
    use crate::platform::surfaces::IPlatformRenderSurface;
    use crate::platform::{
        IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, IOptionalFeatureProvider,
        IPlatformGraphicsContext, IPlatformRenderInterfaceContext, IRenderTarget,
        RenderTargetDrawingContextProperties, RenderTargetProperties, RenderTargetSceneInfo,
    };
    use crate::rendering::testing::{DrawingLog, MockDrawingContextImpl, MockDrawingContextLayerImpl, MockRenderTarget};
    use std::any::{Any, TypeId};
    use std::cell::Cell;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct CorruptingAheadLayer {
        inner: MockDrawingContextLayerImpl,
        corrupt_after_draw: bool,
        corrupted: Rc<Cell<bool>>,
        draws: Arc<AtomicU32>,
    }
    impl IBitmapImpl for CorruptingAheadLayer {
        fn dpi(&self) -> Vector {
            self.inner.dpi()
        }
        fn pixel_size(&self) -> PixelSize {
            self.inner.pixel_size()
        }
        fn version(&self) -> i32 {
            self.inner.version()
        }
        fn save(
            &self,
            stream: &mut dyn std::io::Write,
            options: &crate::media::imaging::BitmapEncoderOptions,
        ) -> std::io::Result<()> {
            self.inner.save(stream, options)
        }
        fn dispose(&self) {
            self.inner.dispose();
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }
    impl IDrawingContextLayerImpl for CorruptingAheadLayer {
        fn blit(&self, context: &mut dyn IDrawingContextImpl) {
            self.inner.blit(context);
        }
        fn can_blit(&self) -> bool {
            self.inner.can_blit()
        }
        fn is_corrupted(&self) -> bool {
            self.corrupted.get()
        }
        fn draws_ahead_of_target(&self) -> bool {
            true
        }
        fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
            let count = self.draws.fetch_add(1, Ordering::Relaxed) + 1;
            if self.corrupt_after_draw && count >= 2 {
                // Simulate layer corruption detected during a draw-ahead frame.
                self.corrupted.set(true);
            }
            self.inner.create_drawing_context()
        }
        fn create_shared_snapshot(&self) -> std::sync::Arc<crate::platform::SharedBitmapImpl> {
            self.inner.create_shared_snapshot()
        }
    }

    struct AheadTarget {
        log: DrawingLog,
        inner: Rc<MockRenderTarget>,
        created_layers: Arc<AtomicU32>,
        replacement_draws: Arc<AtomicU32>,
    }
    impl IRenderTarget for AheadTarget {
        fn properties(&self) -> RenderTargetProperties {
            RenderTargetProperties::default()
        }
        fn prepare_frame_ahead(&self, _scene_info: &RenderTargetSceneInfo) -> bool {
            true
        }
        fn create_drawing_context(
            &self,
            _scene_info: &RenderTargetSceneInfo,
        ) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
            let created_layers = self.created_layers.clone();
            let replacement_draws = self.replacement_draws.clone();
            let log = self.log.clone();
            struct LayerCreatingContext {
                inner: MockDrawingContextImpl,
                log: DrawingLog,
                created_layers: Arc<AtomicU32>,
                replacement_draws: Arc<AtomicU32>,
            }
            impl IDrawingContextImpl for LayerCreatingContext {
                fn transform(&self) -> Matrix { self.inner.transform() }
                fn set_transform(&mut self, value: Matrix) { self.inner.set_transform(value); }
                fn clear(&mut self, color: Color) { self.inner.clear(color); }
                fn draw_color(&mut self, color: Color, blend: crate::media::imaging::BitmapBlendingMode) { self.inner.draw_color(color, blend); }
                fn draw_bitmap(&mut self, source: &dyn IBitmapImpl, opacity: f64, source_rect: Rect, dest_rect: Rect) {
                    self.inner.draw_bitmap(source, opacity, source_rect, dest_rect);
                }
                fn draw_bitmap_with_mask(&mut self, source: &dyn IBitmapImpl, opacity_mask: &dyn crate::media::IBrush, opacity_mask_rect: Rect, dest_rect: Rect) {
                    self.inner.draw_bitmap_with_mask(source, opacity_mask, opacity_mask_rect, dest_rect);
                }
                fn draw_line(&mut self, pen: Option<&dyn crate::media::IPen>, p1: Point, p2: Point) { self.inner.draw_line(pen, p1, p2); }
                fn draw_geometry(&mut self, brush: Option<&dyn crate::media::IBrush>, pen: Option<&dyn crate::media::IPen>, geometry: &dyn crate::platform::IGeometryImpl) {
                    self.inner.draw_geometry(brush, pen, geometry);
                }
                fn draw_rectangle(&mut self, brush: Option<&dyn crate::media::IBrush>, pen: Option<&dyn crate::media::IPen>, rect: RoundedRect, box_shadows: &crate::media::BoxShadows) {
                    self.inner.draw_rectangle(brush, pen, rect, box_shadows);
                }
                fn draw_region(&mut self, brush: Option<&dyn crate::media::IBrush>, pen: Option<&dyn crate::media::IPen>, region: &dyn crate::platform::IPlatformRenderInterfaceRegion) {
                    self.inner.draw_region(brush, pen, region);
                }
                fn draw_ellipse(&mut self, brush: Option<&dyn crate::media::IBrush>, pen: Option<&dyn crate::media::IPen>, rect: Rect) {
                    self.inner.draw_ellipse(brush, pen, rect);
                }
                fn draw_glyph_run(&mut self, foreground: Option<&dyn crate::media::IBrush>, glyph_run: &dyn crate::platform::IGlyphRunImpl) {
                    self.inner.draw_glyph_run(foreground, glyph_run);
                }
                fn create_layer(&mut self, size: PixelSize) -> Rc<dyn IDrawingContextLayerImpl> {
                    let n = self.created_layers.fetch_add(1, Ordering::Relaxed) + 1;
                    let draws = if n == 1 { Arc::new(AtomicU32::new(0)) } else { self.replacement_draws.clone() };
                    Rc::new(CorruptingAheadLayer {
                        inner: MockDrawingContextLayerImpl::new(self.log.clone(), size),
                        corrupt_after_draw: n == 1,
                        corrupted: Rc::new(Cell::new(false)),
                        draws,
                    })
                }
                fn push_clip(&mut self, clip: Rect) { self.inner.push_clip(clip); }
                fn push_clip_rounded(&mut self, clip: RoundedRect) { self.inner.push_clip_rounded(clip); }
                fn push_clip_region(&mut self, region: &dyn crate::platform::IPlatformRenderInterfaceRegion) { self.inner.push_clip_region(region); }
                fn pop_clip(&mut self) { self.inner.pop_clip(); }
                fn push_layer(&mut self, bounds: Rect) { self.inner.push_layer(bounds); }
                fn pop_layer(&mut self) { self.inner.pop_layer(); }
                fn push_opacity(&mut self, opacity: f64, bounds: Option<Rect>) { self.inner.push_opacity(opacity, bounds); }
                fn pop_opacity(&mut self) { self.inner.pop_opacity(); }
                fn push_opacity_mask(&mut self, mask: &dyn crate::media::IBrush, bounds: Rect) { self.inner.push_opacity_mask(mask, bounds); }
                fn pop_opacity_mask(&mut self) { self.inner.pop_opacity_mask(); }
                fn push_geometry_clip(&mut self, clip: &dyn crate::platform::IGeometryImpl) { self.inner.push_geometry_clip(clip); }
                fn pop_geometry_clip(&mut self) { self.inner.pop_geometry_clip(); }
                fn push_render_options(&mut self, render_options: crate::media::RenderOptions) { self.inner.push_render_options(render_options); }
                fn pop_render_options(&mut self) { self.inner.pop_render_options(); }
                fn push_text_options(&mut self, text_options: crate::media::TextOptions) { self.inner.push_text_options(text_options); }
                fn pop_text_options(&mut self) { self.inner.pop_text_options(); }
                fn get_feature(&mut self, feature_type: TypeId) -> Option<Rc<dyn Any>> { self.inner.get_feature(feature_type) }
                fn dispose(&mut self) { self.inner.dispose(); }
                fn as_any_mut(&mut self) -> &mut dyn Any { self }
            }
            (
                Box::new(LayerCreatingContext {
                    inner: MockDrawingContextImpl::new(log.clone()),
                    log,
                    created_layers,
                    replacement_draws,
                }),
                RenderTargetDrawingContextProperties::default(),
            )
        }
        fn dispose(&self) {
            self.inner.dispose();
        }
    }

    struct AheadContext {
        log: DrawingLog,
        created_layers: Arc<AtomicU32>,
        replacement_draws: Arc<AtomicU32>,
    }
    impl IOptionalFeatureProvider for AheadContext {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> { None }
    }
    impl IPlatformRenderInterfaceContext for AheadContext {
        fn create_render_target(&self, _surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> Rc<dyn IRenderTarget> {
            Rc::new(AheadTarget {
                log: self.log.clone(),
                inner: MockRenderTarget::new(self.log.clone()),
                created_layers: self.created_layers.clone(),
                replacement_draws: self.replacement_draws.clone(),
            })
        }
        fn create_offscreen_render_target(&self, pixel_size: PixelSize, _scaling: Vector, _enable_text_antialiasing: bool) -> Rc<dyn IDrawingContextLayerImpl> {
            Rc::new(MockDrawingContextLayerImpl::new(self.log.clone(), pixel_size))
        }
        fn is_lost(&self) -> bool { false }
        fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> { None }
        fn dispose(&self) {}
    }

    let created_layers = Arc::new(AtomicU32::new(0));
    let replacement_draws = Arc::new(AtomicU32::new(0));
    let created_for_factory = created_layers.clone();
    let replacement_for_factory = replacement_draws.clone();
    let s = CompositorCanvas::with_size_and_setup(Size::new(200.0, 200.0), move |render_interface| {
        let created_layers = created_for_factory.clone();
        let replacement_draws = replacement_for_factory.clone();
        render_interface.set_backend_context_factory(move |log: &DrawingLog, _: Option<Rc<dyn IPlatformGraphicsContext>>| {
            Rc::new(AheadContext {
                log: log.clone(),
                created_layers: created_layers.clone(),
                replacement_draws: replacement_draws.clone(),
            }) as Rc<dyn IPlatformRenderInterfaceContext>
        });
    });
    let child = TestBorder::layer(10.0, 10.0, 40.0, 40.0);
    s.canvas.add(&child);
    // Frame 1 creates layer #1 and draws normally.
    s.run_jobs();
    assert_eq!(created_layers.load(Ordering::Relaxed), 1);
    assert_eq!(replacement_draws.load(Ordering::Relaxed), 0);

    // Frame 2 draws ahead into layer #1, which becomes corrupted during draw-ahead;
    // the compositor must replace it with layer #2 and draw a full redraw into layer #2
    // on the same tick instead of skipping drawing while `drawn_ahead` remained true.
    child.set_bounds(Rect::new(20.0, 20.0, 40.0, 40.0));
    s.run_jobs();
    assert_eq!(created_layers.load(Ordering::Relaxed), 2, "corrupted draw-ahead layer must be replaced");
    assert_eq!(replacement_draws.load(Ordering::Relaxed), 1, "replacement layer must receive a full redraw on the same tick");
}

#[test]
fn reentrant_hit_test_first_on_indexed_container_does_not_panic() {
    /// A visual whose custom hit test runs a re-entrant `hit_test_first` from the
    /// visual root (excluding itself), matching `LightDismissOverlayLayer::hit_test`.
    #[repr(C)]
    struct ReentrantOverlay {
        base: Visual,
        renderer: RefCell<Option<Rc<CompositingRenderer>>>,
        root: RefCell<Option<WeakRef<Visual>>>,
        pass_through: RefCell<Option<WeakRef<Visual>>>,
    }

    ferro_class!(ReentrantOverlay: Visual);
    ferro_impl_classes!(ReentrantOverlay: FerroObjectImpl, StyledElementImpl);

    #[crate::ferro_override]
    impl VisualImpl for ReentrantOverlay {
        fn custom_hit_test(this: &Self, point: Point) -> Option<bool> {
            if let (Some(renderer), Some(root), Some(pass_through)) = (
                this.renderer.borrow().clone(),
                this.root.borrow().as_ref().and_then(WeakRef::upgrade),
                this.pass_through.borrow().as_ref().and_then(WeakRef::upgrade),
            ) {
                let this_visual: Ref<Visual> = this.to_ref().upcast();
                if let Some(hit) =
                    renderer.hit_test_first(point, &root, Some(&|v: &Visual| !v.to_ref().ptr_eq(&this_visual)))
                {
                    return Some(!hit.ptr_eq(&pass_through));
                }
            }
            Some(true)
        }
    }

    let s = CompositorCanvas::new();
    let mut borders = Vec::new();
    for i in 0..40 {
        let border = TestBorder::layer((i % 10) as f64 * 50.0, (i / 10) as f64 * 50.0, 40.0, 40.0);
        s.canvas.add(&border);
        borders.push(border);
    }

    let overlay: Ref<ReentrantOverlay> = instantiate(ReentrantOverlay {
        base: Visual::construct(),
        renderer: RefCell::new(Some(s.renderer.clone())),
        root: RefCell::new(Some(s.root.to_ref().upcast::<Visual>().downgrade())),
        pass_through: RefCell::new(Some(borders[0].to_ref().upcast::<Visual>().downgrade())),
    });
    overlay.set_bounds(Rect::new(0.0, 0.0, 1000.0, 1000.0));
    s.canvas.add(&overlay);
    s.run_jobs();

    // Ensure the container exceeds `HIT_TEST_AABB_TREE_THRESHOLD` so the AABB tree is used.
    let holder = own_visual(&borders[0]).parent().expect("the composition visual of the root");
    assert!(holder.children().count() >= super::HIT_TEST_AABB_TREE_THRESHOLD);

    // Over the pass-through child: the overlay delegates to a re-entrant `hit_test_first`,
    // declines the hit, and the outer `hit_test_first` resolves to `borders[0]`.
    assert_eq!(
        s.renderer.hit_test_first(Point::new(10.0, 10.0), &s.root, None),
        Some(borders[0].to_ref().upcast::<Visual>())
    );

    // Over a non-pass-through child: the overlay intercepts the hit.
    assert_eq!(
        s.renderer.hit_test_first(Point::new(60.0, 10.0), &s.root, None),
        Some(overlay.to_ref().upcast::<Visual>())
    );

    // A subsequent child-list synchronization (`children().clear()`) must also succeed.
    s.canvas.remove(&overlay);
    s.run_jobs();
    assert_eq!(
        s.renderer.hit_test_first(Point::new(60.0, 10.0), &s.root, None),
        Some(borders[1].to_ref().upcast::<Visual>())
    );
}

#[test]
fn has_custom_hit_test_avoids_calling_custom_hit_test_during_render_pass() {
    #[repr(C)]
    struct CountingCustomHitTestVisual {
        base: Visual,
        calls: Cell<usize>,
    }

    ferro_class!(CountingCustomHitTestVisual: Visual);
    ferro_impl_classes!(CountingCustomHitTestVisual: FerroObjectImpl, StyledElementImpl);

    #[crate::ferro_override]
    impl VisualImpl for CountingCustomHitTestVisual {
        fn has_custom_hit_test(_this: &Self) -> bool {
            true
        }

        fn custom_hit_test(this: &Self, _point: Point) -> Option<bool> {
            this.calls.set(this.calls.get() + 1);
            Some(true)
        }
    }

    let s = CompositorCanvas::new();
    let visual: Ref<CountingCustomHitTestVisual> =
        instantiate(CountingCustomHitTestVisual { base: Visual::construct(), calls: Cell::new(0) });
    visual.set_bounds(Rect::new(10.0, 10.0, 20.0, 20.0));
    s.canvas.add(&visual);
    s.run_jobs();

    // Composition update must detect custom hit testing via `has_custom_hit_test()` without
    // executing `custom_hit_test(Point::default())` during the render pass.
    assert_eq!(visual.calls.get(), 0, "custom_hit_test must not run during the composition render pass");
    assert!(visual.has_composition_visual());
    let comp = own_visual(&visual);
    assert!(comp.disable_sub_tree_bounds_hit_test_optimization());

    // Actual hit testing still invokes `custom_hit_test`, including outside the visual's bounds.
    assert_eq!(
        s.renderer.hit_test_first(Point::new(500.0, 500.0), &s.root, None),
        Some(visual.to_ref().upcast::<Visual>())
    );
    assert!(visual.calls.get() > 0);
}

#[test]
fn own_composition_visual_reads_without_materializing_elided_parent() {
    let s = CompositorCanvas::new();
    let (control, child) = decorator_with_layer();
    s.canvas.add(&control);
    s.run_jobs();

    assert!(!s.canvas.has_composition_visual());
    assert!(!control.has_composition_visual());
    assert!(child.has_composition_visual());
    assert!(control.own_composition_visual().is_none());

    // Read-only access via `own_composition_visual()` must return the child's visual without
    // materializing its elided parent or invalidating readback on the next pass.
    let child_cv = child.own_composition_visual().expect("child owns a composition visual");
    assert!(!control.has_composition_visual(), "own_composition_visual must not materialize elided parent");
    s.compositor.readback().next_read();
    let rb = child_cv.try_get_valid_readback().expect("child readback remains valid");
    assert_eq!(rb.matrix, Matrix::create_translation(40.0, 60.0));
}

// --- frame capture (#2257) ----------------------------------------------------------------

/// A backend context whose render targets keep their frame and are drawn on directly (no layer),
/// and whose offscreen targets are logged.
struct DirectTargetsContext {
    log: crate::rendering::testing::DrawingLog,
}

impl crate::platform::IOptionalFeatureProvider for DirectTargetsContext {
    fn try_get_feature(&self, _feature_type: std::any::TypeId) -> Option<Rc<dyn std::any::Any>> {
        None
    }
}

impl crate::platform::IPlatformRenderInterfaceContext for DirectTargetsContext {
    fn create_render_target(
        &self,
        _surfaces: &[Arc<dyn crate::platform::surfaces::IPlatformRenderSurface>],
    ) -> Rc<dyn crate::platform::IRenderTarget> {
        let target = crate::rendering::testing::MockRenderTarget::new(self.log.clone());
        target.properties.set(crate::platform::RenderTargetProperties {
            retains_previous_frame_contents: true,
            is_suitable_for_direct_rendering: true,
        });
        target
    }
    fn create_offscreen_render_target(
        &self,
        pixel_size: PixelSize,
        _scaling: Vector,
        _enable_text_antialiasing: bool,
    ) -> Rc<dyn crate::platform::IDrawingContextLayerImpl> {
        self.log.push(format!("Offscreen {pixel_size}"));
        Rc::new(crate::rendering::testing::MockDrawingContextLayerImpl::new(self.log.clone(), pixel_size))
    }
    fn is_lost(&self) -> bool {
        false
    }
    fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
        None
    }
    fn dispose(&self) {}
}

#[test]
fn capture_frame_reads_back_the_layer_the_target_drew() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    s.canvas.add(&TestBorder::filled(30.0, 50.0, 20.0, 10.0));
    s.run_jobs();
    assert_eq!(1, log.count("CreateLayer"), "{:?}", log.entries());
    log.clear();

    let task = s.renderer.composition_target().capture_frame();

    assert!(!task.is_completed(), "the capture waits for the next batch");
    s.run_jobs();
    let frame = task.take_result().expect("the capture ran").expect("the capture succeeded");
    assert_eq!(PixelSize::new(1000, 1000), frame.pixel_size());
    // The layer is read: nothing is drawn again, and no offscreen target is created.
    assert_eq!(0, log.count("DrawRectangle"), "{:?}", log.entries());
    assert_eq!(0, log.count("CreateLayer"), "{:?}", log.entries());
}

#[test]
fn capture_frame_takes_the_changes_made_before_the_call() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    s.run_jobs();
    log.clear();

    s.canvas.add(&TestBorder::filled(30.0, 50.0, 20.0, 10.0));
    let task = s.renderer.composition_target().capture_frame();
    s.run_jobs();

    assert!(task.is_completed_successfully());
    // The batch of the capture drew the new control before the layer was read.
    assert_eq!(1, log.count("DrawRectangle Red"), "{:?}", log.entries());
}

#[test]
fn capture_frame_of_a_target_without_a_layer_draws_the_tree_offscreen_with_the_same_backend() {
    let s = CompositorCanvas::with_size_and_setup(Size::new(200.0, 100.0), |render_interface| {
        render_interface.set_backend_context_factory(|log, _| {
            let context: Rc<dyn crate::platform::IPlatformRenderInterfaceContext> =
                Rc::new(DirectTargetsContext { log: log.clone() });
            context
        });
    });
    let log = s.render_interface.log().clone();
    s.canvas.add(&TestBorder::filled(30.0, 50.0, 20.0, 10.0));
    s.run_jobs();
    assert_eq!(0, log.count("CreateLayer"), "{:?}", log.entries());
    log.clear();

    let task = s.renderer.composition_target().capture_frame();
    s.run_jobs();

    let frame = task.take_result().expect("the capture ran").expect("the capture succeeded");
    assert_eq!(PixelSize::new(200, 100), frame.pixel_size());
    assert_eq!(1, log.count("Offscreen 200, 100"), "{:?}", log.entries());
    assert_eq!(1, log.count("DrawRectangle Red"), "{:?}", log.entries());
}

#[test]
fn capture_frame_is_not_ready_while_the_target_waits_for_its_surface() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    s.run_jobs();
    log.leave_targets_not_ready(true);
    s.canvas.add(&TestBorder::filled(30.0, 50.0, 20.0, 10.0));

    let task = s.renderer.composition_target().capture_frame();
    s.run_jobs();

    let error = task.exception().expect("the capture failed");
    let error = super::FrameCaptureError::of(&error).expect("a frame capture error");
    assert_eq!(super::FrameCaptureErrorKind::NotReady, error.kind());
}

#[test]
fn capture_frame_of_a_disposed_target_fails_at_once() {
    let s = CompositorCanvas::new();
    let target = bare_target(&s);
    target.dispose();

    let task = target.capture_frame();

    assert!(task.is_faulted());
    let error = task.exception().expect("the capture failed");
    assert_eq!(
        super::FrameCaptureErrorKind::NotReady,
        super::FrameCaptureError::of(&error).expect("a frame capture error").kind()
    );
}

#[test]
fn a_backend_with_a_device_captures_offscreen_only_on_that_device() {
    use crate::platform::{IDrawingContextLayerImpl, IDrawingContextLayerWithRenderContextAffinityImpl};
    use crate::rendering::testing::{DrawingLog, MockDrawingContextLayerImpl};
    use super::server::offscreen_capture_allowed;

    struct OnDevice(MockDrawingContextLayerImpl);
    impl crate::platform::IBitmapImpl for OnDevice {
        fn dpi(&self) -> Vector {
            self.0.dpi()
        }
        fn pixel_size(&self) -> PixelSize {
            self.0.pixel_size()
        }
        fn version(&self) -> i32 {
            0
        }
        fn save(
            &self,
            stream: &mut dyn std::io::Write,
            options: &crate::media::imaging::BitmapEncoderOptions,
        ) -> std::io::Result<()> {
            self.0.save(stream, options)
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }
    impl IDrawingContextLayerImpl for OnDevice {
        fn blit(&self, context: &mut dyn crate::platform::IDrawingContextImpl) {
            self.0.blit(context)
        }
        fn can_blit(&self) -> bool {
            true
        }
        fn is_corrupted(&self) -> bool {
            false
        }
        fn create_drawing_context(&self) -> Box<dyn crate::platform::IDrawingContextImpl> {
            self.0.create_drawing_context()
        }
        fn create_shared_snapshot(&self) -> Arc<crate::platform::SharedBitmapImpl> {
            self.0.create_shared_snapshot()
        }
        fn as_layer_with_render_context_affinity(&self) -> Option<&dyn IDrawingContextLayerWithRenderContextAffinityImpl> {
            Some(self)
        }
    }
    impl IDrawingContextLayerWithRenderContextAffinityImpl for OnDevice {
        fn has_render_context_affinity(&self) -> bool {
            true
        }
        fn create_non_affined_snapshot(&self) -> Arc<crate::platform::SharedBitmapImpl> {
            self.0.create_shared_snapshot()
        }
    }

    let size = PixelSize::new(4, 4);
    let in_memory = MockDrawingContextLayerImpl::new(DrawingLog::new(), size);
    let on_device = OnDevice(MockDrawingContextLayerImpl::new(DrawingLog::new(), size));
    // Without a device the window is drawn in memory by the backend: its offscreen target is the same renderer.
    assert!(offscreen_capture_allowed(false, &in_memory));
    // With a device, only a target on that device: anything else would be another renderer.
    assert!(!offscreen_capture_allowed(true, &in_memory));
    assert!(offscreen_capture_allowed(true, &on_device));
}

#[test]
fn compare_framebuffers_reports_counts_bounds_tolerance_and_size_mismatch() {
    use crate::platform::{AlphaFormat, ILockedFramebuffer, PixelFormat, PixelFormats};
    use super::{compare_framebuffers, FrameCaptureErrorKind};

    struct MemFb {
        pixels: Vec<u8>,
        size: PixelSize,
        format: PixelFormat,
        alpha: AlphaFormat,
    }
    impl ILockedFramebuffer for MemFb {
        fn address(&self) -> *mut u8 {
            self.pixels.as_ptr().cast_mut()
        }
        fn size(&self) -> PixelSize {
            self.size
        }
        fn row_bytes(&self) -> i32 {
            self.size.width * 4
        }
        fn dpi(&self) -> Vector {
            Vector::new(96.0, 96.0)
        }
        fn format(&self) -> PixelFormat {
            self.format
        }
        fn alpha_format(&self) -> AlphaFormat {
            self.alpha
        }
        fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
            let mut copy = self.pixels.clone();
            access(&mut copy);
        }
        fn dispose(&self) {}
    }

    let size = PixelSize::new(4, 3);
    let mut actual = vec![100u8; 4 * 3 * 4];
    let expected = actual.clone();
    // Exact match: 0 diffs, total = 12, empty bounds.
    let a = MemFb { pixels: actual.clone(), size, format: PixelFormats::RGBA8888, alpha: AlphaFormat::Premul };
    let e = MemFb { pixels: expected, size, format: PixelFormats::RGBA8888, alpha: AlphaFormat::Premul };
    let res = compare_framebuffers(&a, &e, 0, false).expect("identical framebuffers");
    assert_eq!(res.differing_pixels, 0);
    assert_eq!(res.total_pixels, 12);
    assert_eq!(res.diff_bounds, crate::PixelRect::new(0, 0, 0, 0));
    assert!(res.diff_image.is_none());

    // Differ at (1, 1) by +3 on red and (3, 2) by +10 on green.
    actual[(1 * 4 + 1) * 4] = 103;
    actual[(2 * 4 + 3) * 4 + 1] = 110;
    let a = MemFb { pixels: actual, size, format: PixelFormats::RGBA8888, alpha: AlphaFormat::Premul };
    let res0 = compare_framebuffers(&a, &e, 0, false).expect("tol=0");
    assert_eq!(res0.differing_pixels, 2);
    assert_eq!(res0.total_pixels, 12);
    assert_eq!(res0.diff_bounds, crate::PixelRect::new(1, 1, 3, 2));

    // Tolerance 5 absorbs (1, 1) (+3) and leaves only (3, 2) (+10).
    let res5 = compare_framebuffers(&a, &e, 5, false).expect("tol=5");
    assert_eq!(res5.differing_pixels, 1);
    assert_eq!(res5.diff_bounds, crate::PixelRect::new(3, 2, 1, 1));

    // Size mismatch returns InvalidArgument.
    let small = MemFb {
        pixels: vec![0u8; 2 * 2 * 4],
        size: PixelSize::new(2, 2),
        format: PixelFormats::RGBA8888,
        alpha: AlphaFormat::Premul,
    };
    let err = compare_framebuffers(&a, &small, 0, false).err().expect("size mismatch");
    assert_eq!(err.kind(), FrameCaptureErrorKind::InvalidArgument);
}

#[test]
fn an_automatic_kept_gpu_surface_promotes_hits_invalidates_and_cleans_up() {
    use crate::media::{Brushes, TranslateTransform};
    use crate::platform::surfaces::IPlatformRenderSurface;
    use crate::platform::{
        IDrawingContextLayerImpl, IOptionalFeatureProvider, IPlatformGraphicsContext, IPlatformRenderInterfaceContext,
        IRenderTarget,
    };
    use crate::rendering::composition::server::KEPT_SETTLED_FRAMES;
    use crate::rendering::testing::{DrawingLog, MockDrawingContextLayerImpl, MockRenderTarget};
    use std::any::{Any, TypeId};

    struct GpuMockContext {
        log: DrawingLog,
    }
    impl IOptionalFeatureProvider for GpuMockContext {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }
    impl IPlatformRenderInterfaceContext for GpuMockContext {
        fn create_render_target(&self, _surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> Rc<dyn IRenderTarget> {
            MockRenderTarget::new(self.log.clone())
        }
        fn create_offscreen_render_target(
            &self,
            pixel_size: PixelSize,
            _scaling: Vector,
            _enable_text_antialiasing: bool,
        ) -> Rc<dyn IDrawingContextLayerImpl> {
            Rc::new(MockDrawingContextLayerImpl::new(self.log.clone(), pixel_size))
        }
        fn is_lost(&self) -> bool {
            false
        }
        fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
            Some(PixelSize::new(4096, 4096))
        }
        fn dispose(&self) {}
    }

    let s = CompositorCanvas::with_size_and_setup(Size::new(1000.0, 1000.0), |render_interface| {
        render_interface.set_backend_context_factory(|log: &DrawingLog, _: Option<Rc<dyn IPlatformGraphicsContext>>| {
            let context: Rc<dyn IPlatformRenderInterfaceContext> = Rc::new(GpuMockContext { log: log.clone() });
            context
        });
    });
    let log = s.render_interface.log().clone();

    let shift = TranslateTransform::new();
    let card = TestBorder::new();
    card.set_bounds(Rect::new(0.0, 0.0, 200.0, 100.0));
    card.set_render_transform(Some((&shift).into()));
    let mut children = Vec::new();
    for i in 0..40 {
        let tile = TestBorder::filled((i % 10) as f64 * 18.0, (i / 10) as f64 * 22.0, 16.0, 18.0);
        card.add(&tile);
        children.push(tile);
    }
    s.canvas.add(&card);
    s.run_jobs();

    // Move the card every frame without changing its children until it promotes.
    for frame in 1..=(KEPT_SETTLED_FRAMES + 2) {
        log.clear();
        shift.set_y(frame as f64 * 2.0);
        s.run_jobs();
    }

    // Once promoted, moving the card again blits the kept surface with 0 child rectangle draws.
    log.clear();
    shift.set_y(100.0);
    s.run_jobs();
    assert_eq!(0, log.count("DrawRectangle Red"), "kept surface should skip 40 child draws: {:?}", log.entries());
    assert!(
        log.entries().iter().any(|e| e.starts_with("DrawBitmap")),
        "expected a DrawBitmap blit from kept surface: {:?}",
        log.entries()
    );
    let server_target = s
        .compositor
        .server()
        .get::<ServerCompositionTarget>(s.renderer.composition_target().server())
        .expect("server target");
    let (tracked, active, vram) = server_target.kept_surfaces().stats_for_tests();
    assert_eq!(tracked, 1);
    assert_eq!(active, 1);
    assert!(vram > 0);

    // Mutating one child invalidates the kept surface immediately with zero stale frames.
    log.clear();
    children[0].set_background(Some(Brushes::blue()));
    s.run_jobs();
    assert_eq!(1, log.count("DrawRectangle Blue"), "mutated child must redraw immediately: {:?}", log.entries());
    let (_, active_after_mut, vram_after_mut) = server_target.kept_surfaces().stats_for_tests();
    assert_eq!(active_after_mut, 0);
    assert_eq!(vram_after_mut, 0);

    // Removing the card cleans up its tracking slot and GPU resources completely.
    s.canvas.remove(&card);
    s.run_jobs();
    let (tracked_after_rm, active_after_rm, vram_after_rm) = server_target.kept_surfaces().stats_for_tests();
    assert_eq!((tracked_after_rm, active_after_rm, vram_after_rm), (0, 0, 0));
}

/// The items under a tile that clips are passed over with it where its clip is missed, and are hit where it lets them show
/// (docs/porting/desktop-performance.md, section 9.133).
#[test]
fn the_items_in_the_clips_of_many_tiles_are_hit_where_they_show() {
    const COLUMNS: usize = 40;
    let s = CompositorCanvas::new();
    let mut tiles = Vec::new();
    for index in 0..1200 {
        let tile = TestBorder::filled((index % COLUMNS) as f64 * 20.0, (index / COLUMNS) as f64 * 20.0, 18.0, 18.0);
        tile.set_clip_to_bounds(true);
        // Bigger than what the tile shows of it, and over the next tiles.
        let inner = TestBorder::filled(10.0, 10.0, 30.0, 30.0);
        tile.add(&inner);
        s.canvas.add(&tile);
        tiles.push((tile, inner));
    }
    s.run_jobs();
    assert_eq!(2400, item_elements(&s.canvas).len());
    for index in [0, 1, 39, 40, 617, 1199] {
        let (x, y) = ((index % COLUMNS) as f64 * 20.0, (index / COLUMNS) as f64 * 20.0);
        let (tile, inner) = &tiles[index];
        s.assert_hit_test(x + 5.0, y + 5.0, None, &[tile]);
        s.assert_hit_test(x + 15.0, y + 15.0, None, &[inner, tile]);
        s.assert_hit_test_first(x + 15.0, y + 15.0, None, Some(inner));
        // Between the tiles nothing is hit, though the inner ones of three tiles are there.
        s.assert_hit_test(x + 19.0, y + 15.0, None, &[]);
    }

    // A tile that moves takes what is in its clip with it.
    let (tile, inner) = &tiles[617];
    tile.set_bounds(Rect::new(900.0, 900.0, 18.0, 18.0));
    let (x, y) = ((617 % COLUMNS) as f64 * 20.0, (617 / COLUMNS) as f64 * 20.0);
    s.assert_hit_test(x + 15.0, y + 15.0, None, &[]);
    s.assert_hit_test(915.0, 915.0, None, &[inner, tile]);
}
