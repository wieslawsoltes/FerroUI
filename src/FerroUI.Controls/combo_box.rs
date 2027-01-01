use ferroui_base::media::MediaObjectExt;
use crate::assigned_binding::AssignedBinding;
use crate::generators::RecycleKey;
use crate::metadata::{PseudoClassesAttribute, TemplatePartAttribute};
use crate::primitives::{
    ItemSelectionEventTriggers, Popup, SelectingItemsControl, SelectingItemsControlImpl, SelectingItemsControlImplExt,
    TemplateAppliedEventArgs, TemplatedControlImpl, TextSearch,
};
use crate::shapes::Rectangle;
use crate::templates::{FuncTemplate, IDataTemplate, ITemplateOf};
use crate::utils::BindingEvaluator;
use crate::{
    ComboBoxItem, ContentControl, Control, ControlImpl, ItemsControl, ItemsControlImpl, Panel, PlatformPicker, TextBlock,
    TextBox, VirtualizingStackPanel,
};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::BindingMode;
use ferroui_base::input::navigation::XYFocusHelpers;
use ferroui_base::input::{
    FocusChangedEventArgs, InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyModifiers, KeyboardNavigation,
    NavigationMethod, PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerUpdateKind,
    PointerWheelEventArgs,
};
use ferroui_base::interactivity::{IRoutedEventArgs, InteractiveImpl};
use ferroui_base::layout::{HorizontalAlignment, LayoutableImpl, VerticalAlignment};
use ferroui_base::media::{AlignmentX, FlowDirection, IBrush, Stretch, VisualBrush};
use ferroui_base::platform::{ItemPickRequest, PlatformPickerItem, PlatformPickerKind};
use ferroui_base::reactive::{CompositeDisposable, Disposable, ObservableExt, Subscription};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_property, instantiate, BoxedValue, DirectProperty, FerroObject,
    FerroObjectExtensions, FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Ref, Size,
    StaticType, StyledElement, StyledElementImpl, StyledProperty, StyledPropertyMetadata, StyledPropertyOptions, Visual, VisualImpl,
    VisualImplExt, VisualTreeAttachmentEventArgs,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Resets a flag when dropped.
struct Reset<'a>(&'a Cell<bool>);

impl Drop for Reset<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// The arguments of [`ComboBox::text_submitted`] (WinUI's `ComboBoxTextSubmittedEventArgs`).
pub struct ComboBoxTextSubmittedEventArgs {
    text: String,
    handled: Cell<bool>,
}

impl ComboBoxTextSubmittedEventArgs {
    /// The submitted text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether a handler dealt with the text.
    pub fn handled(&self) -> bool {
        self.handled.get()
    }

    pub fn set_handled(&self, value: bool) {
        self.handled.set(value);
    }
}

/// A drop-down list control.
#[repr(C)]
pub struct ComboBox {
    base: SelectingItemsControl,
    // Not upstream (docs/porting/desktop-performance.md, section 9.107): in a box of its own, so
    // that the class fits a block of 1,024 bytes.
    state: Box<ComboBoxState>,
}

/// What a combo box keeps beside what its base classes keep: its popup and its parts, the editable
/// text and the subscriptions (`ComboBox::state`).
struct ComboBoxState {
    popup: RefCell<Option<Ref<Popup>>>,
    // The subscriptions to the opened and closed events of the popup.
    popup_subscriptions: RefCell<Option<(ferroui_base::reactive::Subscription, ferroui_base::reactive::Subscription)>>,
    selection_box_item: RefCell<Option<BoxedValue>>,
    subscriptions_on_open: CompositeDisposable,
    input_text_box: RefCell<Option<Ref<TextBox>>>,
    text_value_binding_evaluator: RefCell<Option<Ref<BindingEvaluator>>>,
    skip_next_text_changed: Cell<bool>,
    open_focus_method: Cell<Option<NavigationMethod>>,
    restore_focus_method: Cell<Option<NavigationMethod>>,
    drop_down_closed: HandlerList<dyn Fn()>,
    drop_down_opened: HandlerList<dyn Fn()>,
    text_submitted: HandlerList<dyn Fn(&ComboBoxTextSubmittedEventArgs)>,
    /// The custom text last submitted: the same text is not submitted twice.
    last_submitted: RefCell<Option<String>>,
}

ferro_class!(ComboBox: SelectingItemsControl);
ferroui_base::ferro_class_info!(ComboBox { new: ComboBox::new });
ferro_impl_classes!(ComboBox: StyledElementImpl, LayoutableImpl, InteractiveImpl);

#[ferroui_base::ferro_override]
impl ControlImpl for ComboBox {
    fn on_create_automation_peer(this: &Self) -> Ref<crate::automation::peers::AutomationPeer> {
        crate::automation::peers::ComboBoxAutomationPeer::new(this).upcast()
    }
}

