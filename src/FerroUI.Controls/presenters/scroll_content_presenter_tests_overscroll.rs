//! The overscroll of the scroll content presenter (#1840): the content pulled or flung past an
//! edge with `ScrollViewer.OverscrollEffect` and `ScrollViewer.ScrollPhysics`. Not upstream.

use crate::presenters::ScrollContentPresenter;
use crate::test_support::{test_scope, TestRoot};
use crate::{Border, Control, ScrollViewer};
use ferroui_base::input::{
    rubber_band_distance, IPointer, IScrollable, KeyModifiers, OverscrollEffect, PlatformScrolling, Pointer,
    PointerPointProperties, PointerType, PointerUpdateKind, PointerWheelEventArgs, PointerWheelGesture,
    PointerWheelPhase, RawInputModifiers, ScrollGestureEndedEventArgs, ScrollGestureEventArgs, ScrollPhysicsKind,
};
use ferroui_base::{Matrix, Point, Ref, Vector};
use std::rc::Rc;
use std::time::Duration;

fn border(width: f64, height: f64) -> Ref<Border> {
    let border = Border::new();
    border.set_width(width);
    border.set_height(height);
    border
}

/// A presenter of 100 x 100 that scrolls a content of 100 x 300 vertically, laid out in a root.
fn presenter() -> (Ref<ScrollContentPresenter>, Ref<Border>, Ref<TestRoot>) {
    let target = ScrollContentPresenter::new();
    target.set_can_vertically_scroll(true);
    target.set_width(100.0);
    target.set_height(100.0);
    let content = border(100.0, 300.0);
    target.set_content(Some(Control::boxed(&content)));
    let root = TestRoot::with_child(target.clone());
    root.layout_manager().execute_initial_layout_pass();
    (target, content, root)
}

fn drag(target: &ScrollContentPresenter, id: i32, delta: Vector) -> ScrollGestureEventArgs {
    let e = ScrollGestureEventArgs::new(id, delta);
    target.raise_event(&e);
    e
}

fn axis_y(target: &ScrollContentPresenter) -> Option<super::scroll_content_presenter_overscroll::OverscrollAxis> {
    target.overscroll_axes().map(|axes| axes[1])
}

#[test]
fn without_an_edge_effect_the_content_stops_at_the_edge_as_before() {
    let _scope = test_scope();
    // The scrolling of the desktop systems on any host.
    let _standard = PlatformScrolling::enter_scope(PlatformScrolling::STANDARD);
    let (target, content, _root) = presenter();
    assert_eq!(ScrollViewer::get_overscroll_effect(&target), OverscrollEffect::Platform);
    assert_eq!(target.overscroll_effect(), OverscrollEffect::None, "the standard scrolling: none, as on the desktop");
    assert!(!IScrollable::can_overscroll(&*target));
    assert!(IScrollable::scroll_physics(&*target).is_none(), "the standard inertia");

    let e = drag(&target, 1, Vector::new(0.0, -50.0));
    assert!(!e.handled(), "scrolling chains to the parent at the edge, as before");
    assert!(!e.should_end_scroll_gesture());
    assert!(!target.has_overscroll());
    assert_eq!(content.manipulation_transform(), None);
    assert_eq!(target.offset(), Vector::default());
}

