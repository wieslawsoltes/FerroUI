use super::velocity_tracker::VelocityTracker;
use super::{GestureRecognizer, GestureRecognizerImpl};
use crate::input::{
    IPointer, Pointer, PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs, PointerType,
    PlatformScrolling, ScrollGestureEndedEventArgs, ScrollGestureEventArgs, ScrollGestureInertiaStartingEventArgs,
    ScrollPhysics, StandardScrollPhysics,
};
use crate::media::MediaContext;
use crate::platform::IPlatformSettings;
use crate::threading::{Dispatcher, DispatcherPriority};
use crate::{
    ferro_class, ferro_impl_classes, ferro_property, instantiate, DirectProperty, DirectPropertyMetadata,
    FerroLocator, FerroObjectImpl, FerroProperty, LocatorExtensions, Matrix, Point, Ref, Size, StyledElementImpl,
    Vector,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

fn default_scroll_start_distance() -> i32 {
    let height = FerroLocator::current()
        .get_service::<dyn IPlatformSettings>()
        .map_or(10.0, |settings| settings.get_tap_size(PointerType::Touch).height);
    (height / 2.0) as i32
}

/// Recognizes the scroll gesture: a touch or pen drag, optionally followed
/// by inertia.
#[repr(C)]
pub struct ScrollGestureRecognizer {
    base: GestureRecognizer,
    can_horizontally_scroll: Cell<bool>,
    can_vertically_scroll: Cell<bool>,
    is_scroll_inertia_enabled: Cell<bool>,
    offset: Cell<Option<Vector>>,
    viewport: Cell<Option<Size>>,
    extent: Cell<Option<Size>>,
    scroll_start_distance: Cell<i32>,

    scrolling: Cell<bool>,
    tracked_root_point: Cell<Point>,
    /// The target's coordinate space when the contact starts. A scroll may
    /// translate its content without changing the axes/units of this gesture.
    root_to_target: Cell<Matrix>,
    tracking: RefCell<Option<Rc<dyn IPointer>>>,
    /// The clock of the inertia (upstream's `_stopWatch`): started when the
    /// pointer is released, present while the inertia runs.
    stop_watch: Cell<Option<Instant>>,
    gesture_id: Cell<i32>,
    pointer_pressed_point: Cell<Point>,
    velocity_tracker: RefCell<Option<VelocityTracker>>,

    /// Movement per second.
    inertia: Cell<Option<Vector>>,
    last_move_timestamp: Cell<Option<u64>>,
    last_time: Cell<Duration>,
    inertia_start_time: Cell<Duration>,
    current_inertia_gesture_id: Cell<i32>,
    delta: Cell<Point>,
    /// The physics set by the application ([`set_scroll_physics`](Self::set_scroll_physics)),
    /// before the one of the target (not upstream, #1840).
    scroll_physics: RefCell<Option<Rc<dyn ScrollPhysics>>>,
    /// The physics of the running inertia; `None`: the standard inertia.
    fling_physics: RefCell<Option<Rc<dyn ScrollPhysics>>>,
}

ferro_class!(ScrollGestureRecognizer: GestureRecognizer);
crate::ferro_class_info!(ScrollGestureRecognizer { new: ScrollGestureRecognizer::new });
ferro_impl_classes!(ScrollGestureRecognizer: FerroObjectImpl, StyledElementImpl);

#[crate::ferro_override]
impl GestureRecognizerImpl for ScrollGestureRecognizer {
    fn pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        let point = e.get_current_point(None);

        if matches!(e.pointer().type_(), PointerType::Touch | PointerType::Pen)
            && point.properties.is_left_button_pressed
        {
            this.end_gesture();
            let root_to_target = this
                .target()
                .and_then(|target| target.get_visual_root().and_then(|root| root.transform_to_visual(&target)))
                .unwrap_or(Matrix::IDENTITY);
            this.root_to_target.set(root_to_target);
            drop(this.tracking.replace(Some(e.pointer().clone())));
            this.inertia.set(None);
            this.gesture_id.set(ScrollGestureEventArgs::get_next_free_id());
            this.tracked_root_point.set(point.position.transform(root_to_target));
            this.pointer_pressed_point.set(point.position.transform(root_to_target));

            let mut tracker = VelocityTracker::new();
            tracker.add_position(Duration::from_millis(e.timestamp()), Vector::default());
            *this.velocity_tracker.borrow_mut() = Some(tracker);
        }
    }

    fn pointer_moved(this: &Self, e: &PointerEventArgs) {
        if !this.is_tracking(e.pointer()) {
            return;
        }

        let root_point = e.get_position(None).transform(this.root_to_target.get());
        let start_distance = this.scroll_start_distance() as f64;

        if !this.scrolling.get() {
            let tracked = this.tracked_root_point.get();
            let (offset, viewport, extent) = (this.offset(), this.viewport(), this.extent());

            // At the end of the scrollable range in the direction of the
            // drag: `offset + viewport - extent == 0`, when all are known.
            let at_end = |offset: Option<f64>, viewport: Option<f64>, extent: Option<f64>| match (offset, viewport, extent)
            {
                (Some(offset), Some(viewport), Some(extent)) => offset + viewport - extent == 0.0,
                _ => false,
            };

            if this.can_vertically_scroll() {
                let delta = tracked.y - root_point.y;

                if offset.map(|o| o.y) == Some(0.0) && delta < 0.0 && !this.can_overscroll() {
                    return;
                }

                if at_end(offset.map(|o| o.y), viewport.map(|v| v.height), extent.map(|x| x.height))
                    && delta > 0.0
                    && !this.can_overscroll()
                {
                    return;
                }

                if delta.abs() > start_distance {
                    this.scrolling.set(true);
                }
            }

            if this.can_horizontally_scroll() {
                let delta = tracked.x - root_point.x;

                if offset.map(|o| o.x) == Some(0.0) && delta < 0.0 && !this.can_overscroll() {
                    return;
                }

                if at_end(offset.map(|o| o.x), viewport.map(|v| v.width), extent.map(|x| x.width))
                    && delta > 0.0
                    && !this.can_overscroll()
                {
                    return;
                }

                if delta.abs() > start_distance {
                    this.scrolling.set(true);
                }
            }

            if this.scrolling.get() {
                // Correct the tracked point with the start distance, so
                // scrolling does not start with a skip of the start
                // distance.
                this.tracked_root_point.set(Point::new(
                    tracked.x - if tracked.x >= root_point.x { start_distance } else { -start_distance },
                    tracked.y - if tracked.y >= root_point.y { start_distance } else { -start_distance },
                ));
            }
        }

        if this.scrolling.get() {
            let vector = Vector::from(this.tracked_root_point.get() - root_point);

            let old_delta = this.delta.get();
            let pressed = this.pointer_pressed_point.get();
            let delta = Point::new(pressed.x - root_point.x, pressed.y - root_point.y);
            this.delta.set(delta);

            if old_delta == delta {
                return;
            }

            if let Some(tracker) = this.velocity_tracker.borrow_mut().as_mut() {
                tracker.add_position(Duration::from_millis(e.timestamp()), Vector::new(delta.x, delta.y));
            }

            this.last_move_timestamp.set(Some(e.timestamp()));

            let id = this.gesture_id.get();
            let scroll_event_args = ScrollGestureEventArgs::new(id, vector);
            if let Some(target) = this.target() {
                target.raise_event(&scroll_event_args);
            }
            e.set_handled(scroll_event_args.handled());

            if this.gesture_id.get() != id || !this.scrolling.get() || !this.is_tracking(e.pointer()) {
                return;
            }
            this.tracked_root_point.set(root_point);

            if e.handled() {
                this.capture(e.pointer());
            }
        }
    }

    fn pointer_capture_lost(this: &Self, pointer: &Rc<dyn IPointer>) {
        if this.is_tracking(pointer) {
            this.end_gesture();
        }
    }

    fn pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        if !(this.is_tracking(e.pointer()) && this.scrolling.get()) {
            return;
        }

        // The range of the system's flings (#1841), asked once per release.
        let fling_range = PlatformScrolling::current()
            .fling_velocity_range
            .filter(|(minimum, maximum)| *minimum >= 0.0 && maximum >= minimum);
        let inertia = this
            .velocity_tracker
            .borrow()
            .as_ref()
            .map_or(Vector::default(), |tracker| {
                let now = Duration::from_millis(e.timestamp());
                let velocity = match fling_range {
                    Some((minimum, maximum)) => tracker.get_velocity(now).clamp_magnitude(minimum, maximum),
                    None => tracker.get_fling_velocity(now),
                };
                velocity.pixels_per_second
            });
        this.inertia.set(Some(inertia));

        e.set_handled(true);

        let last_move = this.last_move_timestamp.get();
        let too_late = last_move.is_some_and(|last| e.timestamp().wrapping_sub(last) > 200);

        if inertia == Vector::default()
            || e.timestamp() == 0
            || last_move == Some(0)
            || too_late
            || !this.is_scroll_inertia_enabled()
        {
            this.end_gesture();
        } else {
            drop(this.tracking.replace(None));
            // The first frame of the inertia scrolls by the time since the
            // release, as upstream: an inertia clock that started with the
            // first frame made that frame scroll by nothing, and a scroll
            // content presenter that chains scrolling (its default) leaves
            // such an event unhandled, which ended the gesture at once.
            let stop_watch = Instant::now();
            this.stop_watch.set(Some(stop_watch));
            this.last_time.set(stop_watch.elapsed());
            this.inertia_start_time.set(this.last_time.get());
            let id = this.gesture_id.get();
            this.current_inertia_gesture_id.set(id);
            // The physics of this fling: the application's, else the target's (once per fling).
            let physics = this.scroll_physics.borrow().clone().or_else(|| {
                this.target().and_then(|target| target.as_scrollable().and_then(|scrollable| scrollable.scroll_physics()))
            });
            *this.fling_physics.borrow_mut() = physics;

            if let Some(target) = this.target() {
                target.raise_event(&ScrollGestureInertiaStartingEventArgs::new(id, inertia));
            }

            if this.gesture_id.get() == id && this.scrolling.get() && this.stop_watch.get().is_some() {
                this.request_animation_frame();
            }
        }
    }
}

