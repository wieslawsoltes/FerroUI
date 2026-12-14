use crate::mouse_test_helper::MouseTestHelper;
use crate::primitives::{Thumb, Track};
use crate::test_support::{test_scope, TestRoot};
use crate::Button;
use ferroui_base::input::{IPointer, InputElement, MouseButton, PointerPressedEventArgs};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::Orientation;
use ferroui_base::{Point, Rect, Ref, Size, StyledElement, Vector};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[test]
fn measure_should_return_thumb_desired_width_in_vertical_orientation() {
    let _scope = test_scope();
    let thumb = Thumb::new();
    thumb.set_width(12.0);

    let target = Track::new();
    target.set_thumb(thumb);
    target.set_orientation(Orientation::Vertical);

    target.measure(Size::new(100.0, 100.0));

    assert_eq!(Size::new(12.0, 0.0), target.desired_size());
}

#[test]
fn measure_should_return_thumb_desired_height_in_horizontal_orientation() {
    let _scope = test_scope();
    let thumb = Thumb::new();
    thumb.set_height(12.0);

    let target = Track::new();
    target.set_thumb(thumb);
    target.set_orientation(Orientation::Horizontal);

    target.measure(Size::new(100.0, 100.0));

    assert_eq!(Size::new(0.0, 12.0), target.desired_size());
}

#[test]
fn should_arrange_thumb_in_horizontal_orientation() {
    let _scope = test_scope();
    let thumb = Thumb::new();
    thumb.set_height(12.0);

    let target = Track::new();
    target.set_thumb(thumb.clone());
    target.set_orientation(Orientation::Horizontal);
    target.set_minimum(100.0);
    target.set_maximum(200.0);
    target.set_height(12.0);
    target.set_range_value(150.0);
    target.set_viewport_size(50.0);

    target.measure(Size::new(100.0, 100.0));
    target.arrange(Rect::new(0.0, 0.0, 100.0, 100.0));

    assert_eq!(Rect::new(33.0, 0.0, 34.0, 12.0), thumb.bounds());
}

#[test]
fn should_arrange_thumb_in_vertical_orientation() {
    let _scope = test_scope();
    let thumb = Thumb::new();
    thumb.set_width(12.0);

    let target = Track::new();
    target.set_thumb(thumb.clone());
    target.set_orientation(Orientation::Vertical);
    target.set_minimum(100.0);
    target.set_maximum(200.0);
    target.set_range_value(150.0);
    target.set_viewport_size(50.0);
    target.set_width(12.0);

    target.measure(Size::new(100.0, 100.0));
    target.arrange(Rect::new(0.0, 0.0, 100.0, 100.0));

    assert_eq!(Rect::new(0.0, 33.0, 12.0, 34.0), thumb.bounds());
}

#[test]
fn thumb_should_have_zero_width_when_minimum_equals_maximum() {
    let _scope = test_scope();
    let thumb = Thumb::new();
    thumb.set_height(12.0);

    let target = Track::new();
    target.set_height(12.0);
    target.set_thumb(thumb.clone());
    target.set_orientation(Orientation::Horizontal);
    target.set_minimum(100.0);
    target.set_maximum(100.0);

    target.measure(Size::new(100.0, 100.0));
    target.arrange(Rect::new(0.0, 0.0, 100.0, 100.0));

    assert_eq!(Rect::new(0.0, 0.0, 0.0, 12.0), thumb.bounds());
}

#[test]
fn thumb_should_be_logical_child() {
    let _scope = test_scope();
    let thumb = Thumb::new();
    thumb.set_height(12.0);

    let target = Track::new();
    target.set_height(12.0);
    target.set_thumb(thumb.clone());
    target.set_orientation(Orientation::Horizontal);
    target.set_minimum(100.0);
    target.set_maximum(100.0);

    assert_eq!(thumb.parent().unwrap(), target);
    let expected: Vec<Ref<StyledElement>> = vec![thumb.clone().upcast()];
    assert_eq!(StyledElement::logical_children(&target).to_vec(), expected);
}

#[test]
fn should_not_pass_invalid_arrange_rect() {
    let _scope = test_scope();
    let thumb = Thumb::new();
    thumb.set_width(100.873106060606);
    let increase_button = Button::new();
    increase_button.set_width(10.0);
    let decrease_button = Button::new();
    decrease_button.set_width(10.0);

    let target = Track::new();
    target.set_height(12.0);
    target.set_thumb(thumb);
    target.set_increase_button(increase_button);
    target.set_decrease_button(decrease_button);
    target.set_orientation(Orientation::Horizontal);
    target.set_minimum(0.0);
    target.set_maximum(287.0);
    target.set_range_value(287.0);
    target.set_viewport_size(241.0);

    target.measure(Size::INFINITY);

    // An invalid rectangle was passed to arrange at this point in the
    // reference implementation.
    target.arrange(Rect::new(0.0, 0.0, 221.0, 12.0));
}

