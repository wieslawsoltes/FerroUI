//! `HelpCard`: the help of one topic in a card, with history navigation, a close button and the
//! two explicit actions of contextual help (show the control, start a guide). The card only raises
//! events; showing help never runs the command of the feature it explains.

use crate::{HelpAnchorVisibility, HelpCatalog, HelpTopic};
use ferroui_base::input::{InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::{
    Interactive, InteractiveImpl, RoutedEvent, RoutedEventArgs, RoutedEventHandlerToken, RoutingStrategies,
};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::TextWrapping;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, ferro_property, ferro_routed_event, ferro_routed_event_args,
    instantiate, BoxedValue, DirectProperty, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Ref, StyledElementImpl, StyledProperty, VisualImpl,
};
use ferroui_controls::primitives::{TemplateAppliedEventArgs, TemplatedControl, TemplatedControlImpl, TemplatedControlImplExt};
use ferroui_controls::{Button, ColumnDefinitions, Control, ControlImpl, Grid, Panel, TextBlock};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

ferroui_base::styled_value!(shared HelpTopic);

/// The arguments of [`HelpCard::related_topic_requested_event`]: the identity of the topic the
/// user chose.
#[derive(Clone)]
pub struct HelpTopicRequestedEventArgs {
    base: RoutedEventArgs,
    topic_id: String,
}

ferro_routed_event_args!(HelpTopicRequestedEventArgs: RoutedEventArgs);

impl HelpTopicRequestedEventArgs {
    /// Creates the arguments of a routed event for the topic `topic_id`.
    pub fn new<T: ?Sized>(routed_event: Option<&RoutedEvent<T>>, topic_id: impl Into<String>) -> Self {
        let base = RoutedEventArgs::new();
        base.set_routed_event(routed_event);
        Self { base, topic_id: topic_id.into() }
    }

    /// The identity of the requested topic in the catalog.
    pub fn topic_id(&self) -> &str {
        &self.topic_id
    }
}

/// The help of one topic: its category, title and summary, a notice when its control cannot be
/// seen, its sections, keyboard shortcuts and related topics, in a scrollable body under a header
/// with Back, Forward and Close, and the optional Show target and Start guide buttons below.
///
/// The card raises events and changes nothing itself: the host navigates its
/// [`HelpSession`](crate::HelpSession), reveals the control or opens a guide. Escape raises
/// [`close_requested_event`](Self::close_requested_event); Alt+Left and Alt+Right raise
/// [`back_requested_event`](Self::back_requested_event) and
/// [`forward_requested_event`](Self::forward_requested_event) while they are enabled. The parent
/// restores focus to the invoking control after the card closes.
#[repr(C)]
pub struct HelpCard {
    base: TemplatedControl,
    title: RefCell<String>,
    category: RefCell<String>,
    summary: RefCell<String>,
    notice: RefCell<String>,
    has_category: Cell<bool>,
    has_notice: Cell<bool>,
    body: RefCell<Option<Ref<Panel>>>,
    buttons: RefCell<Vec<(Ref<Button>, RoutedEventHandlerToken)>>,
}

ferro_class!(HelpCard: TemplatedControl);
ferroui_base::ferro_class_info!(HelpCard { new: HelpCard::new });
ferro_impl_classes!(HelpCard: StyledElementImpl, VisualImpl, LayoutableImpl, InteractiveImpl, ControlImpl);

#[ferroui_base::ferro_override]
impl FerroObjectImpl for HelpCard {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        this.update_text();
    }

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::topic_property().as_property()
            || property == Self::catalog_property().as_property()
            || property == Self::shortcuts_header_property().as_property()
            || property == Self::related_topics_header_property().as_property()
        {
            this.update_text();
            this.update_body();
        } else if property == Self::anchor_visibility_property().as_property()
            || property == Self::overlaps_target_property().as_property()
            || property == Self::is_show_target_button_visible_property().as_property()
        {
            this.update_text();
        }
    }
}

