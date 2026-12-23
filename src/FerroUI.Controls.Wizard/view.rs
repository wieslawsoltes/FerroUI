//! The elements of the declarative API (`ferroui-view`) for the controls of the crate, with the
//! feature `view`.
//!
//! ```ignore
//! use ferroui_controls_wizard::view::*;
//!
//! wizard()
//!     .session(Some(guide.clone()))
//!     .on_next_requested(move |_| controller.next())
//!     .on_back_requested(move |_| controller.back())
//!     .on_close_requested(move |_| controller.close())
//!     .child(existing_feature_controls)
//! ```

use crate::primitives::{WizardFooter, WizardHeader, WizardStepView};
use crate::{Wizard, WizardSession};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::{ObjectType, Ref, StyledProperty, Upcast};
use ferroui_view::{El, ElementBuilder, IntoProp, ViewClass};

macro_rules! view_class {
    ($($type_:ident => $function:ident),* $(,)?) => {
        $(
            impl ViewClass for $type_ {
                fn create() -> Ref<Self> {
                    $type_::new()
                }
            }

            #[doc = concat!("Starts an element of [`", stringify!($type_), "`].")]
            pub fn $function() -> El<$type_> {
                El::new()
            }
        )*
    };
}

view_class!(
    Wizard => wizard,
    WizardHeader => wizard_header,
    WizardStepView => wizard_step_view,
    WizardFooter => wizard_footer,
);

/// A class with the `Session` and `IsCompact` properties: [`Wizard`] and its parts.
pub trait WizardSessionOwner: ObjectType {
    /// The `Session` property of the class.
    fn session_property_of() -> &'static StyledProperty<Option<WizardSession>>;
    /// The `IsCompact` property of the class.
    fn is_compact_property_of() -> &'static StyledProperty<bool>;
}

macro_rules! session_owner {
    ($($type_:ident),*) => {
        $(
            impl WizardSessionOwner for $type_ {
                fn session_property_of() -> &'static StyledProperty<Option<WizardSession>> {
                    $type_::session_property()
                }

                fn is_compact_property_of() -> &'static StyledProperty<bool> {
                    $type_::is_compact_property()
                }
            }
        )*
    };
}

session_owner!(Wizard, WizardHeader, WizardStepView, WizardFooter);

/// The properties of [`Wizard`] and its parts, and the routed events they raise (the events
/// bubble, so a handler on the wizard also gets those of its parts).
pub trait WizardProps: ElementBuilder {
    /// The class of the element.
    type Owner: WizardSessionOwner;

    /// Sets the `Session` property.
    fn session<M>(self, value: impl IntoProp<Option<WizardSession>, M>) -> Self {
        self.prop(Self::Owner::session_property_of(), value)
    }

    /// Sets the `IsCompact` property.
    fn is_compact<M>(self, value: impl IntoProp<bool, M>) -> Self {
        self.prop(Self::Owner::is_compact_property_of(), value)
    }

    /// Handles [`Wizard::back_requested_event`].
    fn on_back_requested(self, handler: impl Fn(&RoutedEventArgs) + 'static) -> Self {
        self.routed(Wizard::back_requested_event(), move |_, e| handler(e))
    }

    /// Handles [`Wizard::next_requested_event`].
    fn on_next_requested(self, handler: impl Fn(&RoutedEventArgs) + 'static) -> Self {
        self.routed(Wizard::next_requested_event(), move |_, e| handler(e))
    }

    /// Handles [`Wizard::close_requested_event`].
    fn on_close_requested(self, handler: impl Fn(&RoutedEventArgs) + 'static) -> Self {
        self.routed(Wizard::close_requested_event(), move |_, e| handler(e))
    }

    /// Handles [`Wizard::help_requested_event`].
    fn on_help_requested(self, handler: impl Fn(&RoutedEventArgs) + 'static) -> Self {
        self.routed(Wizard::help_requested_event(), move |_, e| handler(e))
    }
}

impl<T: WizardSessionOwner> WizardProps for El<T> {
    type Owner = T;
}

/// The properties of [`Wizard`] alone.
pub trait WizardOnlyProps: ElementBuilder {
    /// Sets [`Wizard::is_help_button_visible_property`].
    fn is_help_button_visible<M>(self, value: impl IntoProp<bool, M>) -> Self {
        self.prop(Wizard::is_help_button_visible_property(), value)
    }

    /// Sets [`Wizard::is_cancel_button_visible_property`].
    fn is_cancel_button_visible<M>(self, value: impl IntoProp<bool, M>) -> Self {
        self.prop(Wizard::is_cancel_button_visible_property(), value)
    }
}

impl<T: ObjectType + Upcast<Wizard>> WizardOnlyProps for El<T> {}

/// The properties of [`WizardHeader`] alone.
pub trait WizardHeaderProps: ElementBuilder {
    /// Sets [`WizardHeader::is_help_button_visible_property`].
    fn header_help_button_visible<M>(self, value: impl IntoProp<bool, M>) -> Self {
        self.prop(WizardHeader::is_help_button_visible_property(), value)
    }
}

impl<T: ObjectType + Upcast<WizardHeader>> WizardHeaderProps for El<T> {}

/// The properties of [`WizardFooter`] alone.
pub trait WizardFooterProps: ElementBuilder {
    /// Sets [`WizardFooter::is_cancel_button_visible_property`].
    fn footer_cancel_button_visible<M>(self, value: impl IntoProp<bool, M>) -> Self {
        self.prop(WizardFooter::is_cancel_button_visible_property(), value)
    }
}

impl<T: ObjectType + Upcast<WizardFooter>> WizardFooterProps for El<T> {}
