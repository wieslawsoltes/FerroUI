//! `Wizard`: a guided workflow around the host's own controls, with its header, the instructions
//! of the current step and the navigation of the guide.

use crate::WizardSession;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::{
    Interactive, InteractiveImpl, RoutedEvent, RoutedEventArgs, RoutedEventHandlerToken, RoutingStrategies,
};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, ferro_routed_event, instantiate, FerroObjectImpl, FerroProperty,
    Ref, StyledElementImpl, StyledProperty, VisualImpl,
};
use ferroui_controls::primitives::{TemplateAppliedEventArgs, TemplatedControlImpl};
use ferroui_controls::{Button, ContentControl, ContentControlImpl, ControlImpl};

ferroui_base::styled_value!(shared WizardSession);

/// A guided workflow over the host's own feature controls (its [`content`](ContentControl::content)):
/// a header with the title and the progress of the guide
/// ([`WizardHeader`](crate::primitives::WizardHeader)), a scrollable body with the instructions of
/// the current step ([`WizardStepView`](crate::primitives::WizardStepView)) above the content, and
/// the navigation ([`WizardFooter`](crate::primitives::WizardFooter)).
///
/// The control shows a [`WizardSession`] and raises events; it changes nothing itself. The host
/// keeps the authoritative session, calls [`WizardSession::next`], [`WizardSession::back`] or
/// [`WizardSession::cancel`] in the handlers of [`next_requested_event`](Self::next_requested_event),
/// [`back_requested_event`](Self::back_requested_event) and
/// [`close_requested_event`](Self::close_requested_event), and sets the new session. The guide never
/// owns form values or runs an operation: the content is the host's real editor. No Enter key
/// handler takes key input from the content.
///
/// The parts also work alone, for a host that puts the header and the navigation into rows of its
/// own shell: they raise the same events, which bubble.
#[repr(C)]
pub struct Wizard {
    base: ContentControl,
}

ferro_class!(Wizard: ContentControl);
ferroui_base::ferro_class_info!(Wizard { new: Wizard::new });
ferro_impl_classes!(
    Wizard: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    TemplatedControlImpl,
    ContentControlImpl
);

ferro_properties! {
    impl Wizard {
        /// Defines the `Session` property.
        pub fn session_property() -> StyledProperty<Option<WizardSession>> {
            FerroProperty::register::<Wizard, _>("Session", None)
        }

        /// Defines the `IsCompact` property.
        pub fn is_compact_property() -> StyledProperty<bool> {
            FerroProperty::register::<Wizard, _>("IsCompact", false)
        }

        /// Defines the `IsHelpButtonVisible` property.
        pub fn is_help_button_visible_property() -> StyledProperty<bool> {
            FerroProperty::register::<Wizard, _>("IsHelpButtonVisible", false)
        }

        /// Defines the `IsCancelButtonVisible` property.
        pub fn is_cancel_button_visible_property() -> StyledProperty<bool> {
            FerroProperty::register::<Wizard, _>("IsCancelButtonVisible", true)
        }
    }
}

impl Wizard {
    ferro_routed_event!(
        /// Defines the `BackRequested` event: the Back button of a [`WizardFooter`](crate::primitives::WizardFooter).
        pub fn back_requested_event() -> RoutedEvent<RoutedEventArgs> {
            RoutedEvent::register::<Wizard, _>("BackRequested", RoutingStrategies::BUBBLE)
        }
    );

    ferro_routed_event!(
        /// Defines the `NextRequested` event: the Next or Finish button of a footer.
        pub fn next_requested_event() -> RoutedEvent<RoutedEventArgs> {
            RoutedEvent::register::<Wizard, _>("NextRequested", RoutingStrategies::BUBBLE)
        }
    );

    ferro_routed_event!(
        /// Defines the `CloseRequested` event: the Exit button, or Done of a finished guide.
        pub fn close_requested_event() -> RoutedEvent<RoutedEventArgs> {
            RoutedEvent::register::<Wizard, _>("CloseRequested", RoutingStrategies::BUBBLE)
        }
    );

    ferro_routed_event!(
        /// Defines the `HelpRequested` event: the help button of a [`WizardHeader`](crate::primitives::WizardHeader).
        pub fn help_requested_event() -> RoutedEvent<RoutedEventArgs> {
            RoutedEvent::register::<Wizard, _>("HelpRequested", RoutingStrategies::BUBBLE)
        }
    );

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: ContentControl::construct() }
    }

    /// Creates a wizard without a session.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The session the wizard shows.
    pub fn session(&self) -> Option<WizardSession> {
        self.get_value(Self::session_property())
    }

    pub fn set_session(&self, value: Option<WizardSession>) {
        self.set_value(Self::session_property(), value);
    }

    /// Whether the wizard uses its dense presentation: shorter insets and titles on one line. The
    /// buttons keep their 44 pixel targets.
    pub fn is_compact(&self) -> bool {
        self.get_value(Self::is_compact_property())
    }

    pub fn set_is_compact(&self, value: bool) {
        self.set_value(Self::is_compact_property(), value);
    }

    /// Whether the header shows its help button. A host that handles
    /// [`help_requested_event`](Self::help_requested_event) turns it on.
    pub fn is_help_button_visible(&self) -> bool {
        self.get_value(Self::is_help_button_visible_property())
    }

    pub fn set_is_help_button_visible(&self, value: bool) {
        self.set_value(Self::is_help_button_visible_property(), value);
    }

    /// Whether the footer shows the Exit button.
    pub fn is_cancel_button_visible(&self) -> bool {
        self.get_value(Self::is_cancel_button_visible_property())
    }

    pub fn set_is_cancel_button_visible(&self, value: bool) {
        self.set_value(Self::is_cancel_button_visible_property(), value);
    }

    /// Raised by Back.
    pub fn back_requested(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Self::back_requested_event(), handler)
    }

    /// Raised by Next and Finish.
    pub fn next_requested(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Self::next_requested_event(), handler)
    }

    /// Raised by Exit and by Done of a finished guide.
    pub fn close_requested(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Self::close_requested_event(), handler)
    }

    /// Raised by the help button of the header.
    pub fn help_requested(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Self::help_requested_event(), handler)
    }
}

/// Connects the buttons `parts` of a template to the routed events they raise on `owner`;
/// `event_of` gives the event of a click at that moment (Next of a finished guide closes it).
/// Returns the handlers to remove when the template changes.
pub(crate) fn connect_buttons(
    owner: &Interactive,
    e: &TemplateAppliedEventArgs,
    parts: &[&'static str],
    event_of: fn(&Ref<Interactive>, &'static str) -> Option<&'static RoutedEvent<RoutedEventArgs>>,
) -> Vec<(Ref<Button>, RoutedEventHandlerToken)> {
    let mut buttons = Vec::new();
    for &name in parts {
        if let Some(button) = e.name_scope().find_as::<Button>(name) {
            let weak = owner.to_ref().downgrade();
            let token = button.click(move |_, args| {
                if let Some(owner) = weak.upgrade() {
                    if let Some(event) = event_of(&owner, name) {
                        args.set_handled(true);
                        owner.raise_event(&RoutedEventArgs::with_event(event));
                    }
                }
            });
            buttons.push((button, token));
        }
    }
    buttons
}

/// Removes the handlers [`connect_buttons`] added.
pub(crate) fn disconnect_buttons(buttons: Vec<(Ref<Button>, RoutedEventHandlerToken)>) {
    for (button, token) in buttons {
        button.remove_handler(Button::click_event(), token);
    }
}