#[ferroui_base::ferro_override]
impl TemplatedControlImpl for HelpCard {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);
        for (button, token) in this.buttons.take() {
            button.remove_handler(Button::click_event(), token);
        }
        let mut buttons = Vec::new();
        let parts: [(&str, fn() -> &'static RoutedEvent<RoutedEventArgs>); 5] = [
            ("PART_BackButton", Self::back_requested_event),
            ("PART_ForwardButton", Self::forward_requested_event),
            ("PART_CloseButton", Self::close_requested_event),
            ("PART_ShowTargetButton", Self::show_target_requested_event),
            ("PART_StartGuideButton", Self::start_guide_requested_event),
        ];
        for (name, event) in parts {
            if let Some(button) = e.name_scope().find_as::<Button>(name) {
                let weak = this.to_ref().downgrade();
                let token = button.click(move |_, args| {
                    if let Some(this) = weak.upgrade() {
                        args.set_handled(true);
                        this.raise_event(&RoutedEventArgs::with_event(event()));
                    }
                });
                buttons.push((button, token));
            }
        }
        *this.buttons.borrow_mut() = buttons;
        *this.body.borrow_mut() = e.name_scope().find_as::<Panel>("PART_Body");
        this.update_body();
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for HelpCard {
    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);
        if e.handled() {
            return;
        }
        let event = if e.key == Key::Escape && e.key_modifiers == KeyModifiers::NONE {
            Some(Self::close_requested_event())
        } else if e.key_modifiers == KeyModifiers::ALT && e.key == Key::Left && this.can_go_back() {
            Some(Self::back_requested_event())
        } else if e.key_modifiers == KeyModifiers::ALT && e.key == Key::Right && this.can_go_forward() {
            Some(Self::forward_requested_event())
        } else {
            None
        };
        if let Some(event) = event {
            e.set_handled(true);
            this.raise_event(&RoutedEventArgs::with_event(event));
        }
    }
}

ferro_properties! { impl HelpCard, also [
    HelpCard::title_property,
    HelpCard::category_property,
    HelpCard::summary_property,
    HelpCard::notice_property,
    HelpCard::has_category_property,
    HelpCard::has_notice_property,
] {
        /// Defines the `Topic` property.
        pub fn topic_property() -> StyledProperty<Option<HelpTopic>> {
            FerroProperty::register::<HelpCard, _>("Topic", None)
        }

        /// Defines the `Catalog` property: where the titles of related topics come from.
        pub fn catalog_property() -> StyledProperty<Option<Rc<HelpCatalog>>> {
            FerroProperty::register::<HelpCard, _>("Catalog", None)
        }

        /// Defines the `CanGoBack` property.
        pub fn can_go_back_property() -> StyledProperty<bool> {
            FerroProperty::register::<HelpCard, _>("CanGoBack", false)
        }

        /// Defines the `CanGoForward` property.
        pub fn can_go_forward_property() -> StyledProperty<bool> {
            FerroProperty::register::<HelpCard, _>("CanGoForward", false)
        }

        /// Defines the `AnchorVisibility` property.
        pub fn anchor_visibility_property() -> StyledProperty<HelpAnchorVisibility> {
            FerroProperty::register::<HelpCard, _>("AnchorVisibility", HelpAnchorVisibility::Visible)
        }

        /// Defines the `OverlapsTarget` property.
        pub fn overlaps_target_property() -> StyledProperty<bool> {
            FerroProperty::register::<HelpCard, _>("OverlapsTarget", false)
        }

        /// Defines the `IsShowTargetButtonVisible` property.
        pub fn is_show_target_button_visible_property() -> StyledProperty<bool> {
            FerroProperty::register::<HelpCard, _>("IsShowTargetButtonVisible", false)
        }

        /// Defines the `IsStartGuideButtonVisible` property.
        pub fn is_start_guide_button_visible_property() -> StyledProperty<bool> {
            FerroProperty::register::<HelpCard, _>("IsStartGuideButtonVisible", false)
        }

        /// Defines the `IsRelatedTopicsVisible` property.
        pub fn is_related_topics_visible_property() -> StyledProperty<bool> {
            FerroProperty::register::<HelpCard, _>("IsRelatedTopicsVisible", true)
        }

        /// Defines the `ShowTargetButtonContent` property.
        pub fn show_target_button_content_property() -> StyledProperty<Option<BoxedValue>> {
            FerroProperty::register::<HelpCard, _>("ShowTargetButtonContent", None)
        }

        /// Defines the `StartGuideButtonContent` property.
        pub fn start_guide_button_content_property() -> StyledProperty<Option<BoxedValue>> {
            FerroProperty::register::<HelpCard, _>("StartGuideButtonContent", None)
        }

        /// Defines the `ShortcutsHeader` property.
        pub fn shortcuts_header_property() -> StyledProperty<String> {
            FerroProperty::register::<HelpCard, _>("ShortcutsHeader", "Keyboard shortcuts".to_owned())
        }

        /// Defines the `RelatedTopicsHeader` property.
        pub fn related_topics_header_property() -> StyledProperty<String> {
            FerroProperty::register::<HelpCard, _>("RelatedTopicsHeader", "Related help".to_owned())
        }
    }
}