#[test]
fn a_rubber_band_pull_moves_the_content_and_moving_back_takes_it_back_first() {
    let _scope = test_scope();
    let (target, content, _root) = presenter();
    ScrollViewer::set_overscroll_effect_on(&target, OverscrollEffect::RubberBand);
    ScrollViewer::set_scroll_physics_on(&target, ScrollPhysicsKind::Apple);
    assert!(IScrollable::can_overscroll(&*target));
    assert!(IScrollable::scroll_physics(&*target).is_some());

    // Pulled down by 50 at the top: the band shows less, against the viewport of 100.
    let e = drag(&target, 1, Vector::new(0.0, -50.0));
    assert!(e.handled());
    let shown = rubber_band_distance(50.0, 100.0);
    let axis = axis_y(&target).unwrap();
    assert_eq!((axis.edge, axis.pull, axis.motion.distance), (-1.0, 50.0, shown));
    assert_eq!(content.manipulation_transform(), Some(Matrix::create_translation(0.0, shown)));
    assert_eq!(target.offset(), Vector::default());

    // Back up by 30: the pull goes to 20, the offset stays.
    assert!(drag(&target, 1, Vector::new(0.0, 30.0)).handled());
    assert_eq!(axis_y(&target).unwrap().pull, 20.0);
    assert_eq!(target.offset(), Vector::default());

    // Back up by 40 more: the pull ends and the content scrolls by the rest.
    assert!(drag(&target, 1, Vector::new(0.0, 40.0)).handled());
    assert!(!target.has_overscroll());
    assert_eq!(content.manipulation_transform(), None);
    assert_eq!(target.offset(), Vector::new(0.0, 20.0));
}

#[test]
fn a_released_pull_returns_on_the_physics_and_the_state_goes_away() {
    let _scope = test_scope();
    let (target, content, _root) = presenter();
    ScrollViewer::set_overscroll_effect_on(&target, OverscrollEffect::RubberBand);
    drag(&target, 1, Vector::new(0.0, -80.0));
    // A held pull does not move on frames.
    assert!(!target.advance_overscroll(Duration::from_millis(16)));
    assert!(target.has_overscroll());

    target.raise_event(&ScrollGestureEndedEventArgs::new(1));
    let start = axis_y(&target).unwrap().motion.distance;
    let mut frames = 0;
    while target.advance_overscroll(Duration::from_millis(16)) {
        let distance = axis_y(&target).unwrap().motion.distance;
        assert!(distance < start);
        frames += 1;
        assert!(frames < 200);
    }
    assert!(frames > 5, "{frames}");
    assert!(!target.has_overscroll());
    assert_eq!(content.manipulation_transform(), None);
}

#[test]
fn a_new_contact_catches_a_returning_overscroll() {
    let _scope = test_scope();
    let (target, _content, _root) = presenter();
    ScrollViewer::set_overscroll_effect_on(&target, OverscrollEffect::Stretch);
    ScrollViewer::set_scroll_physics_on(&target, ScrollPhysicsKind::Android);
    drag(&target, 1, Vector::new(0.0, -60.0));
    target.raise_event(&ScrollGestureEndedEventArgs::new(1));
    target.advance_overscroll(Duration::from_millis(16));
    let returning = axis_y(&target).unwrap().motion.distance;
    assert!(returning < 60.0 && returning > 0.0);

    // The next contact pulls on from where the overscroll is.
    drag(&target, 2, Vector::new(0.0, -10.0));
    let axis = axis_y(&target).unwrap();
    assert!((axis.pull - (returning + 10.0)).abs() < 1e-9, "{axis:?}");
    assert_eq!(axis.motion.velocity, 0.0);
    assert!(!target.advance_overscroll(Duration::from_millis(16)), "held again");
}

#[test]
fn the_stretch_scales_the_content_about_the_edge_it_is_pulled_past() {
    let _scope = test_scope();
    let (target, content, _root) = presenter();
    ScrollViewer::set_overscroll_effect_on(&target, OverscrollEffect::Stretch);
    ScrollViewer::set_scroll_physics_on(&target, ScrollPhysicsKind::Android);
    // At the end (offset 200), pulled up by 50: Android's pull is linear.
    target.set_offset(Vector::new(0.0, 200.0));
    target.update_layout();
    drag(&target, 1, Vector::new(0.0, 50.0));
    let axis = axis_y(&target).unwrap();
    assert_eq!((axis.edge, axis.motion.distance), (1.0, 50.0));

    let transform = content.manipulation_transform().unwrap();
    let scale = OverscrollEffect::stretch_scale(50.0, 100.0);
    assert!(scale > 1.0);
    // The bottom of the viewport, in the coordinates of the content, stays; a point above it
    // moves away from it by the scale.
    let position = content.bounds().position();
    let bottom = Point::new(0.0, 100.0 - position.y);
    let moved = bottom.transform(transform);
    assert!((moved.y - bottom.y).abs() < 1e-9, "{moved:?}");
    let above = Point::new(0.0, bottom.y - 40.0);
    assert!((above.transform(transform).y - (bottom.y - 40.0 * scale)).abs() < 1e-9);
}

