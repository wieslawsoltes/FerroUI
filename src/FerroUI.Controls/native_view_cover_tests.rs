//! Tests of the native views below the main surface (#2672): where they show, and what of them
//! takes the pointer when something is painted over them.

use crate::native_view_cover::{cover_of, NativeViewPlace};
use crate::platform::INativeControlHostImpl;
use crate::storage_misc_tests::TestNativeControlHostImpl;
use crate::testing::{MockWindowingPlatform, NullRenderer, TestServices, UnitTestApplication};
use crate::native_control_host_tests::frame;
use crate::{Border, Canvas, Control, NativeControlHost, Panel, Window};
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{Brushes, DrawingContext, SolidColorBrush, Colors, IBrush};
use ferroui_base::rendering::composition::drawing::RenderDataDrawingContext;
use ferroui_base::rendering::composition::{
    INativeOverlaySurface, INativeOverlaySurfaceProvider, NativeOverlayMode, OverlayTilePlan,
};
use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{PixelPoint, PixelRect, PixelRegion, Point, Rect, Ref, Thickness, Visual};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A platform whose surface lies over its native views.
struct SurfaceAbove {
    over: bool,
    told: RefCell<Vec<(PixelRegion, PixelRegion, f64)>>,
    disposed: Cell<u32>,
}

impl SurfaceAbove {
    fn new(over: bool) -> Rc<Self> {
        Rc::new(Self { over, told: RefCell::default(), disposed: Cell::new(0) })
    }

    fn last(&self) -> (PixelRegion, PixelRegion) {
        self.told.borrow().last().map(|told| (told.0.clone(), told.1.clone())).unwrap_or_default()
    }
}

impl INativeOverlaySurfaceProvider for SurfaceAbove {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn sync_overlay_tiles(&self, _tiles: &[OverlayTilePlan], _render_scaling: f64) {}

    fn overlay_surface(&self, _tile_index: u32) -> Option<Rc<dyn INativeOverlaySurface>> {
        None
    }

    fn overlay_contains_point(&self, _window_pixel_point: PixelPoint) -> bool {
        false
    }

    fn dispose_all_overlays(&self) {
        self.disposed.set(self.disposed.get() + 1);
    }

    fn draws_over_native_hosts(&self) -> bool {
        self.over
    }

    fn set_native_regions(&self, shown: &PixelRegion, interactive: &PixelRegion, render_scaling: f64) {
        self.told.borrow_mut().push((shown.clone(), interactive.clone(), render_scaling));
    }
}

struct Scene {
    window: Ref<Window>,
    panel: Ref<Panel>,
    platform: Rc<SurfaceAbove>,
    native: Rc<TestNativeControlHostImpl>,
}

impl Scene {
    /// A frame of the application, and what its renderer says when it is drawn.
    fn frame(&self) {
        frame();
        let renderer = self.window.renderer();
        let renderer = renderer.as_any().downcast_ref::<NullRenderer>().expect("the renderer of the tests");
        renderer.raise_scene_invalidated(Rect::new(0.0, 0.0, 400.0, 300.0));
        Dispatcher::ui_thread().run_jobs(None);
    }
}

/// A window of 400 by 300 with a panel in it, whose platform draws over its native views if `over`.
fn scene(over: bool) -> Scene {
    let window_impl = MockWindowingPlatform::create_window_mock_with_size(400.0, 300.0);
    let native = TestNativeControlHostImpl::new();
    window_impl.setup_feature::<dyn INativeControlHostImpl>(native.clone());
    let platform = SurfaceAbove::new(over);
    window_impl.setup_feature::<dyn INativeOverlaySurfaceProvider>(platform.clone());
    let window = Window::with_impl(window_impl);
    let panel = Panel::new();
    window.set_content(Some(Control::boxed(panel.clone())));
    window.show();
    frame();
    Scene { window, panel, platform, native }
}

fn at(control: &Control, x: f64, y: f64, width: f64, height: f64) {
    control.set_margin(Thickness::new(x, y, 0.0, 0.0));
    control.set_width(width);
    control.set_height(height);
    control.set_horizontal_alignment(HorizontalAlignment::Left);
    control.set_vertical_alignment(VerticalAlignment::Top);
}

fn native_view(x: f64, y: f64, width: f64, height: f64) -> Ref<NativeControlHost> {
    let host = NativeControlHost::new();
    at(&host, x, y, width, height);
    host
}