ferroui_base::ferro_overrides! { impl FerroObjectImpl for ComboBox {
    // What the handler below compares with. A name added to the handler is added here.
    inherited_reactions: ferroui_base::InheritedReactions::NONE;
    binding_reactions: |property| {
        matches!(
            property.name(),
            "IsKeyboardFocusWithin" | "SelectedItem" | "IsDropDownOpen" | "ItemTemplate"
                | "SelectionBoxItemTemplate" | "IsEditable" | "Text" | "ItemsSource" | "DisplayMemberBinding"
                | "TextBinding"
        )
        .into()
    };

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        let property = change.property();

        // `OnLostFocus`: the focus left the control with a text that is no item.
        if property == InputElement::is_keyboard_focus_within_property().as_property()
            && !this.is_keyboard_focus_within()
            && !this.is_drop_down_open()
        {
            this.commit_editable_text();
        }

        if property == SelectingItemsControl::selected_item_property().as_property() {
            let new_value = change.get_new_value::<Option<BoxedValue>>();
            this.update_selection_box_item(new_value.clone());
            this.try_focus_selected_item();
            this.update_input_text_from_selection(&new_value);
        } else if property == Self::is_drop_down_open_property().as_property() {
            this.pseudo_classes().set(Self::PC_DROPDOWN_OPEN, change.get_new_value::<bool>());
        } else if property == ItemsControl::item_template_property().as_property() {
            this.coerce_value(Self::selection_box_item_template_property().as_property());
        } else if property == Self::selection_box_item_template_property().as_property() {
            this.update_selection_box_item(this.selected_item());
        } else if property == Self::is_editable_property().as_property() && change.get_new_value::<bool>() {
            this.update_input_text_from_selection(&this.selected_item());
        } else if property == Self::text_property().as_property() {
            this.text_changed(change.get_new_value::<Option<String>>());
        } else if property == ItemsControl::items_source_property().as_property() {
            // The base handler deselects the current item (and resets the
            // text) so we want to run the base first, then try to match by
            // text.
            let text = this.text();
            Self::parent_on_property_changed(this, change);
            this.set_current_value(Self::text_property(), text);
            return;
        } else if property == ItemsControl::display_member_binding_property().as_property() {
            this.handle_text_value_binding_value_changed(None, Some(change));
            // The base handler invalidates the cached template: run it
            // before coercing.
            Self::parent_on_property_changed(this, change);
            this.coerce_value(Self::selection_box_item_template_property().as_property());
            return;
        } else if property == TextSearch::text_binding_property().as_property() {
            this.handle_text_value_binding_value_changed(Some(change), None);
        }

        Self::parent_on_property_changed(this, change);
    }
} }