impl ScrollGestureRecognizer {
    /// Pixels per second speed that is considered to be the stop of
    /// inertial scroll.
    pub const INERTIAL_SCROLL_SPEED_END: f64 = StandardScrollPhysics::INERTIAL_SCROLL_SPEED_END;

    /// The resistance applied to inertial scrolling.
    pub const INERTIAL_RESISTANCE: f64 = StandardScrollPhysics::INERTIAL_RESISTANCE;

    /// The physics of the flings of this recognizer, set by the application (not upstream,
    /// #1840). `None`, the default, takes the physics of the target
    /// ([`IScrollable::scroll_physics`](crate::input::IScrollable::scroll_physics): a scroll
    /// viewer's `ScrollViewer.ScrollPhysics`), and the standard inertia without one.
    pub fn scroll_physics(&self) -> Option<Rc<dyn ScrollPhysics>> {
        self.scroll_physics.borrow().clone()
    }

    /// Sets [`scroll_physics`](Self::scroll_physics); applies from the next fling.
    pub fn set_scroll_physics(&self, value: Option<Rc<dyn ScrollPhysics>>) {
        *self.scroll_physics.borrow_mut() = value;
    }

    /// Whether the target shows an overscroll for a drag that pulls past its edge, which then
    /// starts the gesture (not upstream, #1840). Asked only for a drag at an edge.
    fn can_overscroll(&self) -> bool {
        self.target().is_some_and(|target| target.as_scrollable().is_some_and(|scrollable| scrollable.can_overscroll()))
    }
}

