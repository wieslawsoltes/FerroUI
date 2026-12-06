//! Transformed gesture units, cancellation and synchronous callback reentrancy.
use super::*;
use crate::media::immutable::ImmutableTransform;

fn transform(target: &TestControl, matrix: Matrix) {
    target.set_render_transform_origin(RelativePoint::TOP_LEFT);
    target.set_render_transform(Some(Rc::new(ImmutableTransform::new(matrix))));
}

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-8,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn swipe_and_scroll_use_the_targets_rotated_scaled_axes_and_units() {
    for matrix in [
        Matrix::IDENTITY,
        Matrix::create_rotation(std::f64::consts::FRAC_PI_2),
        Matrix::create_rotation(-std::f64::consts::FRAC_PI_2),
        Matrix::create_rotation(std::f64::consts::PI),
        Matrix::create_scale(2.0, 3.0) * Matrix::create_rotation(std::f64::consts::FRAC_PI_2),
    ] {
        let recognizer = swipe_recognizer(true, 1.0, false);
        let (border, root) = recognizer_target(&recognizer);
        transform(&border, matrix);
        let updates = Rc::new(RefCell::new(Vec::new()));
        let recorded = updates.clone();
        root.root
            .swipe_gesture(move |_, e| recorded.borrow_mut().push((e.delta(), e.velocity())));
        let touch = TouchTestHelper::new();
        touch.down(&border, Point::new(80.0, 50.0).transform(matrix));
        touch.move_to(&border, Point::new(60.0, 50.0).transform(matrix));
        touch.move_to(&border, Point::new(50.0, 50.0).transform(matrix));
        assert!(touch.pointer.captured_gesture_recognizer().is_some());
        let samples = updates.borrow();
        assert_eq!(samples.len(), 2);
        near(samples[0].0.x, 19.0);
        near(samples[0].0.y, 0.0);
        near(samples[1].0.x, 10.0);
        near(samples[1].1.x, 5000.0);
        drop(samples);
        touch.up(&border, Point::new(50.0, 50.0).transform(matrix));

        let recognizer = ScrollGestureRecognizer::new();
        recognizer.set_can_vertically_scroll(true);
        recognizer.set_scroll_start_distance(1);
        let (border, root) = recognizer_target(&recognizer);
        transform(&border, matrix);
        let deltas = Rc::new(RefCell::new(Vec::new()));
        let recorded = deltas.clone();
        root.root.scroll_gesture(move |_, e| {
            recorded.borrow_mut().push(e.delta());
            e.set_handled(true);
        });
        let touch = TouchTestHelper::new();
        touch.down(&border, Point::new(50.0, 80.0).transform(matrix));
        touch.move_to(&border, Point::new(50.0, 60.0).transform(matrix));
        touch.move_to(&border, Point::new(50.0, 50.0).transform(matrix));
        assert!(touch.pointer.captured_gesture_recognizer().is_some());
        let samples = deltas.borrow();
        assert_eq!(samples.len(), 2);
        near(samples[0].y, 19.0);
        near(samples[1].y, 10.0);
        drop(samples);
        touch.up(&border, Point::new(50.0, 50.0).transform(matrix));
    }
}

#[test]
fn moving_the_gesture_target_does_not_feed_back_into_its_delta() {
    let recognizer = swipe_recognizer(true, 1.0, false);
    let (border, root) = recognizer_target(&recognizer);
    let deltas = Rc::new(RefCell::new(Vec::new()));
    let recorded = deltas.clone();
    root.root
        .swipe_gesture(move |_, e| recorded.borrow_mut().push(e.delta()));
    let touch = TouchTestHelper::new();
    touch.down(&border, Point::new(80.0, 50.0));
    touch.move_to(&border, Point::new(60.0, 50.0));
    transform(&border, Matrix::create_translation(100.0, 0.0));
    touch.move_to(&border, Point::new(50.0, 50.0));
    assert_eq!(
        *deltas.borrow(),
        [Vector::new(19.0, 0.0), Vector::new(10.0, 0.0)]
    );
    touch.up(&border, Point::new(50.0, 50.0));
}

#[test]
fn cancel_inside_scroll_callback_cannot_recapture_the_contact() {
    let recognizer = ScrollGestureRecognizer::new();
    recognizer.set_can_vertically_scroll(true);
    recognizer.set_scroll_start_distance(1);
    let (border, root) = recognizer_target(&recognizer);
    let ended = Rc::new(Cell::new(0));
    let count = ended.clone();
    root.root
        .scroll_gesture_ended(move |_, _| count.set(count.get() + 1));
    let weak = recognizer.downgrade();
    root.root.scroll_gesture(move |_, e| {
        e.set_handled(true);
        assert!(weak.upgrade().unwrap().cancel());
    });
    let touch = TouchTestHelper::new();
    touch.down(&border, Point::new(50.0, 80.0));
    touch.move_to(&border, Point::new(50.0, 50.0));
    assert!(!recognizer.is_active());
    assert!(touch.pointer.captured_gesture_recognizer().is_none());
    touch.move_to(&border, Point::new(50.0, 30.0));
    touch.up(&border, Point::new(50.0, 30.0));
    assert!(!recognizer.cancel());
    assert_eq!(ended.get(), 1);
}