#[test]
fn a_fling_that_reaches_the_edge_is_absorbed_once() {
    let _scope = test_scope();
    let (target, _content, _root) = presenter();
    ScrollViewer::set_overscroll_effect_on(&target, OverscrollEffect::Stretch);
    ScrollViewer::set_scroll_physics_on(&target, ScrollPhysicsKind::Android);
    target.set_offset(Vector::new(0.0, 190.0));

    // A frame of a fling at 1000 pixels per second reaches the end with 20 to spare.
    let e = ScrollGestureEventArgs::new_inertial(7, Vector::new(0.0, 30.0), Vector::new(0.0, 1000.0));
    target.raise_event(&e);
    assert_eq!(target.offset(), Vector::new(0.0, 200.0));
    let axis = axis_y(&target).unwrap();
    // `EdgeEffect.onAbsorb`: 13 times the velocity.
    assert_eq!((axis.edge, axis.motion.distance, axis.motion.velocity), (1.0, 0.0, 13_000.0));

    // The next frame of the fling does not absorb again; the overscroll grows, then returns.
    let e = ScrollGestureEventArgs::new_inertial(7, Vector::new(0.0, 10.0), Vector::new(0.0, 900.0));
    target.raise_event(&e);
    assert!(!e.handled(), "the fling ends at the edge, as before");
    assert_eq!(axis_y(&target).unwrap().motion.velocity, 13_000.0);
    assert!(target.advance_overscroll(Duration::from_millis(16)));
    assert!(axis_y(&target).unwrap().motion.distance > 0.0);
    let mut frames = 0;
    while target.advance_overscroll(Duration::from_millis(16)) {
        frames += 1;
        assert!(frames < 200);
    }
    assert!(!target.has_overscroll());
}

#[test]
fn a_scroll_viewer_around_that_can_scroll_takes_the_pull_when_scrolling_chains() {
    let _scope = test_scope();
    let inner = ScrollContentPresenter::new();
    inner.set_can_vertically_scroll(true);
    inner.set_height(100.0);
    inner.set_content(Some(Control::boxed(&border(100.0, 300.0))));
    let outer = ScrollContentPresenter::new();
    outer.set_can_vertically_scroll(true);
    outer.set_width(100.0);
    outer.set_height(200.0);
    let stack = crate::StackPanel::new();
    stack.children().add(border(100.0, 300.0));
    stack.children().add(inner.clone());
    outer.set_content(Some(Control::boxed(&stack)));
    ScrollViewer::set_overscroll_effect_on(&outer, OverscrollEffect::RubberBand);
    let root = TestRoot::with_child(outer.clone());
    root.layout_manager().execute_initial_layout_pass();
    outer.set_offset(Vector::new(0.0, 100.0));
    outer.update_layout();
    assert_eq!(inner.overscroll_effect(), OverscrollEffect::RubberBand, "inherited");

    // The inner one is at its top; the outer one can still scroll up: the pull goes to it.
    let e = drag(&inner, 1, Vector::new(0.0, -20.0));
    assert!(!inner.has_overscroll());
    assert!(e.handled(), "the outer presenter scrolled");
    assert_eq!(outer.offset(), Vector::new(0.0, 80.0));

    // Without chaining the inner one overscrolls itself.
    ScrollViewer::set_is_scroll_chaining_enabled_on(&inner, false);
    let e = drag(&inner, 2, Vector::new(0.0, -20.0));
    assert!(e.handled());
    assert!(inner.has_overscroll());
}