#[ferroui_base::ferro_override]
impl VisualImpl for ComboBox {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        this.update_selection_box_item(this.selected_item());
    }

    fn invalidate_mirror_transform(this: &Self) {
        Self::parent_invalidate_mirror_transform(this);
        this.update_flow_direction();
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for ComboBox {
    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);

        if e.handled() {
            return;
        }

        let alt = e.key_modifiers.contains(KeyModifiers::ALT);

        // `OnKeyDown`: Enter and Tab commit the text of an editable box.
        if this.is_editable() {
            match e.key {
                Key::Enter => {
                    this.commit_editable_text();
                    this.close_drop_down_with_focus(NavigationMethod::Directional);
                    e.set_handled(true);
                    return;
                }
                Key::Tab => this.commit_editable_text(),
                _ => {}
            }
        }

        if (e.key == Key::F4 && !alt) || ((e.key == Key::Down || e.key == Key::Up) && alt) {
            if this.is_drop_down_open() {
                this.close_drop_down_with_focus(NavigationMethod::Directional);
            } else {
                this.state.open_focus_method.set(Some(NavigationMethod::Directional));
                this.open_drop_down();
            }
            e.set_handled(true);
        } else if this.is_drop_down_open() && e.key == Key::Escape {
            this.close_drop_down_with_focus(NavigationMethod::Directional);
            e.set_handled(true);
        } else if !this.is_drop_down_open() && !this.is_editable() && (e.key == Key::Enter || e.key == Key::Space) {
            this.state.open_focus_method.set(Some(NavigationMethod::Directional));
            this.open_drop_down();
            e.set_handled(true);
        } else if this.is_drop_down_open() && e.key == Key::Tab {
            this.set_current_value(Self::is_drop_down_open_property(), false);
        }
        // Ignore key buttons, if they are used for XY focus.
        else if !this.is_drop_down_open() && !XYFocusHelpers::is_allowed_xy_navigation_mode(this, Some(e.key_device_type)) {
            if e.key == Key::Down {
                e.set_handled(this.select_next());
            } else if e.key == Key::Up {
                e.set_handled(this.select_previous());
            }
        }
        // This part of code is needed just to acquire initial focus,
        // subsequent focus navigation will be done by the items control.
        else if this.is_drop_down_open()
            && this.selected_index() < 0
            && this.item_count() > 0
            && (e.key == Key::Up || e.key == Key::Down)
            && this.is_focused()
        {
            let first_child = this
                .presenter()
                .and_then(|presenter| presenter.panel())
                .and_then(|panel| panel.children().snapshot().iter().find(|c| Self::can_focus(c)).cloned());
            if let Some(first_child) = first_child {
                e.set_handled(first_child.focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
            }
        }
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        Self::parent_on_pointer_wheel_changed(this, e);

        if !e.handled() {
            if !this.is_drop_down_open() {
                if this.is_focused() {
                    e.set_handled(if e.delta().y < 0.0 { this.select_next() } else { this.select_previous() });
                }
            } else {
                e.set_handled(true);
            }
        }
    }

    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        if !e.handled() {
            if let Some(source) = e.source().and_then(|source| source.cast::<Visual>()) {
                if this.is_inside_popup(&source) {
                    e.set_handled(true);
                    return;
                }
            }
        }

        this.state.open_focus_method.set(Some(NavigationMethod::Pointer));
        if this.is_drop_down_open() {
            // When a drop-down is open with the pass through of the overlay
            // dismiss event enabled and the control is pressed, close the
            // drop-down.
            this.set_current_value(Self::is_drop_down_open_property(), false);
            e.set_handled(true);
        } else {
            this.pseudo_classes().set(Self::PC_PRESSED, true);
        }
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        Self::parent_on_pointer_capture_lost(this, e);
        this.pseudo_classes().set(Self::PC_PRESSED, false);
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        // If the user clicked in the input text we don't want to open the
        // dropdown.
        let input_text_box = this.state.input_text_box.borrow().clone();
        if let Some(input_text_box) = input_text_box {
            if !e.handled() {
                let styled_source = e.source().and_then(|source| source.cast::<StyledElement>());
                if let Some(styled_source) = styled_source {
                    if styled_source.templated_parent().is_some_and(|parent| parent.ptr_eq(&input_text_box)) {
                        return;
                    }
                }
            }
        }

        if !e.handled() {
            if let Some(source) = e.source().and_then(|source| source.cast::<Visual>()) {
                if !this.is_inside_popup(&source) && this.pseudo_classes().contains(Self::PC_PRESSED) {
                    this.toggle_drop_down();
                    crate::platform::PlatformFeedbackExtensions::perform_feedback(
                        &**this as &InputElement,
                        crate::platform::FeedbackAction::click(),
                    );
                    e.set_handled(true);
                }
            }
        }

        this.pseudo_classes().set(Self::PC_PRESSED, false);
        Self::parent_on_pointer_released(this, e);
    }

    fn on_got_focus(this: &Self, e: &FocusChangedEventArgs) {
        if this.is_editable() {
            let input_text_box = this.state.input_text_box.borrow().clone();
            if let Some(input_text_box) = input_text_box {
                input_text_box.focus_with(e.navigation_method, e.key_modifiers);
                input_text_box.select_all();
            }
        }

        Self::parent_on_got_focus(this, e);
    }
}

#[ferroui_base::ferro_override]
impl TemplatedControlImpl for ComboBox {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        if let Some((opened, closed)) = this.state.popup_subscriptions.take() {
            opened.dispose();
            closed.dispose();
        }

        let popup = e.name_scope().get_as::<Popup>("PART_Popup");

        let weak = this.to_ref().downgrade();
        let opened = popup.opened(move || {
            if let Some(this) = weak.upgrade() {
                this.popup_opened();
            }
        });
        let weak = this.to_ref().downgrade();
        let closed = popup.closed(move || {
            if let Some(this) = weak.upgrade() {
                this.popup_closed();
            }
        });

        *this.state.popup_subscriptions.borrow_mut() = Some((opened, closed));
        *this.state.popup.borrow_mut() = Some(popup);

        let input_text_box = e.name_scope().find_as::<TextBox>("PART_EditableTextBox");
        *this.state.input_text_box.borrow_mut() = input_text_box;
    }
}

#[ferroui_base::ferro_override]
impl ItemsControlImpl for ComboBox {
    fn create_container_for_item_override(
        _this: &Self,
        _item: &Option<BoxedValue>,
        _index: i32,
        _recycle_key: Option<RecycleKey>,
    ) -> Ref<Control> {
        ComboBoxItem::new().upcast()
    }

    fn needs_container_override(this: &Self, item: &Option<BoxedValue>, _index: i32) -> (bool, Option<RecycleKey>) {
        this.needs_container::<ComboBoxItem>(item)
    }
}

#[ferroui_base::ferro_override]
impl SelectingItemsControlImpl for ComboBox {
    fn update_selection_from_event(this: &Self, container: &Ref<Control>, event_args: &dyn IRoutedEventArgs) -> bool {
        if Self::parent_update_selection_from_event(this, container, event_args) {
            if event_args.downcast_ref::<KeyEventArgs>().is_some() {
                this.restore_focus_before_close(NavigationMethod::Directional);
            }
            let popup = this.state.popup.borrow().clone();
            if let Some(popup) = popup {
                popup.close();
            }
            return true;
        }

        false
    }

    fn should_trigger_selection(_this: &Self, selectable: &Visual, event_args: &PointerEventArgs) -> bool {
        ItemSelectionEventTriggers::is_pointer_event_within_bounds(selectable, event_args)
            && matches!(
                event_args.properties().pointer_update_kind,
                PointerUpdateKind::LeftButtonReleased | PointerUpdateKind::RightButtonReleased
            )
            && event_args.routed_event().is_some_and(|event| event == *InputElement::pointer_released_event())
    }
}