#[test]
fn cancel_inside_inertia_starting_retires_all_queued_motion() {
    let _scope = crate::threading::Dispatcher::unit_test_scope();
    let dispatcher = crate::threading::Dispatcher::current_dispatcher();
    let recognizer = ScrollGestureRecognizer::new();
    recognizer.set_can_vertically_scroll(true);
    recognizer.set_scroll_start_distance(1);
    recognizer.set_is_scroll_inertia_enabled(true);
    let (border, root) = recognizer_target(&recognizer);
    let moves = Rc::new(Cell::new(0));
    let count = moves.clone();
    root.root.scroll_gesture(move |_, e| {
        count.set(count.get() + 1);
        e.set_handled(true);
    });
    let weak = recognizer.downgrade();
    root.root
        .scroll_gesture_inertia_starting(move |_, _| assert!(weak.upgrade().unwrap().cancel()));
    let ended = Rc::new(Cell::new(0));
    let count = ended.clone();
    root.root
        .scroll_gesture_ended(move |_, _| count.set(count.get() + 1));
    let touch = TouchTestHelper::new();
    touch.down(&border, Point::new(50.0, 90.0));
    for y in [80.0, 70.0, 60.0, 50.0] {
        touch.move_to(&border, Point::new(50.0, y));
    }
    touch.up(&border, Point::new(50.0, 50.0));
    let before = moves.get();
    dispatcher.run_jobs(None);
    assert_eq!(moves.get(), before);
    assert_eq!(ended.get(), 1);
    assert!(!recognizer.is_active());
    assert!(
        !crate::media::MediaContext::instance()
            .media_context_clock()
            .has_subscriptions()
    );
}

#[test]
fn cancel_released_inertia_preserves_a_new_gesture_started_by_its_end_handler() {
    let _scope = crate::threading::Dispatcher::unit_test_scope();
    let dispatcher = crate::threading::Dispatcher::current_dispatcher();
    let recognizer = ScrollGestureRecognizer::new();
    recognizer.set_can_vertically_scroll(true);
    recognizer.set_scroll_start_distance(1);
    recognizer.set_is_scroll_inertia_enabled(true);
    let (border, root) = recognizer_target(&recognizer);
    let updates = Rc::new(RefCell::new(Vec::new()));
    let recorded = updates.clone();
    root.root.scroll_gesture(move |_, e| {
        recorded.borrow_mut().push((e.id(), e.delta()));
        e.set_handled(true);
    });
    let ended = Rc::new(Cell::new(0));
    let count = ended.clone();
    let second = Rc::new(TouchTestHelper::new());
    let restart = second.clone();
    let target = border.clone();
    root.root.scroll_gesture_ended(move |_, _| {
        count.set(count.get() + 1);
        if count.get() == 1 {
            restart.down(&target, Point::new(50.0, 90.0));
            restart.move_to(&target, Point::new(50.0, 70.0));
        }
    });
    let touch = TouchTestHelper::new();
    touch.down(&border, Point::new(50.0, 90.0));
    for y in [80.0, 70.0, 60.0, 50.0] {
        touch.move_to(&border, Point::new(50.0, y));
    }
    touch.up(&border, Point::new(50.0, 50.0));
    assert!(recognizer.is_active(), "released inertia is still running");
    assert!(recognizer.cancel());
    assert!(
        recognizer.is_active(),
        "the ended handler started a fresh held gesture"
    );
    let count_before = updates.borrow().len();
    dispatcher.run_jobs(None);
    assert_eq!(
        updates.borrow().len(),
        count_before,
        "the canceled inertia cannot drive the new gesture"
    );
    second.move_to(&border, Point::new(50.0, 60.0));
    let samples = updates.borrow();
    assert_ne!(samples.first().unwrap().0, samples.last().unwrap().0);
    near(samples.last().unwrap().1.y, 10.0);
    drop(samples);
    assert!(recognizer.cancel());
    assert!(!recognizer.is_active());
    assert!(second.pointer.captured_gesture_recognizer().is_none());
    assert_eq!(ended.get(), 2);
    dispatcher.run_jobs(None);
    assert!(
        !crate::media::MediaContext::instance()
            .media_context_clock()
            .has_subscriptions()
    );
}