fn dragging_track(orientation: Orientation, reversed: bool) -> (Ref<TestRoot>, Ref<Track>, Ref<Thumb>) {
    let thumb = Thumb::new();
    let track = Track::new();
    track.set_thumb(thumb.clone());
    track.set_orientation(orientation);
    track.set_is_direction_reversed(reversed);
    track.set_minimum(0.0);
    track.set_maximum(900.0);
    track.set_viewport_size(100.0);
    track.set_range_value(300.0);

    // A 100px track and a 10px thumb give exactly 10 range units per pixel.
    let size = if orientation == Orientation::Horizontal { Size::new(100.0, 20.0) } else { Size::new(20.0, 100.0) };
    let root = TestRoot::with_child(track.clone());
    root.set_client_size(size);
    // ClientSize constrains measurement; TestRoot is arranged at its desired
    // size. An unthemed Thumb/Track has no desired size, so give this fixture
    // the same finite layout slot that a scrollbar's template provides.
    root.set_width(size.width);
    root.set_height(size.height);
    root.set_use_layout_rounding(false);
    root.execute_initial_layout_pass();

    assert_eq!(root.bounds().size(), size, "the fixture root must occupy its client area");
    assert_eq!(track.bounds().size(), size, "the Track must have a finite 100px scrolling axis");
    let thumb_size = if orientation == Orientation::Horizontal { Size::new(10.0, 20.0) } else { Size::new(20.0, 10.0) };
    assert_eq!(thumb.bounds().size(), thumb_size, "the native Track must arrange the proportional thumb");
    assert!(thumb.is_visible(), "an undersized Track hides its thumb and invalidates its drag density");
    (root, track, thumb)
}

fn increasing_drag(orientation: Orientation, reversed: bool, pixels: f64) -> Vector {
    let scale = if reversed { -1.0 } else { 1.0 };
    if orientation == Orientation::Horizontal {
        Vector::new(scale * pixels, 0.0)
    } else {
        Vector::new(0.0, -scale * pixels)
    }
}

fn assert_value(track: &Track, expected: f64) {
    assert!((track.value() - expected).abs() < 0.00001, "expected {expected}, got {}", track.value());
}

#[test]
fn thumb_drag_is_independent_of_arrange_frequency_and_direction() {
    let _scope = test_scope();
    for orientation in [Orientation::Horizontal, Orientation::Vertical] {
        for reversed in [false, true] {
            let (root, track, thumb) = dragging_track(orientation, reversed);
            let mouse = MouseTestHelper::new();
            let start = thumb.translate_point(Point::new(5.0, 5.0), &root).unwrap();
            let at = |pixels| start + increasing_drag(orientation, reversed, pixels);
            mouse.down_at(&thumb, MouseButton::Left, start, 1);
            assert!(thumb.classes().contains(":pressed"), "the routed press must reach Thumb");

            // Several input events may precede a render/layout frame. The
            // second event includes the first movement in Thumb coordinates.
            mouse.move_(&thumb, at(10.0));
            assert_value(&track, 400.0);
            mouse.move_(&thumb, at(20.0));
            assert_value(&track, 500.0);
            root.layout_manager().execute_layout_pass();

            // The same pointer position after arrange must not move again.
            mouse.move_(&thumb, at(20.0));
            assert_value(&track, 500.0);
            mouse.move_(&thumb, at(25.0));
            mouse.move_(&thumb, at(30.0));
            assert_value(&track, 600.0);
            root.layout_manager().execute_layout_pass();
            mouse.move_(&thumb, at(40.0));
            assert_value(&track, 700.0);

            // Release before the queued arrange, then start another drag at
            // the still-rendered thumb. Pending movement belongs to its drag.
            mouse.up_at(&thumb, MouseButton::Left, at(40.0));
            let restart = thumb.translate_point(Point::new(5.0, 5.0), &root).unwrap();
            mouse.down_at(&thumb, MouseButton::Left, restart, 1);
            let end = restart + increasing_drag(orientation, reversed, 5.0);
            mouse.move_(&thumb, end);
            assert_value(&track, 750.0);
            root.layout_manager().execute_layout_pass();
            mouse.move_(&thumb, end);
            assert_value(&track, 750.0);
            mouse.up_at(&thumb, MouseButton::Left, end);
            mouse.move_(&thumb, end + increasing_drag(orientation, reversed, 10.0));
            assert_value(&track, 750.0);
        }
    }
}

