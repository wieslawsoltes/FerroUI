use super::{TemplatedControl, TemplatedControlImpl};
use crate::metadata::PseudoClassesAttribute;
use crate::ControlImpl;
use ferroui_base::input::{
    InputElementImpl, InputElementImplExt, PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs, VectorEventArgs,
};
use ferroui_base::interactivity::{Interactive, InteractiveImpl, RoutedEvent, RoutedEventHandlerToken, RoutingStrategies};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_property, ferro_routed_event, instantiate, FerroObjectImpl, FerroProperty, StyledProperty, Point,
    Ref, StyledElementImpl, Vector, VisualImpl,
};
use std::cell::Cell;

/// Optional policy for starting a thumb drag. Existing controls retain `AnyPress`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ThumbDragStartPolicy {
    /// Retains the existing behavior: each delivered press starts a drag.
    #[default]
    AnyPress,
    /// Starts only when the left button is pressed and no drag is active.
    /// A rejected press is left unhandled for the rest of the input route.
    PrimaryPressWhenIdle,
}

const PC_PRESSED: &str = ":pressed";

/// A control that can be dragged by the user.
#[repr(C)]
pub struct Thumb {
    base: TemplatedControl,
    last_point: Cell<Option<Point>>,
}

ferro_class! {
    Thumb: TemplatedControl, virtuals ThumbImpl: TemplatedControlImpl {
        /// Invoked when an unhandled `DragStarted` event reaches an element
        /// in its route that is derived from this class. Implement this
        /// method to add class handling for this event.
        fn on_drag_started(this, e: &VectorEventArgs);
        /// Invoked when an unhandled `DragDelta` event reaches an element in
        /// its route that is derived from this class. Implement this method
        /// to add class handling for this event.
        fn on_drag_delta(this, e: &VectorEventArgs);
        /// Invoked when an unhandled `DragCompleted` event reaches an element
        /// in its route that is derived from this class. Implement this
        /// method to add class handling for this event.
        fn on_drag_completed(this, e: &VectorEventArgs);
    }
}
ferroui_base::ferro_class_info!(Thumb { new: Thumb::new });

ferro_impl_classes!(Thumb: StyledElementImpl, VisualImpl, LayoutableImpl, InteractiveImpl, TemplatedControlImpl);

#[ferroui_base::ferro_override]
impl ControlImpl for Thumb {
    fn on_create_automation_peer(this: &Self) -> Ref<crate::automation::peers::AutomationPeer> {
        crate::automation::peers::ThumbAutomationPeer::new(this).upcast()
    }
}

ferroui_base::ferro_impl_classes!(Thumb: FerroObjectImpl);

#[ferroui_base::ferro_override]
impl InputElementImpl for Thumb {
    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        if let Some(last_point) = this.last_point.get() {
            let mut ev = VectorEventArgs::new();
            ev.set_routed_event(Some(Self::drag_completed_event()));
            ev.vector = last_point.into();

            this.last_point.set(None);

            this.raise_event(&ev);
        }

        this.pseudo_classes().remove_pseudo(PC_PRESSED);

        Self::parent_on_pointer_capture_lost(this, e);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        if let Some(last_point) = this.last_point.get() {
            let mut ev = VectorEventArgs::new();
            ev.set_routed_event(Some(Self::drag_delta_event()));
            ev.vector = (e.get_position(Some(this)) - last_point).into();

            this.raise_event(&ev);
        }
    }

    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        if this.drag_start_policy() == ThumbDragStartPolicy::PrimaryPressWhenIdle
            && (this.last_point.get().is_some()
                || !e.get_current_point(Some(this)).properties.is_left_button_pressed)
        {
            return;
        }

        e.set_handled(true);
        let last_point = e.get_position(Some(this));
        this.last_point.set(Some(last_point));

        let mut ev = VectorEventArgs::new();
        ev.set_routed_event(Some(Self::drag_started_event()));
        ev.vector = last_point.into();

        this.pseudo_classes().add_pseudo(PC_PRESSED);

        e.prevent_gesture_recognition();

        this.raise_event(&ev);
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        if this.last_point.get().is_some() {
            e.set_handled(true);
            this.last_point.set(None);

            let mut ev = VectorEventArgs::new();
            ev.set_routed_event(Some(Self::drag_completed_event()));
            ev.vector = e.get_position(Some(this)).into();

            this.raise_event(&ev);
        }

        this.pseudo_classes().remove_pseudo(PC_PRESSED);
    }
}