fn filled(x: f64, y: f64, width: f64, height: f64) -> Ref<Border> {
    let border = Border::new();
    border.set_background(Some(Brushes::red()));
    at(&border, x, y, width, height);
    border
}

fn region(rects: &[(i32, i32, i32, i32)]) -> PixelRegion {
    PixelRegion::from_rects(&rects.iter().map(|r| PixelRect::new(r.0, r.1, r.2, r.3)).collect::<Vec<_>>())
}

#[test]
fn a_native_view_goes_below_the_surface_and_what_is_painted_after_it_takes_the_pointer() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let scene = scene(true);
    // Painted before the view: it is under it.
    scene.panel.children().add(filled(0.0, 0.0, 400.0, 300.0));
    scene.panel.children().add(native_view(20.0, 30.0, 200.0, 100.0));
    scene.frame();

    let attachment = scene.native.attachments.borrow()[0].clone();
    assert_eq!(Some(&true), attachment.below.borrow().last());
    let all = region(&[(20, 30, 200, 100)]);
    assert_eq!((all.clone(), all.clone()), scene.platform.last());

    // A flyout over its right half.
    let flyout = filled(120.0, 0.0, 200.0, 300.0);
    scene.panel.children().add(flyout.clone());
    scene.frame();
    assert_eq!((all.clone(), region(&[(20, 30, 100, 100)])), scene.platform.last());

    flyout.set_is_visible(false);
    scene.frame();
    assert_eq!((all.clone(), all), scene.platform.last());
}

#[test]
fn only_what_takes_the_pointer_covers_a_native_view() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let scene = scene(true);
    scene.panel.children().add(native_view(0.0, 0.0, 200.0, 200.0));
    let all = region(&[(0, 0, 200, 200)]);

    // A panel that draws nothing, a control the pointer passes through, and a frame with a stroke
    // only: none of them keeps the pointer from the view.
    let empty = Panel::new();
    let passed = filled(0.0, 0.0, 200.0, 200.0);
    passed.set_is_hit_test_visible(false);
    let frame_only = Border::new();
    frame_only.set_border_brush(Some(Brushes::red()));
    frame_only.set_border_thickness(Thickness::uniform(2.0));
    at(&frame_only, 0.0, 0.0, 200.0, 200.0);
    scene.panel.children().add(empty.clone());
    scene.panel.children().add(passed);
    scene.panel.children().add(frame_only);
    scene.frame();
    assert_eq!((all.clone(), all.clone()), scene.platform.last());

    // A button deep inside of the panel that draws nothing does, and so does a transparent
    // background: it takes the pointer without being seen.
    empty.children().add(filled(10.0, 10.0, 20.0, 20.0));
    let scrim = Border::new();
    let transparent: Rc<dyn IBrush> = SolidColorBrush::with_color(Colors::TRANSPARENT).into();
    scrim.set_background(Some(transparent));
    at(&scrim, 0.0, 100.0, 400.0, 200.0);
    scene.panel.children().add(scrim);
    scene.frame();
    let (shown, interactive) = scene.platform.last();
    assert_eq!(all, shown);
    let mut expected = region(&[(0, 0, 200, 100)]);
    expected.difference_rect(PixelRect::new(10, 10, 20, 20));
    assert_eq!(expected, interactive);
}

#[test]
fn a_native_view_shows_within_the_clips_above_it() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let scene = scene(true);
    // A viewport of 100 by 100 with a view that is scrolled half out of it.
    let viewport = Border::new();
    viewport.set_clip_to_bounds(true);
    at(&viewport, 50.0, 50.0, 100.0, 100.0);
    let content = Canvas::new();
    let view = NativeControlHost::new();
    view.set_width(80.0);
    view.set_height(80.0);
    Canvas::set_top(&view, -40.0);
    content.children().add(view.clone());
    viewport.set_child(content);
    scene.panel.children().add(viewport.clone());
    scene.frame();
    let half = region(&[(50, 50, 80, 40)]);
    assert_eq!((half.clone(), half), scene.platform.last());

    // Scrolled out of it altogether.
    Canvas::set_top(&view, -200.0);
    scene.frame();
    assert_eq!((PixelRegion::new(), PixelRegion::new()), scene.platform.last());

    // And back, in a viewport that is hidden after that.
    Canvas::set_top(&view, 0.0);
    scene.frame();
    assert_eq!(region(&[(50, 50, 80, 80)]), scene.platform.last().0);
    viewport.set_is_visible(false);
    scene.frame();
    assert_eq!((PixelRegion::new(), PixelRegion::new()), scene.platform.last());
}