#[test]
fn thumb_drag_clamping_and_cross_axis_motion_preserve_the_anchor() {
    let _scope = test_scope();
    let (root, track, thumb) = dragging_track(Orientation::Vertical, true);
    let mouse = MouseTestHelper::new();
    let start = thumb.translate_point(Point::new(5.0, 5.0), &root).unwrap();
    let at = |x, y| start + Vector::new(x, y);
    mouse.down_at(&thumb, MouseButton::Left, start, 1);

    mouse.move_(&thumb, at(3.0, 0.0));
    // A layout caused by another property after a zero active-axis move
    // must not apply a NaN (0/0) drag adjustment to Thumb's reference point.
    track.invalidate_arrange();
    root.layout_manager().execute_layout_pass();
    mouse.move_(&thumb, at(3.0, 10.0));
    mouse.move_(&thumb, at(3.0, 20.0));
    assert_value(&track, 500.0);

    mouse.move_(&thumb, at(3.0, 80.0));
    assert_value(&track, 900.0);
    mouse.move_(&thumb, at(3.0, 70.0));
    assert_value(&track, 900.0);
    root.layout_manager().execute_layout_pass();
    mouse.move_(&thumb, at(3.0, 65.0));
    assert_value(&track, 900.0);
    mouse.move_(&thumb, at(3.0, 50.0));
    assert_value(&track, 800.0);
    mouse.up_at(&thumb, MouseButton::Left, at(3.0, 50.0));
}

#[test]
fn deferred_thumb_drag_survives_batched_moves_and_mode_changes() {
    let _scope = test_scope();
    let (root, track, thumb) = dragging_track(Orientation::Horizontal, false);
    let mouse = MouseTestHelper::new();
    let start = thumb.translate_point(Point::new(5.0, 5.0), &root).unwrap();
    let at = |pixels| start + Vector::new(pixels, 0.0);
    mouse.down_at(&thumb, MouseButton::Left, start, 1);

    mouse.move_(&thumb, at(10.0));
    track.set_defer_thumb_drag(true);
    mouse.move_(&thumb, at(20.0));
    mouse.move_(&thumb, at(30.0));
    assert_value(&track, 400.0);
    root.layout_manager().execute_layout_pass();
    mouse.move_(&thumb, at(40.0));
    assert_value(&track, 400.0);
    track.set_defer_thumb_drag(false);
    assert_value(&track, 700.0);
    mouse.move_(&thumb, at(45.0));
    assert_value(&track, 750.0);
    root.layout_manager().execute_layout_pass();

    track.set_defer_thumb_drag(true);
    mouse.move_(&thumb, at(50.0));
    mouse.move_(&thumb, at(55.0));
    assert_value(&track, 750.0);
    mouse.up_at(&thumb, MouseButton::Left, at(55.0));
    assert_value(&track, 850.0);
    root.layout_manager().execute_layout_pass();
    mouse.move_(&thumb, at(60.0));
    assert_value(&track, 850.0);
}

#[test]
fn capture_loss_completes_once_and_does_not_leak_pending_drag() {
    let _scope = test_scope();
    let (root, track, thumb) = dragging_track(Orientation::Vertical, true);
    let pointer: Rc<RefCell<Option<Rc<dyn IPointer>>>> = Rc::new(RefCell::new(None));
    let captured = pointer.clone();
    thumb.add_handler_with(
        InputElement::pointer_pressed_event(),
        move |_, event: &PointerPressedEventArgs| *captured.borrow_mut() = Some(event.pointer().clone()),
        RoutingStrategies::BUBBLE,
        true,
    );
    let completed = Rc::new(Cell::new(0));
    let count = completed.clone();
    thumb.drag_completed(move |_, _| count.set(count.get() + 1));
    let mouse = MouseTestHelper::new();
    let start = thumb.translate_point(Point::new(5.0, 5.0), &root).unwrap();
    mouse.down_at(&thumb, MouseButton::Left, start, 1);
    mouse.move_(&thumb, start + Vector::new(0.0, 10.0));
    mouse.move_(&thumb, start + Vector::new(0.0, 20.0));
    assert_value(&track, 500.0);

    pointer.borrow().as_ref().unwrap().capture(None);
    assert_eq!(completed.get(), 1);
    mouse.move_(&thumb, start + Vector::new(0.0, 30.0));
    mouse.up_at(&thumb, MouseButton::Left, start + Vector::new(0.0, 30.0));
    assert_eq!(completed.get(), 1);
    assert_value(&track, 500.0);

    let restart = thumb.translate_point(Point::new(5.0, 5.0), &root).unwrap();
    mouse.down_at(&thumb, MouseButton::Left, restart, 1);
    mouse.move_(&thumb, restart + Vector::new(0.0, 10.0));
    assert_value(&track, 600.0);
    root.layout_manager().execute_layout_pass();
    mouse.up_at(&thumb, MouseButton::Left, restart + Vector::new(0.0, 10.0));
    assert_eq!(completed.get(), 2);
}
