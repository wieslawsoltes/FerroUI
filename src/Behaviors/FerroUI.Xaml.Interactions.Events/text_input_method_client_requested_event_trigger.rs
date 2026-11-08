//! Port of `TextInputMethodClientRequestedEventTrigger.cs`.

use ferroui_base::input::InputElement;
use ferroui_base::input::text_input::TextInputMethodClientRequestedEventArgs;
use ferroui_base::interactivity::{IRoutedEventArgs, Interactive, RoutedEventHandlerToken, RoutingStrategies};
use ferroui_base::{ferro_class, instantiate, BoxedValue, FerroObjectImpl, Ref, StyledElementImpl};
use ferroui_xaml_interactivity::{InteractiveTriggerBase, StyledElementBehaviorImpl};
use std::cell::Cell;
use std::rc::Rc;

/// Trigger that listens for the [`InputElement::text_input_method_client_requested_event`].
#[repr(C)]
pub struct TextInputMethodClientRequestedEventTrigger {
    base: InteractiveTriggerBase,
    // The handlers added to the associated object (the reference removes its delegates).
    on_client_requested_handler: Cell<Option<RoutedEventHandlerToken>>,
}

ferro_class!(TextInputMethodClientRequestedEventTrigger: InteractiveTriggerBase);
ferroui_base::ferro_class_info!(TextInputMethodClientRequestedEventTrigger { new: TextInputMethodClientRequestedEventTrigger::new });
ferroui_base::ferro_impl_classes!(TextInputMethodClientRequestedEventTrigger: FerroObjectImpl, StyledElementImpl);

ferroui_base::ferro_overrides! {
    ferroui_base::ferro_overrides! { impl StyledElementBehaviorImpl for TextInputMethodClientRequestedEventTrigger {
        fn on_attached_to_visual_tree(this: &Self) {
            let Some(associated_object) = this.associated_object_as::<Interactive>() else {
                return;
            };

            let trigger = this.to_ref().downgrade();
            let handler = associated_object.add_handler_with(
                InputElement::text_input_method_client_requested_event(),
                move |_sender: &Interactive, e: &TextInputMethodClientRequestedEventArgs| {
                    if let Some(trigger) = trigger.upgrade() {
                        trigger.on_client_requested(e);
                    }
                },
                this.routing_strategies(),
                false,
            );
            this.on_client_requested_handler.set(Some(handler));
        }

        fn on_detached_from_visual_tree(this: &Self) {
            let Some(associated_object) = this.associated_object_as::<Interactive>() else {
                return;
            };

            if let Some(handler) = this.on_client_requested_handler.take() {
                associated_object.remove_handler(InputElement::text_input_method_client_requested_event(), handler);
            }
        }
    } }
}

impl TextInputMethodClientRequestedEventTrigger {
    /// The static constructor: the default routing strategies of the class.
    fn static_constructor() {
        InteractiveTriggerBase::routing_strategies_property().override_default_value::<TextInputMethodClientRequestedEventTrigger>(
            RoutingStrategies::TUNNEL | RoutingStrategies::BUBBLE,
        );
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct() -> Self {
        Self { base: InteractiveTriggerBase::construct(), on_client_requested_handler: Cell::new(None) }
    }

    /// Creates a trigger.
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    fn on_client_requested(&self, e: &dyn IRoutedEventArgs) {
        // The args are the parameter of the actions (a shared handle to the live args).
        let parameter: BoxedValue = Rc::new(e.share());
        self.execute(Some(&parameter));
    }
}