impl HelpCard {
    ferro_property!(for HelpCard;
        /// Defines the read-only `Title` property: the title of the topic.
        pub fn title_property() -> DirectProperty<HelpCard, String> {
            FerroProperty::register_direct::<HelpCard, String>("Title", |c| c.title(), None, String::new())
        }
    );

    ferro_property!(for HelpCard;
        /// Defines the read-only `Category` property: the category of the topic.
        pub fn category_property() -> DirectProperty<HelpCard, String> {
            FerroProperty::register_direct::<HelpCard, String>("Category", |c| c.category(), None, String::new())
        }
    );

    ferro_property!(for HelpCard;
        /// Defines the read-only `Summary` property: the summary of the topic.
        pub fn summary_property() -> DirectProperty<HelpCard, String> {
            FerroProperty::register_direct::<HelpCard, String>("Summary", |c| c.summary(), None, String::new())
        }
    );

    ferro_property!(for HelpCard;
        /// Defines the read-only `Notice` property: what the card says about the visibility of its
        /// control; empty when there is nothing to say.
        pub fn notice_property() -> DirectProperty<HelpCard, String> {
            FerroProperty::register_direct::<HelpCard, String>("Notice", |c| c.notice(), None, String::new())
        }
    );

    ferro_property!(for HelpCard;
        /// Defines the read-only `HasCategory` property: whether the topic has a category.
        pub fn has_category_property() -> DirectProperty<HelpCard, bool> {
            FerroProperty::register_direct::<HelpCard, bool>("HasCategory", |c| c.has_category(), None, false)
        }
    );

    ferro_property!(for HelpCard;
        /// Defines the read-only `HasNotice` property: whether the card shows a notice.
        pub fn has_notice_property() -> DirectProperty<HelpCard, bool> {
            FerroProperty::register_direct::<HelpCard, bool>("HasNotice", |c| c.has_notice(), None, false)
        }
    );

    ferro_routed_event!(
        /// Defines the `CloseRequested` event: the close button or Escape.
        pub fn close_requested_event() -> RoutedEvent<RoutedEventArgs> {
            RoutedEvent::register::<HelpCard, _>("CloseRequested", RoutingStrategies::BUBBLE)
        }
    );

    ferro_routed_event!(
        /// Defines the `BackRequested` event: the back button or Alt+Left.
        pub fn back_requested_event() -> RoutedEvent<RoutedEventArgs> {
            RoutedEvent::register::<HelpCard, _>("BackRequested", RoutingStrategies::BUBBLE)
        }
    );

    ferro_routed_event!(
        /// Defines the `ForwardRequested` event: the forward button or Alt+Right.
        pub fn forward_requested_event() -> RoutedEvent<RoutedEventArgs> {
            RoutedEvent::register::<HelpCard, _>("ForwardRequested", RoutingStrategies::BUBBLE)
        }
    );

