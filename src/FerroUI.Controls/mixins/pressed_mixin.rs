use crate::Control;
use ferroui_base::input::{InputElement, PointerPressedEventArgs};
use ferroui_base::interactivity::{IRoutedEventArgs, Interactive, RoutingStrategies};
use ferroui_base::{ObjectType, TypeInfo, Upcast};

/// Adds pressed functionality to control classes.
///
/// Adds the `:pressed` class when the item is pressed.
pub struct PressedMixin;

impl PressedMixin {
    /// Attaches the pressed functionality to the control class `TControl`.
    pub fn attach<TControl: ObjectType + Upcast<Control>>() {
        Self::attach_to(TControl::TYPE);
    }

    /// Attaches the pressed functionality to a class of controls that has its type only at run time, as one of a language binding.
    #[doc(hidden)]
    pub fn attach_to(class: &'static TypeInfo) {
        // The handlers live as long as the events they are attached to.
        InputElement::pointer_pressed_event()
            .add_class_handler_untyped(class, Self::handle_pointer_pressed, RoutingStrategies::TUNNEL, false)
            .detach();
        InputElement::pointer_released_event()
            .add_class_handler_untyped(class, Self::handle_pointer_released, RoutingStrategies::TUNNEL, false)
            .detach();
        InputElement::pointer_capture_lost_event()
            .add_class_handler_untyped(class, Self::handle_pointer_released, RoutingStrategies::TUNNEL, false)
            .detach();
    }

    fn handle_pointer_pressed(sender: &Interactive, e: &dyn IRoutedEventArgs) {
        let (Some(sender), Some(e)) = (sender.downcast_ref::<Control>(), e.downcast_ref::<PointerPressedEventArgs>()) else {
            return;
        };
        if e.get_current_point(Some(sender)).properties.is_left_button_pressed {
            sender.pseudo_classes().set(":pressed", true);
        }
    }

    fn handle_pointer_released(sender: &Interactive, _: &dyn IRoutedEventArgs) {
        if let Some(sender) = sender.downcast_ref::<Control>() {
            sender.pseudo_classes().set(":pressed", false);
        }
    }
}