crate::ferro_properties! { impl ScrollGestureRecognizer {
    ferro_property!(
        /// Defines the `CanHorizontallyScroll` property.
        pub fn can_horizontally_scroll_property() -> DirectProperty<ScrollGestureRecognizer, bool> {
            FerroProperty::register_direct::<ScrollGestureRecognizer, _>(
                "CanHorizontallyScroll",
                |o| o.can_horizontally_scroll(),
                Some(|o, v| o.set_can_horizontally_scroll(v)),
                false,
            )
        }
    );

    ferro_property!(
        /// Defines the `CanVerticallyScroll` property.
        pub fn can_vertically_scroll_property() -> DirectProperty<ScrollGestureRecognizer, bool> {
            FerroProperty::register_direct::<ScrollGestureRecognizer, _>(
                "CanVerticallyScroll",
                |o| o.can_vertically_scroll(),
                Some(|o, v| o.set_can_vertically_scroll(v)),
                false,
            )
        }
    );

    ferro_property!(
        /// Defines the `IsScrollInertiaEnabled` property.
        pub fn is_scroll_inertia_enabled_property() -> DirectProperty<ScrollGestureRecognizer, bool> {
            FerroProperty::register_direct::<ScrollGestureRecognizer, _>(
                "IsScrollInertiaEnabled",
                |o| o.is_scroll_inertia_enabled(),
                Some(|o, v| o.set_is_scroll_inertia_enabled(v)),
                false,
            )
        }
    );

    ferro_property!(
        /// Defines the `ScrollStartDistance` property.
        pub fn scroll_start_distance_property() -> DirectProperty<ScrollGestureRecognizer, i32> {
            FerroProperty::register_direct_with::<ScrollGestureRecognizer, _>(
                "ScrollStartDistance",
                |o| o.scroll_start_distance(),
                Some(|o, v| o.set_scroll_start_distance(v)),
                DirectPropertyMetadata::new(Some(default_scroll_start_distance())),
            )
        }
    );

    ferro_property!(
        /// Defines the `Offset` property.
        pub fn offset_property() -> DirectProperty<ScrollGestureRecognizer, Option<Vector>> {
            FerroProperty::register_direct::<ScrollGestureRecognizer, _>(
                "Offset",
                |o| o.offset(),
                Some(|o, v| o.set_offset(v)),
                None,
            )
        }
    );

    ferro_property!(
        /// Defines the `Extent` property.
        pub fn extent_property() -> DirectProperty<ScrollGestureRecognizer, Option<Size>> {
            FerroProperty::register_direct::<ScrollGestureRecognizer, _>(
                "Extent",
                |o| o.extent(),
                Some(|o, v| o.set_extent(v)),
                None,
            )
        }
    );

    ferro_property!(
        /// Defines the `Viewport` property.
        pub fn viewport_property() -> DirectProperty<ScrollGestureRecognizer, Option<Size>> {
            FerroProperty::register_direct::<ScrollGestureRecognizer, _>(
                "Viewport",
                |o| o.viewport(),
                Some(|o, v| o.set_viewport(v)),
                None,
            )
        }
    );
} }

