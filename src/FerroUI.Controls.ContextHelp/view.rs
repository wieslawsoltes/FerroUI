//! The elements of the declarative API (`ferroui-view`) for the controls of the crate, with the
//! feature `view`.
//!
//! ```ignore
//! use ferroui_controls_context_help::view::*;
//!
//! help_overlay()
//!     .target_bounds(Some(bounds))
//!     .card(
//!         help_card()
//!             .topic(Some(topic))
//!             .is_show_target_button_visible(true)
//!             .on_close_requested(move |_| close_help()),
//!     )
//! ```

use crate::{HelpAnchorVisibility, HelpCard, HelpCatalog, HelpOverlay, HelpPlacementMode, HelpTopic, HelpTopicRequestedEventArgs};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::{ObjectType, Rect, Ref, Upcast};
use ferroui_controls::Control;
use ferroui_view::{El, ElementBuilder, IntoProp, ViewClass};
use std::rc::Rc;

impl ViewClass for HelpCard {
    fn create() -> Ref<Self> {
        HelpCard::new()
    }
}

impl ViewClass for HelpOverlay {
    fn create() -> Ref<Self> {
        HelpOverlay::new()
    }
}

/// Starts an element of [`HelpCard`].
pub fn help_card() -> El<HelpCard> {
    El::new()
}

/// Starts an element of [`HelpOverlay`].
pub fn help_overlay() -> El<HelpOverlay> {
    El::new()
}

/// The properties and routed events of [`HelpCard`].
pub trait HelpCardProps: ElementBuilder {
    /// Sets [`HelpCard::topic_property`].
    fn topic<M>(self, value: impl IntoProp<Option<HelpTopic>, M>) -> Self {
        self.prop(HelpCard::topic_property(), value)
    }

    /// Sets [`HelpCard::catalog_property`].
    fn catalog<M>(self, value: impl IntoProp<Option<Rc<HelpCatalog>>, M>) -> Self {
        self.prop(HelpCard::catalog_property(), value)
    }

    /// Sets [`HelpCard::can_go_back_property`].
    fn can_go_back<M>(self, value: impl IntoProp<bool, M>) -> Self {
        self.prop(HelpCard::can_go_back_property(), value)
    }

    /// Sets [`HelpCard::can_go_forward_property`].
    fn can_go_forward<M>(self, value: impl IntoProp<bool, M>) -> Self {
        self.prop(HelpCard::can_go_forward_property(), value)
    }

    /// Sets [`HelpCard::anchor_visibility_property`].
    fn anchor_visibility<M>(self, value: impl IntoProp<HelpAnchorVisibility, M>) -> Self {
        self.prop(HelpCard::anchor_visibility_property(), value)
    }

    /// Sets [`HelpCard::is_show_target_button_visible_property`].
    fn is_show_target_button_visible<M>(self, value: impl IntoProp<bool, M>) -> Self {
        self.prop(HelpCard::is_show_target_button_visible_property(), value)
    }

    /// Sets [`HelpCard::is_start_guide_button_visible_property`].
    fn is_start_guide_button_visible<M>(self, value: impl IntoProp<bool, M>) -> Self {
        self.prop(HelpCard::is_start_guide_button_visible_property(), value)
    }

    /// Sets [`HelpCard::is_related_topics_visible_property`].
    fn is_related_topics_visible<M>(self, value: impl IntoProp<bool, M>) -> Self {
        self.prop(HelpCard::is_related_topics_visible_property(), value)
    }

    /// Handles [`HelpCard::close_requested_event`].
    fn on_close_requested(self, handler: impl Fn(&RoutedEventArgs) + 'static) -> Self {
        self.routed(HelpCard::close_requested_event(), move |_, e| handler(e))
    }

    /// Handles [`HelpCard::back_requested_event`].
    fn on_back_requested(self, handler: impl Fn(&RoutedEventArgs) + 'static) -> Self {
        self.routed(HelpCard::back_requested_event(), move |_, e| handler(e))
    }

    /// Handles [`HelpCard::forward_requested_event`].
    fn on_forward_requested(self, handler: impl Fn(&RoutedEventArgs) + 'static) -> Self {
        self.routed(HelpCard::forward_requested_event(), move |_, e| handler(e))
    }

    /// Handles [`HelpCard::show_target_requested_event`].
    fn on_show_target_requested(self, handler: impl Fn(&RoutedEventArgs) + 'static) -> Self {
        self.routed(HelpCard::show_target_requested_event(), move |_, e| handler(e))
    }

    /// Handles [`HelpCard::start_guide_requested_event`].
    fn on_start_guide_requested(self, handler: impl Fn(&RoutedEventArgs) + 'static) -> Self {
        self.routed(HelpCard::start_guide_requested_event(), move |_, e| handler(e))
    }

    /// Handles [`HelpCard::related_topic_requested_event`].
    fn on_related_topic_requested(self, handler: impl Fn(&HelpTopicRequestedEventArgs) + 'static) -> Self {
        self.routed(HelpCard::related_topic_requested_event(), move |_, e| handler(e))
    }
}

impl<T: ObjectType + Upcast<HelpCard>> HelpCardProps for El<T> {}

/// The properties of [`HelpOverlay`].
pub trait HelpOverlayProps: ElementBuilder {
    /// Sets [`HelpOverlay::child_property`]: the card the overlay places.
    fn card<M>(self, value: impl IntoProp<Option<Ref<Control>>, M>) -> Self {
        self.prop(HelpOverlay::child_property(), value)
    }

    /// Sets [`HelpOverlay::target_property`].
    fn target<M>(self, value: impl IntoProp<Option<Ref<Control>>, M>) -> Self {
        self.prop(HelpOverlay::target_property(), value)
    }

    /// Sets [`HelpOverlay::target_bounds_property`].
    fn target_bounds<M>(self, value: impl IntoProp<Option<Rect>, M>) -> Self {
        self.prop(HelpOverlay::target_bounds_property(), value)
    }

    /// Sets [`HelpOverlay::preferred_placement_property`].
    fn preferred_placement<M>(self, value: impl IntoProp<HelpPlacementMode, M>) -> Self {
        self.prop(HelpOverlay::preferred_placement_property(), value)
    }

    /// Sets [`HelpOverlay::card_width_property`].
    fn card_width<M>(self, value: impl IntoProp<f64, M>) -> Self {
        self.prop(HelpOverlay::card_width_property(), value)
    }

    /// Sets [`HelpOverlay::card_height_property`].
    fn card_height<M>(self, value: impl IntoProp<f64, M>) -> Self {
        self.prop(HelpOverlay::card_height_property(), value)
    }

    /// Sets [`HelpOverlay::is_blocking_outside_property`].
    fn is_blocking_outside<M>(self, value: impl IntoProp<bool, M>) -> Self {
        self.prop(HelpOverlay::is_blocking_outside_property(), value)
    }
}

impl<T: ObjectType + Upcast<HelpOverlay>> HelpOverlayProps for El<T> {}