#[test]
fn a_touch_drag_at_the_edge_starts_a_gesture_only_with_an_edge_effect() {
    use crate::text_box_tests_input::TouchTestHelper;
    use ferroui_base::input::gesture_recognizers::ScrollGestureRecognizer;

    for effect in [OverscrollEffect::None, OverscrollEffect::RubberBand] {
        let _scope = test_scope();
        let (target, content, _root) = presenter();
        ScrollViewer::set_overscroll_effect_on(&target, effect);
        let recognizer = ScrollGestureRecognizer::new();
        recognizer.set_can_vertically_scroll(true);
        recognizer.set_offset(Some(Vector::default()));
        recognizer.set_viewport(Some(target.viewport()));
        recognizer.set_extent(Some(target.extent()));
        recognizer.set_scroll_start_distance(5);
        target.gesture_recognizers().add(&recognizer);

        // A drag down at the top.
        let touch = TouchTestHelper::new();
        touch.down(&target, Point::new(50.0, 10.0));
        for y in [20.0, 30.0, 40.0] {
            touch.move_(&target, Point::new(50.0, y));
        }
        if effect == OverscrollEffect::None {
            assert!(!target.has_overscroll());
            assert_eq!(content.manipulation_transform(), None);
        } else {
            // 30 pixels less the start distance.
            assert_eq!(axis_y(&target).unwrap().pull, 25.0);
            assert!(content.manipulation_transform().is_some());
        }
        touch.up(&target, Point::new(50.0, 40.0));
    }
}

#[test]
fn the_glow_needs_no_transform_of_the_content() {
    let _scope = test_scope();
    let (target, content, _root) = presenter();
    ScrollViewer::set_overscroll_effect_on(&target, OverscrollEffect::Glow);
    drag(&target, 1, Vector::new(0.0, -40.0));
    assert!(target.has_overscroll());
    assert_eq!(content.manipulation_transform(), None);
    target.raise_event(&ScrollGestureEndedEventArgs::new(1));
    while target.advance_overscroll(Duration::from_millis(16)) {}
    assert!(!target.has_overscroll());
}

#[test]
fn the_physics_of_the_flings_follows_the_attached_property() {
    let _scope = test_scope();
    let (target, _content, _root) = presenter();
    // `Platform`: the physics of the target system (the standard inertia is no physics object).
    assert_eq!(target.fling_physics().is_some(), PlatformScrolling::TARGET.physics != ScrollPhysicsKind::Standard);
    ScrollViewer::set_scroll_physics_on(&target, ScrollPhysicsKind::Standard);
    assert!(target.fling_physics().is_none());
    ScrollViewer::set_scroll_physics_on(&target, ScrollPhysicsKind::Android);
    let physics = target.fling_physics().unwrap();
    assert!((physics.fling_distance(4000.0) - 2156.952).abs() < 1e-2);
}

/// A wheel event of a trackpad gesture on `target`: `pixels` is the platform delta (a positive
/// vertical delta moves the content down), sent as wheel units of 50 pixels.
fn trackpad(
    target: &ScrollContentPresenter,
    root: &TestRoot,
    gesture: Option<(i32, PointerWheelPhase, f64)>,
    pixels: f64,
) -> PointerWheelEventArgs {
    let pointer: Rc<dyn IPointer> = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
    let e = PointerWheelEventArgs::new(
        target.to_ref(),
        pointer,
        root,
        Point::new(50.0, 50.0),
        0,
        PointerPointProperties::new(RawInputModifiers::NONE, PointerUpdateKind::Other),
        KeyModifiers::NONE,
        Vector::new(0.0, pixels / 50.0),
    );
    let e = match gesture {
        Some((id, phase, velocity)) => e.with_gesture(PointerWheelGesture { id, phase, velocity: Vector::new(0.0, velocity) }),
        None => e,
    };
    target.raise_event(&e);
    e
}