impl ScrollGestureRecognizer {
    pub fn new() -> Ref<Self> {
        instantiate!(Self {
            base: GestureRecognizer::construct(),
            can_horizontally_scroll: Cell::new(false),
            can_vertically_scroll: Cell::new(false),
            is_scroll_inertia_enabled: Cell::new(false),
            offset: Cell::new(None),
            viewport: Cell::new(None),
            extent: Cell::new(None),
            scroll_start_distance: Cell::new(default_scroll_start_distance()),
            scrolling: Cell::new(false),
            tracked_root_point: Cell::new(Point::default()),
            root_to_target: Cell::new(Matrix::IDENTITY),
            tracking: RefCell::new(None),
            stop_watch: Cell::new(None),
            gesture_id: Cell::new(0),
            pointer_pressed_point: Cell::new(Point::default()),
            velocity_tracker: RefCell::new(None),
            inertia: Cell::new(None),
            last_move_timestamp: Cell::new(None),
            last_time: Cell::new(Duration::ZERO),
            inertia_start_time: Cell::new(Duration::ZERO),
            current_inertia_gesture_id: Cell::new(0),
            delta: Cell::new(Point::default()),
            scroll_physics: RefCell::new(None),
            fling_physics: RefCell::new(None),
        })
    }

    /// Whether the content can be scrolled horizontally.
    pub fn can_horizontally_scroll(&self) -> bool {
        self.can_horizontally_scroll.get()
    }

    pub fn set_can_horizontally_scroll(&self, value: bool) {
        self.set_and_raise_cell(Self::can_horizontally_scroll_property(), &self.can_horizontally_scroll, value);
    }

    /// Whether the content can be scrolled vertically.
    pub fn can_vertically_scroll(&self) -> bool {
        self.can_vertically_scroll.get()
    }

    pub fn set_can_vertically_scroll(&self, value: bool) {
        self.set_and_raise_cell(Self::can_vertically_scroll_property(), &self.can_vertically_scroll, value);
    }

    /// Whether scroll inertia is enabled.
    pub fn is_scroll_inertia_enabled(&self) -> bool {
        self.is_scroll_inertia_enabled.get()
    }

    pub fn set_is_scroll_inertia_enabled(&self, value: bool) {
        self.set_and_raise_cell(Self::is_scroll_inertia_enabled_property(), &self.is_scroll_inertia_enabled, value);
    }