impl ComboBox {
    pub(crate) const PC_DROPDOWN_OPEN: &'static str = ":dropdownopen";
    pub(crate) const PC_PRESSED: &'static str = ":pressed";

    /// The named parts expected in the control template.
    pub const TEMPLATE_PARTS: &'static [TemplatePartAttribute] = &[
        TemplatePartAttribute::required("PART_Popup", <Popup as StaticType>::TYPE),
        TemplatePartAttribute::new("PART_EditableTextBox", <TextBox as StaticType>::TYPE),
    ];

    /// The pseudoclasses set by the class.
    pub const PSEUDO_CLASSES: PseudoClassesAttribute =
        PseudoClassesAttribute::new(&[Self::PC_DROPDOWN_OPEN, Self::PC_PRESSED]);
}

ferroui_base::ferro_properties! { impl ComboBox {
    ferro_property!(
        /// Defines the `IsDropDownOpen` property.
        pub fn is_drop_down_open_property() -> StyledProperty<bool> {
            FerroProperty::register::<ComboBox, _>("IsDropDownOpen", false)
        }
    );

    ferro_property!(
        /// Defines the `IsEditable` property.
        pub fn is_editable_property() -> StyledProperty<bool> {
            FerroProperty::register::<ComboBox, _>("IsEditable", false)
        }
    );

    ferro_property!(
        /// Defines the `MaxDropDownHeight` property.
        pub fn max_drop_down_height_property() -> StyledProperty<f64> {
            FerroProperty::register::<ComboBox, _>("MaxDropDownHeight", 200.0)
        }
    );

    ferro_property!(
        /// Defines the `SelectionBoxItem` property.
        pub fn selection_box_item_property() -> DirectProperty<ComboBox, Option<BoxedValue>> {
            FerroProperty::register_direct::<ComboBox, _>("SelectionBoxItem", |o| o.selection_box_item(), None, None)
        }
    );

    ferro_property!(
        /// Defines the `PlaceholderText` property.
        pub fn placeholder_text_property() -> StyledProperty<Option<String>> {
            TextBox::placeholder_text_property().add_owner::<ComboBox>()
        }
    );

    ferro_property!(
        /// Defines the `PlaceholderForeground` property.
        pub fn placeholder_foreground_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            TextBox::placeholder_foreground_property().add_owner::<ComboBox>()
        }
    );

    ferro_property!(
        /// Defines the `HorizontalContentAlignment` property.
        pub fn horizontal_content_alignment_property() -> StyledProperty<HorizontalAlignment> {
            ContentControl::horizontal_content_alignment_property().add_owner::<ComboBox>()
        }
    );

    ferro_property!(
        /// Defines the `VerticalContentAlignment` property.
        pub fn vertical_content_alignment_property() -> StyledProperty<VerticalAlignment> {
            ContentControl::vertical_content_alignment_property().add_owner::<ComboBox>()
        }
    );

    ferro_property!(
        /// Defines the `Text` property.
        pub fn text_property() -> StyledProperty<Option<String>> {
            TextBlock::text_property().add_owner_with::<ComboBox>(
                StyledPropertyMetadata::new(Some(Some(String::new())))
                    .with_default_binding_mode(BindingMode::TwoWay)
                    .with_enable_data_validation(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `SelectionBoxItemTemplate` property.
        pub fn selection_box_item_template_property() -> StyledProperty<Option<Rc<dyn IDataTemplate>>> {
            FerroProperty::register_with::<ComboBox, _>(
                "SelectionBoxItemTemplate",
                StyledPropertyOptions::new(None)
                    .default_binding_mode(BindingMode::TwoWay)
                    .coerce(Self::coerce_selection_box_item_template),
            )
        }
    );
} }

impl ComboBox {
    fn coerce_selection_box_item_template(
        obj: &FerroObject,
        template: Option<Rc<dyn IDataTemplate>>,
    ) -> Option<Rc<dyn IDataTemplate>> {
        if template.is_some() {
            return template;
        }
        if let Some(combo_box) = obj.downcast_ref::<ComboBox>() {
            return combo_box.get_effective_item_template();
        }
        template
    }

    fn static_constructor() {
        // The default value for the `ItemsPanel` property.
        let default_panel: Rc<dyn ITemplateOf<Option<Ref<Panel>>>> =
            FuncTemplate::new(|| Some(VirtualizingStackPanel::new().upcast::<Panel>()));
        ItemsControl::items_panel_property().override_default_value::<ComboBox>(default_panel);
        InputElement::focusable_property().override_default_value::<ComboBox>(true);
        SelectingItemsControl::is_text_search_enabled_property().override_default_value::<ComboBox>(true);
        crate::platform::PlatformFeedback::feedback_type_property()
            .override_default_value::<ComboBox>(crate::platform::FeedbackType::Auto);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: SelectingItemsControl::construct(),
            state: Box::new(ComboBoxState {
                popup: RefCell::new(None),
                popup_subscriptions: RefCell::new(None),
                selection_box_item: RefCell::new(None),
                subscriptions_on_open: CompositeDisposable::new(),
                input_text_box: RefCell::new(None),
                text_value_binding_evaluator: RefCell::new(None),
                skip_next_text_changed: Cell::new(false),
                open_focus_method: Cell::new(None),
                restore_focus_method: Cell::new(None),
                drop_down_closed: HandlerList::new(),
                drop_down_opened: HandlerList::new(),
                text_submitted: HandlerList::new(),
                last_submitted: RefCell::new(None),
            }),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Occurs after the drop-down (popup) list of the [`ComboBox`] closes.
    ///
    /// Dropping the returned guard removes the handler; [`Subscription::detach`] keeps it for the
    /// life of the combo box.
    pub fn drop_down_closed(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.state.drop_down_closed.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.state.drop_down_closed.remove(token);
            }
        }))
    }

    /// Occurs when a text of an editable box that is no item is committed (WinUI's
    /// `TextSubmitted`): with Enter, Tab or by leaving the box.
    pub fn text_submitted(
        &self,
        handler: impl Fn(&ComboBoxTextSubmittedEventArgs) + 'static,
    ) -> Subscription {
        let token = self.state.text_submitted.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.state.text_submitted.remove(token);
            }
        }))
    }

    /// `CommitRevertEditableSearch`: a text that matches an item is already selected; any other
    /// text that is not blank is submitted, once.
    fn commit_editable_text(&self) {
        if !self.is_editable() || self.selected_index() >= 0 {
            self.state.last_submitted.borrow_mut().take();
            return;
        }
        let text = self.text().unwrap_or_default();
        if text.trim().is_empty() {
            self.state.last_submitted.borrow_mut().take();
            return;
        }
        if self.state.last_submitted.borrow().as_deref() == Some(text.as_str()) {
            return;
        }
        *self.state.last_submitted.borrow_mut() = Some(text.clone());
        let args = ComboBoxTextSubmittedEventArgs { text, handled: Cell::new(false) };
        for (_, handler) in self.state.text_submitted.snapshot().iter() {
            handler(&args);
        }
    }

    /// Occurs after the drop-down (popup) list of the [`ComboBox`] opens.
    ///
    /// Dropping the returned guard removes the handler; [`Subscription::detach`] keeps it for the
    /// life of the combo box.
    pub fn drop_down_opened(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.state.drop_down_opened.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.state.drop_down_opened.remove(token);
            }
        }))
    }

    /// Gets or sets a value indicating whether the dropdown is currently
    /// open.
    pub fn is_drop_down_open(&self) -> bool {
        self.get_value(Self::is_drop_down_open_property())
    }

    pub fn set_is_drop_down_open(&self, value: bool) {
        self.set_value(Self::is_drop_down_open_property(), value)
    }

    /// Gets or sets a value indicating whether the control is editable.
    pub fn is_editable(&self) -> bool {
        self.get_value(Self::is_editable_property())
    }

    pub fn set_is_editable(&self, value: bool) {
        self.set_value(Self::is_editable_property(), value)
    }

    /// Gets or sets the maximum height for the dropdown list.
    pub fn max_drop_down_height(&self) -> f64 {
        self.get_value(Self::max_drop_down_height_property())
    }

    pub fn set_max_drop_down_height(&self, value: f64) {
        self.set_value(Self::max_drop_down_height_property(), value)
    }

    /// Gets the item to display as the control's content.
    pub fn selection_box_item(&self) -> Option<BoxedValue> {
        self.state.selection_box_item.borrow().clone()
    }

    /// Sets the item to display as the control's content.
    pub fn set_selection_box_item(&self, value: Option<BoxedValue>) {
        self.set_and_raise(Self::selection_box_item_property(), &self.state.selection_box_item, value);
    }

    /// Gets or sets the placeholder text.
    pub fn placeholder_text(&self) -> Option<String> {
        self.get_value(Self::placeholder_text_property())
    }

    pub fn set_placeholder_text(&self, value: Option<String>) {
        self.set_value(Self::placeholder_text_property(), value)
    }

    /// Gets or sets the brush that renders the placeholder text.
    pub fn placeholder_foreground(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::placeholder_foreground_property())
    }

    pub fn set_placeholder_foreground(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::placeholder_foreground_property(), value)
    }

    /// Gets or sets the horizontal alignment of the content within the
    /// control.
    pub fn horizontal_content_alignment(&self) -> HorizontalAlignment {
        self.get_value(Self::horizontal_content_alignment_property())
    }

    pub fn set_horizontal_content_alignment(&self, value: HorizontalAlignment) {
        self.set_value(Self::horizontal_content_alignment_property(), value)
    }

    /// Gets or sets the vertical alignment of the content within the
    /// control.
    pub fn vertical_content_alignment(&self) -> VerticalAlignment {
        self.get_value(Self::vertical_content_alignment_property())
    }

    pub fn set_vertical_content_alignment(&self, value: VerticalAlignment) {
        self.set_value(Self::vertical_content_alignment_property(), value)
    }

    /// Gets or sets the data template used to display the selected item.
    /// This has a higher priority than the item template if set.
    pub fn selection_box_item_template(&self) -> Option<Rc<dyn IDataTemplate>> {
        self.get_value(Self::selection_box_item_template_property())
    }

    pub fn set_selection_box_item_template(&self, value: Option<Rc<dyn IDataTemplate>>) {
        self.set_value(Self::selection_box_item_template_property(), value)
    }

    /// Gets or sets the text used when the control is editable. Does
    /// nothing if it is not editable.
    pub fn text(&self) -> Option<String> {
        self.get_value(Self::text_property())
    }

    pub fn set_text(&self, value: Option<String>) {
        self.set_value(Self::text_property(), value)
    }

    pub(crate) fn item_focused(&self, drop_down_item: &ComboBoxItem) {
        if self.is_drop_down_open() && drop_down_item.is_focused() && drop_down_item.is_arrange_valid() {
            drop_down_item.bring_into_view();
        }
    }

    /// Whether the popup of the template is open and contains `visual`.
    fn is_inside_popup(&self, visual: &Visual) -> bool {
        let popup = self.state.popup.borrow().clone();
        popup.is_some_and(|popup| popup.is_inside_popup(visual))
    }

    fn popup_closed(&self) {
        self.state.subscriptions_on_open.clear();
        let restore_method = self.state.restore_focus_method.take();

        if self.is_editable() && Self::can_focus(self) {
            if let Some(method) = restore_method {
                self.focus_with(method, KeyModifiers::NONE);
            } else if !self.is_keyboard_focus_within() {
                self.focus();
            }
        } else if let Some(method) = restore_method {
            if !self.is_focused() && Self::can_focus(self) {
                self.focus_with(method, KeyModifiers::NONE);
            }
        }
        self.state.open_focus_method.set(None);

        for (_, handler) in self.state.drop_down_closed.snapshot().iter() {
            handler();
        }
    }

    fn popup_opened(&self) {
        self.try_focus_selected_item();

        self.state.subscriptions_on_open.clear();

        let weak = self.to_ref().downgrade();
        let is_visible_changed = Rc::new(move |is_visible: bool| {
            if let Some(this) = weak.upgrade() {
                this.is_visible_changed(is_visible);
            }
        });

        let subscribe = |object: &FerroObject| {
            let handler = is_visible_changed.clone();
            let subscription = FerroObjectExtensions::get_observable(object, Visual::is_visible_property())
                .subscribe_fn(move |is_visible| handler(is_visible));
            self.state.subscriptions_on_open.add(subscription);
        };

        subscribe(self);

        for parent in self.get_visual_ancestors().filter_map(|ancestor| ancestor.cast::<Control>()) {
            subscribe(&parent);
        }

        self.update_flow_direction();

        for (_, handler) in self.state.drop_down_opened.snapshot().iter() {
            handler();
        }
    }

    fn is_visible_changed(&self, is_visible: bool) {
        if !is_visible && self.is_drop_down_open() {
            self.set_current_value(Self::is_drop_down_open_property(), false);
        }
    }

    fn restore_focus_before_close(&self, method: NavigationMethod) {
        self.state.restore_focus_method.set(Some(method));
        if self.is_editable() {
            if let Some(input_text_box) = self.state.input_text_box.borrow().clone() {
                if Self::can_focus(&input_text_box) {
                    input_text_box.focus_with(method, KeyModifiers::NONE);
                    return;
                }
            }
        }
        if Self::can_focus(self) {
            self.focus_with(method, KeyModifiers::NONE);
        }
    }

    fn close_drop_down_with_focus(&self, method: NavigationMethod) {
        if self.is_drop_down_open() {
            self.restore_focus_before_close(method);
            self.set_current_value(Self::is_drop_down_open_property(), false);
        }
    }

    fn try_focus_selected_item(&self) {
        if !self.is_drop_down_open() {
            return;
        }
        let via_keyboard = match self.state.open_focus_method.get() {
            Some(NavigationMethod::Directional | NavigationMethod::Tab) => true,
            Some(NavigationMethod::Pointer) => false,
            _ => self.classes().contains(":focus-visible"),
        };
        let method = if via_keyboard { NavigationMethod::Directional } else { NavigationMethod::Unspecified };
        let selected_index = self.selected_index();
        if selected_index != -1 {
            self.scroll_into_view(selected_index);
            let container = self.container_from_index(selected_index);

            if let Some(container) = container {
                if Self::can_focus(&container) {
                    container.focus_with(method, KeyModifiers::NONE);
                }
            }
        } else if via_keyboard && !self.is_editable() && self.item_count() > 0 {
            let first = (0..self.item_count())
                .find_map(|index| self.container_from_index(index).filter(|c| Self::can_focus(c)))
                .or_else(|| {
                    self.presenter()
                        .and_then(|presenter| presenter.panel())
                        .and_then(|panel| panel.children().snapshot().iter().find(|c| Self::can_focus(c)).cloned())
                });
            if let Some(first) = first {
                first.focus_with(NavigationMethod::Directional, KeyModifiers::NONE);
            }
        }
    }

    fn can_focus(control: &Control) -> bool {
        control.focusable() && control.is_effectively_enabled() && control.is_visible()
    }

    fn update_selection_box_item(&self, item: Option<BoxedValue>) {
        let mut item = item;

        let content_control =
            item.as_ref().and_then(Control::from_boxed).and_then(|control| control.cast::<ContentControl>());
        if let Some(content_control) = content_control {
            item = content_control.content();
        }

        let Some(item) = item else {
            self.set_selection_box_item(None);
            return;
        };

        if self.selection_box_item_template().is_some() {
            self.set_selection_box_item(Some(item));
        } else if let Some(control) = Control::from_boxed(&item) {
            if self.visual_root().is_some() {
                control.measure(Size::INFINITY);

                let fill = VisualBrush::new();
                fill.set_visual(&control);
                fill.set_stretch(Stretch::None);
                fill.set_alignment_x(AlignmentX::Left);

                let rectangle = Rectangle::new();
                rectangle.set_width(control.desired_size().width);
                rectangle.set_height(control.desired_size().height);
                rectangle.set_fill(Some(fill.into()));

                self.set_selection_box_item(Some(Control::boxed(rectangle)));
            }

            self.update_flow_direction();
        } else {
            self.set_selection_box_item(Some(item));
        }
    }

    fn update_flow_direction(&self) {
        let rectangle = self
            .selection_box_item()
            .as_ref()
            .and_then(Control::from_boxed)
            .and_then(|control| control.cast::<Rectangle>());
        if let Some(rectangle) = rectangle {
            let content = rectangle
                .fill()
                .and_then(|fill| fill.as_object().and_then(|object| object.downcast_ref::<VisualBrush>()?.visual()));
            if let Some(content) = content {
                let flow_direction =
                    content.visual_parent().map_or(FlowDirection::LeftToRight, |parent| parent.flow_direction());
                rectangle.set_flow_direction(flow_direction);
            }
        }
    }

    fn update_input_text_from_selection(&self, item: &Option<BoxedValue>) {
        // If we are modifying the text box which has deselected a value we
        // don't want to update the text box value.
        if self.state.skip_next_text_changed.get() {
            return;
        }
        self.set_current_value(Self::text_property(), Some(self.get_item_text_value(item)));
    }

    fn select_next(&self) -> bool {
        self.move_selection_by(self.selected_index(), 1, self.wrap_selection())
    }

    fn select_previous(&self) -> bool {
        self.move_selection_by(self.selected_index(), -1, self.wrap_selection())
    }

    fn move_selection_by(&self, start_index: i32, step: i32, wrap: bool) -> bool {
        fn is_selectable(o: Option<&FerroObject>) -> bool {
            o.is_none_or(|o| o.get_value(InputElement::is_enabled_property()))
        }

        let count = self.item_count();

        // Every item is inspected at most once, so that nothing to select ends the search.
        let mut i = start_index;
        for _ in 0..count {
            i += step;

            if i < 0 || i >= count {
                if !wrap {
                    return false;
                }
                i = i.rem_euclid(count);
            }

            let item = self.items_view().get_at(i as usize);
            let container = self.container_from_index(i);

            let item_object = item.as_ref().and_then(|value| ValueTypes::as_object(&**value));
            if is_selectable(item_object.as_deref())
                && is_selectable(container.as_deref().map(|control| -> &FerroObject { control }))
            {
                self.set_selected_index(i);
                return true;
            }
        }

        false
    }

    /// Clears the selection.
    pub fn clear(&self) {
        self.set_selected_item(None);
        self.set_selected_index(-1);
    }

    fn handle_text_value_binding_value_changed(
        &self,
        text_search_prop_change: Option<&FerroPropertyChangedEventArgs<'_>>,
        display_member_prop_change: Option<&FerroPropertyChangedEventArgs<'_>>,
    ) {
        let new_binding = |change: Option<&FerroPropertyChangedEventArgs<'_>>| {
            change.and_then(|change| change.get_new_value::<Option<AssignedBinding>>())
        };

        // Prioritise using the text binding of the text search if possible.
        let text_search_binding =
            if text_search_prop_change.is_none() { TextSearch::get_text_binding(self) } else { None };
        let text_value_binding = text_search_binding
            .or_else(|| new_binding(text_search_prop_change))
            .or_else(|| new_binding(display_member_prop_change));

        let evaluator = self.state.text_value_binding_evaluator.borrow().clone();
        let evaluator = match (evaluator, &text_value_binding) {
            (None, binding) => BindingEvaluator::try_create(binding.as_ref()),
            (Some(_), None) => None,
            (Some(evaluator), Some(binding)) => {
                evaluator.update_binding(binding);
                Some(evaluator)
            }
        };
        *self.state.text_value_binding_evaluator.borrow_mut() = evaluator.clone();

        // If the binding is set we want to set the initial value for the
        // selected item so the text box has the correct value.
        if let Some(evaluator) = evaluator {
            let text: BoxedValue = Rc::new(self.get_item_text_value(&self.selected_value()));
            evaluator.set_value(BindingEvaluator::value_property(), Some(text));
        }
    }

    fn text_changed(&self, new_value: Option<String>) {
        if !self.is_editable() || self.state.skip_next_text_changed.get() {
            return;
        }

        let mut selected_idx = -1;
        let mut selected_item = None;
        let count = self.items().count();
        for i in 0..count {
            let item = self.items().get_at(i);
            let item_text = self.get_item_text_value(&item);
            if new_value.as_deref().is_some_and(|new_value| equals_ignore_case(new_value, &item_text)) {
                selected_idx = i as i32;
                selected_item = item;
                break;
            }
        }

        {
            self.state.skip_next_text_changed.set(true);
            let _reset = Reset(&self.state.skip_next_text_changed);
            self.set_selected_index(selected_idx);
            self.set_selected_item(selected_item);
        }

        // When changing the selected index it will set the tab once active
        // element of this control to a combo box item; this will then break
        // tab navigation back into this combo box as it will try to focus
        // the combo box item rather than the combo box or editable text
        // box, so we need to set the tab once active element to null.
        KeyboardNavigation::set_tab_once_active_element(self, None);
    }

    fn get_item_text_value(&self, item: &Option<BoxedValue>) -> String {
        let evaluator = self.state.text_value_binding_evaluator.borrow().clone();
        TextSearch::get_effective_text(item, evaluator.as_ref())
    }

    /// Opens the drop-down closed by user input: the item picker of the platform when it is to be
    /// used (#1852), else the drawn popup.
    fn open_drop_down(&self) {
        if !self.try_show_platform_picker() {
            self.set_current_value(Self::is_drop_down_open_property(), true);
        }
    }

    fn toggle_drop_down(&self) {
        if self.is_drop_down_open() {
            self.set_current_value(Self::is_drop_down_open_property(), false);
        } else {
            self.open_drop_down();
        }
    }

    /// Shows the item picker of the platform in place of the drawn popup (`PlatformPicker`,
    /// #1852): the box is not editable, the platform has a picker and it is to be used, and every
    /// item has a text (an item presented by a template of its own stays drawn). The picked item
    /// is selected; `DropDownOpened` and `DropDownClosed` are raised as for the popup.
    fn try_show_platform_picker(&self) -> bool {
        if self.is_editable() {
            return false;
        }
        let Some(pickers) = PlatformPicker::get_system_picker(self, PlatformPickerKind::Item) else {
            return false;
        };
        let evaluator = self.state.text_value_binding_evaluator.borrow().clone();
        let has_template = self.item_template().is_some();
        let source = self.items();
        let mut items = Vec::with_capacity(source.count());
        for index in 0..source.count() {
            let item = source.get_at(index);
            let Some(text) = Self::platform_item_text(&item, evaluator.as_ref(), has_template) else {
                return false;
            };
            let is_enabled = item.as_ref().and_then(Control::from_boxed).is_none_or(|container| container.is_enabled());
            items.push(PlatformPickerItem { text, is_enabled });
        }
        if items.is_empty() {
            return false;
        }
        let weak = self.to_ref().downgrade();
        let shown = pickers.pick_item(ItemPickRequest {
            anchor: PlatformPicker::anchor(self),
            title: self.placeholder_text().filter(|text| !text.is_empty()),
            items,
            selected_index: usize::try_from(self.selected_index()).ok(),
            completed: Box::new(move |index| {
                let Some(this) = weak.upgrade() else { return };
                if let Some(index) = index.and_then(|index| i32::try_from(index).ok()) {
                    this.set_selected_index(index);
                }
                for (_, handler) in this.state.drop_down_closed.snapshot().iter() {
                    handler();
                }
            }),
        });
        if shown {
            for (_, handler) in self.state.drop_down_opened.snapshot().iter() {
                handler();
            }
        }
        shown
    }

    /// The text of an item for the item picker of the platform, as the text search finds it;
    /// `None` when only a template can present the item.
    fn platform_item_text(
        item: &Option<BoxedValue>,
        evaluator: Option<&Ref<BindingEvaluator>>,
        has_template: bool,
    ) -> Option<String> {
        let value = item.as_ref()?;
        if let Some(object) = ValueTypes::as_object(&**value) {
            if let Some(text) = TextSearch::get_text(&object).filter(|text| !text.is_empty()) {
                return Some(text);
            }
        }
        if let Some(evaluator) = evaluator {
            return evaluator.evaluate_string(item);
        }
        if let Some(container) = Control::from_boxed(value).and_then(|control| control.cast::<ContentControl>()) {
            return container.content().as_ref().and_then(PlatformPicker::text_of);
        }
        if has_template {
            return None;
        }
        PlatformPicker::text_of(value)
    }
}

/// Whether two texts are equal, comparing without regard to case.
fn equals_ignore_case(a: &str, b: &str) -> bool {
    a.chars().flat_map(char::to_uppercase).eq(b.chars().flat_map(char::to_uppercase))
}