#[test]
fn a_trackpad_contact_rubber_bands_past_the_edge_and_its_end_releases_it() {
    let _scope = test_scope();
    let (target, content, root) = presenter();
    ScrollViewer::set_overscroll_effect_on(&target, OverscrollEffect::RubberBand);
    ScrollViewer::set_scroll_physics_on(&target, ScrollPhysicsKind::Apple);

    // The fingers move down at the top: the content is pulled past the edge.
    let e = trackpad(&target, &root, Some((7, PointerWheelPhase::Began, 0.0)), 50.0);
    assert!(e.handled());
    let shown = rubber_band_distance(50.0, 100.0);
    let axis = axis_y(&target).unwrap();
    assert_eq!((axis.edge, axis.pull, axis.motion.distance), (-1.0, 50.0, shown));
    assert_eq!(content.manipulation_transform(), Some(Matrix::create_translation(0.0, shown)));
    assert_eq!(target.offset(), Vector::default());

    // Back up by 30: the pull goes to 20 and the offset stays.
    trackpad(&target, &root, Some((7, PointerWheelPhase::Changed, 0.0)), -30.0);
    assert_eq!(axis_y(&target).unwrap().pull, 20.0);
    assert_eq!(target.offset(), Vector::default());

    // The fingers lift (the mouse device raises `ScrollGestureEnded` for the end): it returns.
    target.raise_event(&ScrollGestureEndedEventArgs::new(7));
    let mut frames = 0;
    while target.advance_overscroll(Duration::from_millis(16)) {
        frames += 1;
        assert!(frames < 200);
    }
    assert!(!target.has_overscroll());
    assert_eq!(content.manipulation_transform(), None);
}

#[test]
fn the_momentum_of_a_trackpad_is_absorbed_in_the_frame_that_reaches_the_edge() {
    let _scope = test_scope();
    let (target, _content, root) = presenter();
    ScrollViewer::set_overscroll_effect_on(&target, OverscrollEffect::RubberBand);
    ScrollViewer::set_scroll_physics_on(&target, ScrollPhysicsKind::Apple);
    // Scrolled to 20 above the end (offset 180 of 200).
    trackpad(&target, &root, None, -180.0);
    assert_eq!(target.offset(), Vector::new(0.0, 180.0));

    // The momentum scrolls up the content by 40: 20 reach the end, the rest is absorbed.
    let e = trackpad(&target, &root, Some((8, PointerWheelPhase::MomentumChanged, -2400.0)), -40.0);
    assert!(e.handled());
    assert_eq!(target.offset(), Vector::new(0.0, 200.0));
    let axis = axis_y(&target).expect("absorbed");
    assert_eq!(axis.edge, 1.0);
    assert!(axis.motion.velocity > 0.0, "{:?}", axis.motion);
    while target.advance_overscroll(Duration::from_millis(16)) {}
    assert!(!target.has_overscroll());

    // More momentum against the edge it already reached is not absorbed again.
    trackpad(&target, &root, Some((8, PointerWheelPhase::MomentumChanged, -600.0)), -10.0);
    assert!(!target.has_overscroll());
}

#[test]
fn a_mouse_wheel_and_a_trackpad_without_an_edge_effect_stop_at_the_edge() {
    let _scope = test_scope();
    // The scrolling of the desktop systems on any host (macOS would rubber-band).
    let _standard = PlatformScrolling::enter_scope(PlatformScrolling::STANDARD);
    let (target, content, root) = presenter();
    trackpad(&target, &root, Some((9, PointerWheelPhase::Began, 0.0)), 50.0);
    assert!(!target.has_overscroll(), "no edge effect: as before");

    ScrollViewer::set_overscroll_effect_on(&target, OverscrollEffect::RubberBand);
    trackpad(&target, &root, None, 50.0);
    assert!(!target.has_overscroll(), "a mouse wheel does not rubber-band");
    assert_eq!(content.manipulation_transform(), None);
    assert_eq!(target.offset(), Vector::default());
}