    /// The minimum distance the pointer must move before scrolling starts.
    pub fn scroll_start_distance(&self) -> i32 {
        self.scroll_start_distance.get()
    }

    pub fn set_scroll_start_distance(&self, value: i32) {
        self.set_and_raise_cell(Self::scroll_start_distance_property(), &self.scroll_start_distance, value);
    }

    /// The extent of the scrollable content, if known.
    pub fn extent(&self) -> Option<Size> {
        self.extent.get()
    }

    pub fn set_extent(&self, value: Option<Size>) {
        self.set_and_raise_cell(Self::extent_property(), &self.extent, value);
    }

    /// The current scroll offset, if known.
    pub fn offset(&self) -> Option<Vector> {
        self.offset.get()
    }

    pub fn set_offset(&self, value: Option<Vector>) {
        self.set_and_raise_cell(Self::offset_property(), &self.offset, value);
    }

    /// The size of the viewport, if known.
    pub fn viewport(&self) -> Option<Size> {
        self.viewport.get()
    }

    pub fn set_viewport(&self, value: Option<Size>) {
        self.set_and_raise_cell(Self::viewport_property(), &self.viewport, value);
    }

    /// Whether a contact is being tracked or its scroll inertia is still active.
    pub fn is_active(&self) -> bool {
        self.tracking.borrow().is_some() || self.scrolling.get()
    }

    /// Cancels the current contact or released inertia and raises one ended
    /// event for an active scroll. No subsequent inertia frame is delivered.
    ///
    /// This releases only capture owned by this recognizer. A host changing its
    /// coordinate space can capture the canceled contact elsewhere to absorb
    /// its remaining pointer events. It does not change scroll configuration.
    pub fn cancel(&self) -> bool {
        let active = self.is_active();
        let pointer = self.tracking.borrow().clone();
        self.end_gesture();
        if let Some(pointer) = pointer {
            // End handlers can start another gesture. Do not release a new
            // sequence that reuses this pointer, or capture taken by a handler.
            let retracked = self.is_tracking(&pointer);
            let own_capture = pointer
                .as_any()
                .downcast_ref::<Pointer>()
                .and_then(Pointer::captured_gesture_recognizer)
                .is_some_and(|captured| Ref::ptr_eq(&captured, &self.to_ref().upcast::<GestureRecognizer>()));
            if !retracked && own_capture {
                pointer.capture(None);
            }
        }
        active
    }

    fn is_tracking(&self, pointer: &Rc<dyn IPointer>) -> bool {
        self.tracking.borrow().as_ref().is_some_and(|t| std::ptr::addr_eq(Rc::as_ptr(t), Rc::as_ptr(pointer)))
    }

    fn end_gesture(&self) {
        drop(self.tracking.replace(None));
        let was_scrolling = self.scrolling.replace(false);
        let id = self.gesture_id.replace(0);
        self.stop_watch.set(None);
        self.inertia.set(None);
        self.current_inertia_gesture_id.set(0);
        self.delta.set(Point::default());
        drop(self.velocity_tracker.replace(None));
        drop(self.fling_physics.replace(None));
        self.last_move_timestamp.set(None);
        // Retire all old state before callbacks: an ended handler can press
        // again without its new id/velocity being cleared on return.
        if was_scrolling {
            if let Some(target) = self.target() {
                target.raise_event(&ScrollGestureEndedEventArgs::new(id));
            }
        }
    }

    fn request_animation_frame(&self) {
        // The animation frames of the top level are not available in the
        // base library, so the global media context is used.
        let weak = self.to_ref().downgrade();
        let id = self.current_inertia_gesture_id.get();
        MediaContext::instance().request_animation_frame(move |_| {
            if let Some(this) = weak.upgrade() {
                if this.current_inertia_gesture_id.get() == id {
                    this.on_animation_requested(id);
                }
            }
        });
    }

    fn on_animation_requested(&self, id: i32) {
        // Calculate the current speed and dispatch the next inertia event.
        // This is done asynchronously so the events run with input
        // priority.
        let weak = self.to_ref().downgrade();
        drop(Dispatcher::current_dispatcher().invoke_async_local_with_priority(
            move || {
                if let Some(this) = weak.upgrade() {
                    if this.current_inertia_gesture_id.get() == id {
                        this.inertia_tick();
                    }
                }
            },
            DispatcherPriority::INPUT,
        ));
    }