#[ferroui_base::ferro_override]
impl ThumbImpl for Thumb {
    fn on_drag_started(_this: &Self, _e: &VectorEventArgs) {}

    fn on_drag_delta(_this: &Self, _e: &VectorEventArgs) {}

    fn on_drag_completed(_this: &Self, _e: &VectorEventArgs) {}
}

ferroui_base::ferro_properties! { impl Thumb {
    ferro_property!(
        /// Optional press policy. Defaults to the unchanged native behavior.
        pub fn drag_start_policy_property() -> StyledProperty<ThumbDragStartPolicy> {
            FerroProperty::register::<Thumb, _>("DragStartPolicy", ThumbDragStartPolicy::AnyPress)
        }
    );
} }

impl Thumb {
    /// Gets the optional policy for starting a drag.
    pub fn drag_start_policy(&self) -> ThumbDragStartPolicy {
        self.get_value(Self::drag_start_policy_property())
    }

    /// Sets the optional policy for starting a drag.
    pub fn set_drag_start_policy(&self, value: ThumbDragStartPolicy) {
        self.set_value(Self::drag_start_policy_property(), value);
    }

    /// The pseudoclasses set by the class.
    pub const PSEUDO_CLASSES: PseudoClassesAttribute = PseudoClassesAttribute::new(&[PC_PRESSED]);

    ferro_routed_event!(
        /// Defines the `DragStarted` routed event.
        pub fn drag_started_event() -> RoutedEvent<VectorEventArgs> {
            RoutedEvent::register::<Thumb, _>("DragStarted", RoutingStrategies::BUBBLE)
        }
    );

    ferro_routed_event!(
        /// Defines the `DragDelta` routed event.
        pub fn drag_delta_event() -> RoutedEvent<VectorEventArgs> {
            RoutedEvent::register::<Thumb, _>("DragDelta", RoutingStrategies::BUBBLE)
        }
    );

    ferro_routed_event!(
        /// Defines the `DragCompleted` routed event.
        pub fn drag_completed_event() -> RoutedEvent<VectorEventArgs> {
            RoutedEvent::register::<Thumb, _>("DragCompleted", RoutingStrategies::BUBBLE)
        }
    );

    fn static_constructor() {
        Self::drag_started_event().add_class_handler_with::<Thumb>(
            |x, e| x.on_drag_started(e),
            RoutingStrategies::BUBBLE,
            false,
        ).detach();
        Self::drag_delta_event().add_class_handler_with::<Thumb>(
            |x, e| x.on_drag_delta(e),
            RoutingStrategies::BUBBLE,
            false,
        ).detach();
        Self::drag_completed_event().add_class_handler_with::<Thumb>(
            |x, e| x.on_drag_completed(e),
            RoutingStrategies::BUBBLE,
            false,
        ).detach();
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: TemplatedControl::construct(), last_point: Cell::new(None) }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Raised when a drag of the thumb starts.
    pub fn drag_started(&self, handler: impl Fn(&Interactive, &VectorEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Self::drag_started_event(), handler)
    }

    /// Raised while the thumb is dragged.
    pub fn drag_delta(&self, handler: impl Fn(&Interactive, &VectorEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Self::drag_delta_event(), handler)
    }

    /// Raised when a drag of the thumb completes.
    pub fn drag_completed(
        &self,
        handler: impl Fn(&Interactive, &VectorEventArgs) + 'static,
    ) -> RoutedEventHandlerToken {
        self.add_handler(Self::drag_completed_event(), handler)
    }

    /// Moves the reference point of the drag in progress by a vector.
    pub(crate) fn adjust_drag(&self, v: Vector) {
        if let Some(last_point) = self.last_point.get() {
            self.last_point.set(Some(last_point + v));
        }
    }
}