#[test]
fn two_native_views_over_each_other_are_one_region() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let scene = scene(true);
    scene.panel.children().add(native_view(0.0, 0.0, 100.0, 100.0));
    scene.panel.children().add(filled(40.0, 0.0, 20.0, 200.0));
    scene.panel.children().add(native_view(50.0, 50.0, 100.0, 100.0));
    scene.frame();
    let (shown, interactive) = scene.platform.last();
    assert_eq!(region(&[(0, 0, 100, 100), (50, 50, 100, 100)]), shown);
    // The bar lies over the first view and under the second.
    assert_eq!(region(&[(0, 0, 40, 100), (60, 0, 40, 50), (50, 50, 100, 100)]), interactive);
}

#[test]
fn the_region_follows_the_z_order_of_the_children() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let scene = scene(true);
    let bar = filled(0.0, 0.0, 400.0, 20.0);
    bar.set_z_index(1);
    scene.panel.children().add(bar.clone());
    scene.panel.children().add(native_view(0.0, 0.0, 100.0, 100.0));
    scene.frame();
    assert_eq!(region(&[(0, 20, 100, 80)]), scene.platform.last().1);
    bar.set_z_index(-1);
    scene.frame();
    assert_eq!(region(&[(0, 0, 100, 100)]), scene.platform.last().1);
}

#[test]
fn the_platform_is_told_only_of_changes_and_that_the_last_view_left() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let scene = scene(true);
    scene.panel.children().add(native_view(0.0, 0.0, 100.0, 100.0));
    scene.frame();
    let told = scene.platform.told.borrow().len();
    let other = filled(200.0, 200.0, 10.0, 10.0);
    scene.panel.children().add(other.clone());
    scene.frame();
    other.set_width(20.0);
    scene.frame();
    assert_eq!(told, scene.platform.told.borrow().len());

    scene.panel.children().remove_at(0);
    scene.frame();
    assert_eq!((PixelRegion::new(), PixelRegion::new()), scene.platform.last());
    scene.window.close();
}

#[test]
fn a_view_stays_above_where_the_platform_or_the_host_wants_it_there() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let above = scene(false);
    above.panel.children().add(native_view(0.0, 0.0, 100.0, 100.0));
    above.frame();
    assert_eq!(Some(&false), above.native.attachments.borrow()[0].below.borrow().last());
    assert!(above.platform.told.borrow().is_empty());

    let over = scene(true);
    let host = native_view(0.0, 0.0, 100.0, 100.0);
    over.panel.children().add(host.clone());
    over.frame();
    let attachment = over.native.attachments.borrow()[0].clone();
    assert!(draws_at(&host, Point::new(50.0, 50.0)));
    host.set_overlay_mode(NativeOverlayMode::AirspaceClipped);
    over.frame();
    assert_eq!(Some(&false), attachment.below.borrow().last());
    assert_eq!((PixelRegion::new(), PixelRegion::new()), over.platform.last());
    assert!(!draws_at(&host, Point::new(50.0, 50.0)));
    host.set_overlay_mode(NativeOverlayMode::SlicedGpuOverlay);
    over.frame();
    assert_eq!(Some(&true), attachment.below.borrow().last());
    assert_eq!(region(&[(0, 0, 100, 100)]), over.platform.last().1);
}

fn draws_at(visual: &Visual, point: Point) -> bool {
    let mut recorder = RenderDataDrawingContext::new(None);
    visual.render(&mut DrawingContext::new(&mut recorder));
    let hit = recorder.recorded_hit(point);
    recorder.reset();
    hit
}

#[test]
fn a_view_outside_of_the_tree_is_nowhere() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let scene = scene(true);
    let host = native_view(0.0, 0.0, 100.0, 100.0);
    assert_eq!(PixelRect::default(), cover_of(&host, &scene.window, 1.0).shown);
    let place = NativeViewPlace { bounds: Rect::new(0.0, 0.0, 10.0, 10.0) };
    assert!(place.hit_test(Point::new(5.0, 5.0)) && !place.hit_test(Point::new(15.0, 5.0)));
}