    fn inertia_tick(&self) {
        // Another gesture has started, finish the current one
        let Some(inertia) = self.inertia.get() else {
            return;
        };
        let Some(stop_watch) = self.stop_watch.get() else {
            return;
        };
        if self.gesture_id.get() != self.current_inertia_gesture_id.get() {
            return;
        }

        // The frame, from the tick before to this one, in the time since the release.
        let time_span = stop_watch.elapsed();
        let start = self.inertia_start_time.get();
        let from = self.last_time.get().saturating_sub(start);
        let elapsed = time_span.saturating_sub(start);
        let frame = elapsed.saturating_sub(from);
        // Wait for the clock to advance before raising an inertia step: a
        // zero-duration tick (e.g. a coarsened browser timer) produces a
        // zero scroll delta that ScrollContentPresenter leaves unhandled,
        // ending the fling immediately (#2197).
        if !frame.is_zero() {
            self.last_time.set(time_span);

            // The physics of the fling (#1840), without one the standard inertia. A frame moves by
            // what the fling covers between the ends of the frame (#2038), so the distance does not
            // depend on how the frames fall.
            let physics = self.fling_physics.borrow().clone();
            let physics: &dyn ScrollPhysics = physics.as_deref().unwrap_or(&StandardScrollPhysics);
            let speed = Vector::new(physics.fling_velocity(inertia.x, elapsed), physics.fling_velocity(inertia.y, elapsed));
            let distance = Vector::new(
                physics.fling_step(inertia.x, elapsed, frame),
                physics.fling_step(inertia.y, elapsed, frame),
            );
            let id = self.gesture_id.get();
            let scroll_gesture_event_args = ScrollGestureEventArgs::new_inertial(id, distance, speed);
            if let Some(target) = self.target() {
                target.raise_event(&scroll_gesture_event_args);
            }

            if self.gesture_id.get() != id || !self.scrolling.get() {
                return;
            }

            if !scroll_gesture_event_args.handled() || scroll_gesture_event_args.should_end_scroll_gesture() {
                self.end_gesture();
                return;
            }

            // Every enabled axis must have slowed down before ending. Testing
            // enabled axes independently ends a vertical flick immediately when
            // horizontal scrolling is also enabled (its horizontal speed is zero).
            let (vertical, horizontal) = (self.can_vertically_scroll(), self.can_horizontally_scroll());
            let horizontal_finished = !horizontal || physics.is_fling_finished(inertia.x, elapsed);
            let vertical_finished = !vertical || physics.is_fling_finished(inertia.y, elapsed);
            if horizontal_finished && vertical_finished {
                self.end_gesture();
                return;
            }
        }

        // Reschedule on the next animation frame.
        self.request_animation_frame();
    }
}

#[cfg(test)]
mod inertia_tests {
    use super::*;
    use crate::input::InputElement;

    /// The distance the standard inertia started with `inertia` covers from `from` to `to`
    /// seconds after the release: the step of a frame between those times
    /// ([`StandardScrollPhysics`], the integral of its speed, #2038).
    fn inertia_distance(inertia: Vector, from: f64, to: f64) -> Vector {
        let (from, to) = (Duration::from_secs_f64(from), Duration::from_secs_f64(to));
        let step = |velocity| StandardScrollPhysics.fling_step(velocity, to, to.saturating_sub(from));
        Vector::new(step(inertia.x), step(inertia.y))
    }

    fn running_inertia(horizontal: bool, vertical: bool, velocity: Vector)
        -> (Ref<ScrollGestureRecognizer>, Ref<InputElement>, Rc<Cell<usize>>)
    {
        let recognizer = ScrollGestureRecognizer::new();
        recognizer.set_can_horizontally_scroll(horizontal);
        recognizer.set_can_vertically_scroll(vertical);
        let target = InputElement::new();
        target.gesture_recognizers().add(&recognizer);
        target.scroll_gesture(|_, event| event.set_handled(true));
        let ended = Rc::new(Cell::new(0));
        let count = ended.clone();
        target.scroll_gesture_ended(move |_, _| count.set(count.get() + 1));
        recognizer.scrolling.set(true);
        recognizer.gesture_id.set(1);
        recognizer.current_inertia_gesture_id.set(1);
        recognizer.inertia.set(Some(velocity));
        recognizer.stop_watch.set(Some(Instant::now() - Duration::from_millis(16)));
        (recognizer, target, ended)
    }