    ferro_routed_event!(
        /// Defines the `ShowTargetRequested` event: reveal or focus the control the topic explains,
        /// without running its action.
        pub fn show_target_requested_event() -> RoutedEvent<RoutedEventArgs> {
            RoutedEvent::register::<HelpCard, _>("ShowTargetRequested", RoutingStrategies::BUBBLE)
        }
    );

    ferro_routed_event!(
        /// Defines the `StartGuideRequested` event: open a guided workflow for the feature.
        pub fn start_guide_requested_event() -> RoutedEvent<RoutedEventArgs> {
            RoutedEvent::register::<HelpCard, _>("StartGuideRequested", RoutingStrategies::BUBBLE)
        }
    );

    ferro_routed_event!(
        /// Defines the `RelatedTopicRequested` event: one of the related topics was chosen.
        pub fn related_topic_requested_event() -> RoutedEvent<HelpTopicRequestedEventArgs> {
            RoutedEvent::register::<HelpCard, _>("RelatedTopicRequested", RoutingStrategies::BUBBLE)
        }
    );

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: TemplatedControl::construct(),
            title: RefCell::new(String::new()),
            category: RefCell::new(String::new()),
            summary: RefCell::new(String::new()),
            notice: RefCell::new(String::new()),
            has_category: Cell::new(false),
            has_notice: Cell::new(false),
            body: RefCell::new(None),
            buttons: RefCell::new(Vec::new()),
        }
    }

    /// Creates a card without a topic.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The topic the card shows.
    pub fn topic(&self) -> Option<HelpTopic> {
        self.get_value(Self::topic_property())
    }

    pub fn set_topic(&self, value: Option<HelpTopic>) {
        self.set_value(Self::topic_property(), value);
    }

    /// The catalog of the topic. The card reads the titles of related topics from it; without one
    /// it shows their identities.
    pub fn catalog(&self) -> Option<Rc<HelpCatalog>> {
        self.get_value(Self::catalog_property())
    }

    pub fn set_catalog(&self, value: Option<Rc<HelpCatalog>>) {
        self.set_value(Self::catalog_property(), value);
    }

    /// Whether the back button is enabled ([`HelpSession::can_go_back`](crate::HelpSession::can_go_back)).
    pub fn can_go_back(&self) -> bool {
        self.get_value(Self::can_go_back_property())
    }

    pub fn set_can_go_back(&self, value: bool) {
        self.set_value(Self::can_go_back_property(), value);
    }

    /// Whether the forward button is enabled.
    pub fn can_go_forward(&self) -> bool {
        self.get_value(Self::can_go_forward_property())
    }

    pub fn set_can_go_forward(&self, value: bool) {
        self.set_value(Self::can_go_forward_property(), value);
    }

    /// How much of the control the topic explains is visible. A [`HelpOverlay`](crate::HelpOverlay)
    /// sets it on the card it places; anything but `Visible` shows a notice.
    pub fn anchor_visibility(&self) -> HelpAnchorVisibility {
        self.get_value(Self::anchor_visibility_property())
    }

    pub fn set_anchor_visibility(&self, value: HelpAnchorVisibility) {
        self.set_value(Self::anchor_visibility_property(), value);
    }

    /// Whether the card covers part of its control (a viewport too small for both); shows a
    /// notice.
    pub fn overlaps_target(&self) -> bool {
        self.get_value(Self::overlaps_target_property())
    }

    pub fn set_overlaps_target(&self, value: bool) {
        self.set_value(Self::overlaps_target_property(), value);
    }

    /// Whether the Show target button is shown. A host that handles
    /// [`show_target_requested_event`](Self::show_target_requested_event) turns it on.
    pub fn is_show_target_button_visible(&self) -> bool {
        self.get_value(Self::is_show_target_button_visible_property())
    }

    pub fn set_is_show_target_button_visible(&self, value: bool) {
        self.set_value(Self::is_show_target_button_visible_property(), value);
    }

    /// Whether the Start guide button is shown. A host that handles
    /// [`start_guide_requested_event`](Self::start_guide_requested_event) turns it on.
    pub fn is_start_guide_button_visible(&self) -> bool {
        self.get_value(Self::is_start_guide_button_visible_property())
    }

    pub fn set_is_start_guide_button_visible(&self, value: bool) {
        self.set_value(Self::is_start_guide_button_visible_property(), value);
    }

    /// Whether the related topics are listed as buttons.
    pub fn is_related_topics_visible(&self) -> bool {
        self.get_value(Self::is_related_topics_visible_property())
    }

    pub fn set_is_related_topics_visible(&self, value: bool) {
        self.set_value(Self::is_related_topics_visible_property(), value);
    }

    /// The content of the Show target button; the control themes give a default.
    pub fn show_target_button_content(&self) -> Option<BoxedValue> {
        self.get_value(Self::show_target_button_content_property())
    }

    pub fn set_show_target_button_content(&self, value: Option<BoxedValue>) {
        self.set_value(Self::show_target_button_content_property(), value);
    }

    /// The content of the Start guide button; the control themes give a default.
    pub fn start_guide_button_content(&self) -> Option<BoxedValue> {
        self.get_value(Self::start_guide_button_content_property())
    }

    pub fn set_start_guide_button_content(&self, value: Option<BoxedValue>) {
        self.set_value(Self::start_guide_button_content_property(), value);
    }

    /// The heading above the keyboard shortcuts.
    pub fn shortcuts_header(&self) -> String {
        self.get_value(Self::shortcuts_header_property())
    }

    pub fn set_shortcuts_header(&self, value: impl Into<String>) {
        self.set_value(Self::shortcuts_header_property(), value.into());
    }

    /// The heading above the related topics.
    pub fn related_topics_header(&self) -> String {
        self.get_value(Self::related_topics_header_property())
    }

    pub fn set_related_topics_header(&self, value: impl Into<String>) {
        self.set_value(Self::related_topics_header_property(), value.into());
    }

    /// The title of the topic.
    pub fn title(&self) -> String {
        self.title.borrow().clone()
    }

    /// The category of the topic.
    pub fn category(&self) -> String {
        self.category.borrow().clone()
    }

    /// The summary of the topic.
    pub fn summary(&self) -> String {
        self.summary.borrow().clone()
    }

    /// The notice about the visibility of the control of the topic; empty for a visible control.
    pub fn notice(&self) -> String {
        self.notice.borrow().clone()
    }

    /// Whether the topic has a category.
    pub fn has_category(&self) -> bool {
        self.has_category.get()
    }

    /// Whether the card shows a notice.
    pub fn has_notice(&self) -> bool {
        self.has_notice.get()
    }

    /// Raised by the close button and by Escape.
    pub fn close_requested(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Self::close_requested_event(), handler)
    }

    /// Raised by the back button and by Alt+Left.
    pub fn back_requested(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Self::back_requested_event(), handler)
    }

    /// Raised by the forward button and by Alt+Right.
    pub fn forward_requested(
        &self,
        handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static,
    ) -> RoutedEventHandlerToken {
        self.add_handler(Self::forward_requested_event(), handler)
    }

    /// Raised by the Show target button.
    pub fn show_target_requested(
        &self,
        handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static,
    ) -> RoutedEventHandlerToken {
        self.add_handler(Self::show_target_requested_event(), handler)
    }

    /// Raised by the Start guide button.
    pub fn start_guide_requested(
        &self,
        handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static,
    ) -> RoutedEventHandlerToken {
        self.add_handler(Self::start_guide_requested_event(), handler)
    }

    /// Raised when a related topic is chosen.
    pub fn related_topic_requested(
        &self,
        handler: impl Fn(&Interactive, &HelpTopicRequestedEventArgs) + 'static,
    ) -> RoutedEventHandlerToken {
        self.add_handler(Self::related_topic_requested_event(), handler)
    }

    /// The notice of a card whose control has the visibility `visibility`.
    pub(crate) fn notice_for(visibility: HelpAnchorVisibility, overlaps_target: bool, can_show_target: bool) -> &'static str {
        match visibility {
            HelpAnchorVisibility::Missing if can_show_target => {
                "This control is not visible in the current view. Choose Show tool to reveal it."
            }
            HelpAnchorVisibility::Offscreen if can_show_target => {
                "This control is outside the visible area. Choose Show tool to reveal it."
            }
            HelpAnchorVisibility::Missing | HelpAnchorVisibility::Offscreen => {
                "This control is not visible in the current view. You can still read its help here."
            }
            HelpAnchorVisibility::PartiallyVisible => "Only part of this control is visible in the current view.",
            HelpAnchorVisibility::Visible if overlaps_target => {
                "The help card shares space with this control. Close help when you are ready to use it."
            }
            HelpAnchorVisibility::Visible => "",
        }
    }

    fn update_text(&self) {
        let topic = self.topic();
        let (title, category, summary) = topic
            .as_ref()
            .map(|topic| (topic.title.clone(), topic.category.clone(), topic.summary.clone()))
            .unwrap_or_default();
        let notice = if topic.is_some() {
            Self::notice_for(self.anchor_visibility(), self.overlaps_target(), self.is_show_target_button_visible())
        } else {
            ""
        };
        self.set_and_raise(Self::title_property(), &self.title, title);
        self.set_and_raise(Self::category_property(), &self.category, category);
        self.set_and_raise(Self::summary_property(), &self.summary, summary);
        self.set_and_raise(Self::notice_property(), &self.notice, notice.to_owned());
        let has_category = !self.category.borrow().is_empty();
        self.set_and_raise_cell(Self::has_category_property(), &self.has_category, has_category);
        self.set_and_raise_cell(Self::has_notice_property(), &self.has_notice, !notice.is_empty());
    }

    /// Fills the body part with the sections, shortcuts and related topics. The elements carry
    /// the classes `help-heading`, `help-paragraph`, `help-shortcut-keys` and `help-related`, which
    /// the control themes style.
    fn update_body(&self) {
        let Some(body) = self.body.borrow().clone() else { return };
        body.children().clear();
        let Some(topic) = self.topic() else { return };
        let add = |control: Ref<Control>| body.children().add(control);
        for section in &topic.sections {
            if !section.heading.is_empty() {
                add(text(&section.heading, "help-heading"));
            }
            for paragraph in &section.paragraphs {
                add(text(paragraph, "help-paragraph"));
            }
        }
        if !topic.shortcuts.is_empty() {
            add(text(&self.shortcuts_header(), "help-heading"));
            for shortcut in &topic.shortcuts {
                let row = Grid::new();
                if let Ok(columns) = ColumnDefinitions::parse("*,*") {
                    row.set_column_definitions(columns);
                }
                let keys = text(&shortcut.keys, "help-shortcut-keys");
                let description = text(&shortcut.description, "help-paragraph");
                Grid::set_column(&description, 1);
                row.children().add(keys);
                row.children().add(description);
                add(row.upcast());
            }
        }
        if self.is_related_topics_visible() && !topic.related.is_empty() {
            add(text(&self.related_topics_header(), "help-heading"));
            let catalog = self.catalog();
            for id in &topic.related {
                let title = catalog
                    .as_ref()
                    .and_then(|catalog| catalog.get(id))
                    .map(|related| related.title.clone())
                    .unwrap_or_else(|| id.replace(['-', '_'], " "));
                let button = Button::new();
                button.classes().add("help-related");
                button.set_content(Some(Control::boxed(text(&title, "help-related-title"))));
                let weak = self.to_ref().downgrade();
                let id = id.clone();
                let _ = button.click(move |_, args| {
                    if let Some(this) = weak.upgrade() {
                        args.set_handled(true);
                        let event = Self::related_topic_requested_event();
                        this.raise_event(&HelpTopicRequestedEventArgs::new(Some(event), id.clone()));
                    }
                });
                add(button.upcast());
            }
        }
    }
}

fn text(value: &str, class: &str) -> Ref<Control> {
    let block = TextBlock::new();
    block.set_text(Some(value));
    block.set_text_wrapping(TextWrapping::Wrap);
    block.classes().add(class);
    block.upcast()
}