    #[test]
    fn scroll_inertia_two_axis_viewports_coast_along_either_axis() {
        let _scope = Dispatcher::unit_test_scope();
        for velocity in [Vector::new(600.0, 0.0), Vector::new(0.0, 600.0), Vector::new(600.0, 600.0)] {
            let (recognizer, _target, ended) = running_inertia(true, true, velocity);
            recognizer.inertia_tick();
            assert_eq!(ended.get(), 0, "A stationary second axis must not cancel {velocity:?}");
            assert!(recognizer.scrolling.get());
            assert!(MediaContext::instance().media_context_clock().has_subscriptions());
            recognizer.end_gesture();
            Dispatcher::current_dispatcher().run_jobs(None);
            assert_eq!(ended.get(), 1);
            assert!(!MediaContext::instance().media_context_clock().has_subscriptions());
        }
    }

    #[test]
    fn the_distance_of_the_inertia_does_not_depend_on_the_frame_times() {
        let inertia = Vector::new(0.0, 1562.5);
        // The whole distance: the speed over the logarithm of the resistance.
        let whole = 1562.5 / -ScrollGestureRecognizer::INERTIAL_RESISTANCE.ln();
        for frame in [0.008, 1.0 / 60.0, 0.1, 0.5, 2.5] {
            let (mut time, mut distance) = (0.0, 0.0);
            while time < 20.0 {
                distance += inertia_distance(inertia, time, time + frame).y;
                time += frame;
            }
            assert!((distance - whole).abs() < 1e-6, "frames of {frame} s: {distance} of {whole}");
        }
        // One long frame covers what the short ones it stands for cover.
        let long = inertia_distance(inertia, 0.0, 2.5).y;
        let short: f64 = (0..150)
            .map(|i| inertia_distance(inertia, f64::from(i) / 60.0, f64::from(i + 1) / 60.0).y)
            .sum();
        assert!((long - short).abs() < 1e-6 && long > 0.99 * whole, "{long} {short} {whole}");
        assert_eq!(inertia_distance(inertia, 1.0, 1.0), Vector::default());
    }

    #[test]
    fn scroll_inertia_finishes_without_an_edge_or_unhandled_event() {
        let _scope = Dispatcher::unit_test_scope();
        for (horizontal, vertical, velocity) in [
            (true, true, Vector::new(1.0, 2.0)),
            (true, false, Vector::new(1.0, 600.0)),
            (false, true, Vector::new(600.0, 1.0)),
            (false, false, Vector::new(600.0, 600.0)),
        ] {
            let (recognizer, _target, ended) = running_inertia(horizontal, vertical, velocity);
            recognizer.inertia_tick();
            assert_eq!(ended.get(), 1, "Inactive or slow axes must release the animation clock");
            assert!(!recognizer.scrolling.get());
            assert!(recognizer.stop_watch.get().is_none());
            assert!(!MediaContext::instance().media_context_clock().has_subscriptions());
            recognizer.inertia_tick();
            assert_eq!(ended.get(), 1, "A queued stale tick must not end a gesture twice");
        }
    }

    #[test]
    fn scroll_inertia_zero_elapsed_frame_keeps_fling_alive() {
        let _scope = Dispatcher::unit_test_scope();
        let (recognizer, target, ended) = running_inertia(false, true, Vector::new(0.0, 1500.0));
        // Mirror ScrollContentPresenter: leave a zero-delta inertial event unhandled.
        target.scroll_gesture(|_, event| {
            event.set_handled(event.delta() != Vector::default());
        });
        let now = Instant::now();
        let elapsed = Duration::from_millis(10);
        recognizer.stop_watch.set(Some(now));
        recognizer.inertia_start_time.set(elapsed);
        recognizer.last_time.set(elapsed);

        recognizer.inertia_tick();
        assert_eq!(ended.get(), 0, "A zero-elapsed inertia tick must reschedule instead of ending the fling");
        assert!(recognizer.scrolling.get());
        assert!(MediaContext::instance().media_context_clock().has_subscriptions());

        recognizer.end_gesture();
        Dispatcher::current_dispatcher().run_jobs(None);
    }
}
