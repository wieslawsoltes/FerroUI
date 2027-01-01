//! The groups of a [`TableView`](crate::TableView) (WinUI's tabular `TableViewGroupInfo`,
//! `TableViewGroupHeader` and `TableViewGroupHeaderToggleRequestedEventArgs`;
//! `docs/porting/winui-controls.md`, section 10.21): a [`TableViewSource`](crate::TableViewSource)
//! that groups its items presents a [`TableViewGroupInfo`] before the items of each group, and the
//! table presents it with a [`TableViewGroupHeader`], the band a click expands or collapses.

use crate::primitives::TemplatedControlImpl;
use crate::{ContentControl, ContentControlImpl, ControlImpl, TableView};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::input::{
    InputElementImpl, InputElementImplExt, Key, KeyEventArgs, MouseButton, PointerCaptureLostEventArgs,
    PointerPressedEventArgs, PointerReleasedEventArgs,
};
use ferroui_base::interactivity::{
    Interactive, InteractiveImpl, RoutedEvent, RoutedEventArgs, RoutedEventHandlerToken, RoutingStrategies,
};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_properties, ferro_routed_event, ferro_routed_event_args,
    instantiate, BoxedValue, DirectProperty, FerroObject, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Ref, StyledElementImpl, StyledProperty, VisualImpl, WeakRef,
};
use std::cell::{Cell, RefCell};

/// A group of a [`TableViewSource`](crate::TableViewSource) that groups its items (WinUI's
/// `TableViewGroupInfo`): the data context of the `GroupHeaderTemplate` of the table. The view
/// updates it in place when it is built again, so a header keeps its bindings.
#[repr(C)]
pub struct TableViewGroupInfo {
    base: FerroObject,
    identity: RefCell<String>,
    key: RefCell<Option<BoxedValue>>,
    item_count: Cell<i32>,
    is_expanded: Cell<bool>,
    is_expandable: Cell<bool>,
    key_text: RefCell<String>,
    item_count_text: RefCell<String>,
}

ferro_class!(TableViewGroupInfo: FerroObject);
ferro_class_info!(TableViewGroupInfo { markup: { namespace: "FerroUI.Controls" } });
ferro_impl_classes!(TableViewGroupInfo: FerroObjectImpl);

ferro_properties! {
    impl TableViewGroupInfo {
        /// Defines the `Key` property: the key of the group.
        pub fn key_property() -> DirectProperty<TableViewGroupInfo, Option<BoxedValue>> {
            FerroProperty::register_direct::<TableViewGroupInfo, _>("Key", |o| o.key(), None, None)
        }

        /// Defines the `ItemCount` property: the number of items of the group.
        pub fn item_count_property() -> DirectProperty<TableViewGroupInfo, i32> {
            FerroProperty::register_direct::<TableViewGroupInfo, _>("ItemCount", |o| o.item_count(), None, 0)
        }

        /// Defines the `Level` property: the nesting level, always `0` (one level of groups).
        pub fn level_property() -> DirectProperty<TableViewGroupInfo, i32> {
            FerroProperty::register_direct::<TableViewGroupInfo, _>("Level", |o| o.level(), None, 0)
        }

        /// Defines the `IsExpanded` property.
        pub fn is_expanded_property() -> DirectProperty<TableViewGroupInfo, bool> {
            FerroProperty::register_direct::<TableViewGroupInfo, _>("IsExpanded", |o| o.is_expanded(), None, true)
        }

        /// Defines the `IsExpandable` property.
        pub fn is_expandable_property() -> DirectProperty<TableViewGroupInfo, bool> {
            FerroProperty::register_direct::<TableViewGroupInfo, _>("IsExpandable", |o| o.is_expandable(), None, true)
        }

        /// Defines the `KeyText` property: the text of the key.
        pub fn key_text_property() -> DirectProperty<TableViewGroupInfo, String> {
            FerroProperty::register_direct::<TableViewGroupInfo, _>("KeyText", |o| o.key_text(), None, String::new())
        }

        /// Defines the `ItemCountText` property: the text of the number of items.
        pub fn item_count_text_property() -> DirectProperty<TableViewGroupInfo, String> {
            FerroProperty::register_direct::<TableViewGroupInfo, _>(
                "ItemCountText",
                |o| o.item_count_text(),
                None,
                String::new(),
            )
        }
    }
}

impl TableViewGroupInfo {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct() -> Self {
        Self {
            base: FerroObject::construct(),
            identity: RefCell::new(String::new()),
            key: RefCell::new(None),
            item_count: Cell::new(0),
            is_expanded: Cell::new(true),
            is_expandable: Cell::new(true),
            key_text: RefCell::new(String::new()),
            item_count_text: RefCell::new(String::new()),
        }
    }

    pub(crate) fn create(identity: String) -> Ref<Self> {
        let this = instantiate(Self::construct());
        *this.identity.borrow_mut() = identity;
        this
    }

    /// The identity of the group: the string that buckets its items.
    pub(crate) fn identity(&self) -> String {
        self.identity.borrow().clone()
    }

    /// Gets the key of the group (WinUI's `Key`).
    pub fn key(&self) -> Option<BoxedValue> {
        self.key.borrow().clone()
    }

    /// Gets the number of items of the group, the filtered ones not counted (WinUI's
    /// `ItemCount`).
    pub fn item_count(&self) -> i32 {
        self.item_count.get()
    }

    /// Gets the nesting level of the group (WinUI's `Level`): `0`, one level of groups.
    pub fn level(&self) -> i32 {
        0
    }

    /// Gets whether the items of the group are presented (WinUI's `IsExpanded`).
    pub fn is_expanded(&self) -> bool {
        self.is_expanded.get()
    }

    /// Gets whether the group can be expanded (WinUI's `IsExpandable`): `false` for a group
    /// without items.
    pub fn is_expandable(&self) -> bool {
        self.is_expandable.get()
    }

    /// Gets the text of the key (WinUI's `KeyText`).
    pub fn key_text(&self) -> String {
        self.key_text.borrow().clone()
    }

    /// Gets the text of the number of items (WinUI's `ItemCountText`).
    pub fn item_count_text(&self) -> String {
        self.item_count_text.borrow().clone()
    }

    /// Updates the group in place when the view is built again, raising the changes.
    pub(crate) fn update(&self, key: Option<BoxedValue>, item_count: usize, is_expanded: bool) {
        let key_text = match &key {
            Some(key) => ValueTypes::try_to_string(&**key).unwrap_or_else(|| ValueTypes::to_display_string(Some(key))),
            None => String::new(),
        };
        let item_count = i32::try_from(item_count).unwrap_or(i32::MAX);
        self.set_and_raise(Self::key_property(), &self.key, key);
        self.set_and_raise(Self::key_text_property(), &self.key_text, key_text);
        self.set_and_raise_cell(Self::item_count_property(), &self.item_count, item_count);
        self.set_and_raise(Self::item_count_text_property(), &self.item_count_text, item_count.to_string());
        self.set_and_raise_cell(Self::is_expanded_property(), &self.is_expanded, is_expanded);
        self.set_and_raise_cell(Self::is_expandable_property(), &self.is_expandable, item_count > 0);
    }

    /// The group an item of a grouped [`TableViewSource`](crate::TableViewSource) holds, if it
    /// is the entry of a group rather than an item of the source.
    pub fn from_item(item: &Option<BoxedValue>) -> Option<Ref<Self>> {
        let item = item.as_ref()?;
        ValueTypes::as_object(&**item)?.cast::<Self>()
    }
}

/// Provides data for the `ToggleRequested` event of a [`TableViewGroupHeader`] (WinUI's
/// `TableViewGroupHeaderToggleRequestedEventArgs`): the key of the group whose header was
/// activated.
#[derive(Clone)]
pub struct TableViewGroupHeaderToggleRequestedEventArgs {
    base: RoutedEventArgs,
    group_key: Option<BoxedValue>,
}

ferro_routed_event_args!(TableViewGroupHeaderToggleRequestedEventArgs: RoutedEventArgs);

impl TableViewGroupHeaderToggleRequestedEventArgs {
    /// Creates args for a routed event and the key of a group.
    pub fn new<T: ?Sized>(routed_event: Option<&RoutedEvent<T>>, group_key: Option<BoxedValue>) -> Self {
        let base = RoutedEventArgs::new();
        base.set_routed_event(routed_event);
        Self { base, group_key }
    }

    /// The key of the group whose header was activated.
    pub fn group_key(&self) -> &Option<BoxedValue> {
        &self.group_key
    }
}

/// The header of a group of a [`TableView`] (WinUI's `TableViewGroupHeader`): a band whose
/// `Content` is the [`TableViewGroupInfo`] and whose `ContentTemplate` is the `GroupHeaderTemplate`
/// of the table. A click on the band, `Enter` or `Space` raise `ToggleRequested`; unless a handler
/// handles it, the group is expanded or collapsed. The themes draw the chevron from the
/// pseudo-classes `:expanded` and `:expandable`.
#[repr(C)]
pub struct TableViewGroupHeader {
    base: ContentControl,
    /// The table the header belongs to while it presents a group: an ancestor, held weakly.
    table_view: RefCell<Option<WeakRef<TableView>>>,
    group: RefCell<Option<Ref<TableViewGroupInfo>>>,
    is_toggle_pressed: Cell<bool>,
}

ferro_class!(TableViewGroupHeader: ContentControl);
ferro_class_info!(TableViewGroupHeader {
    new: TableViewGroupHeader::new,
    markup: {
        namespace: "FerroUI.Controls",
        attributes: [
            TemplatePart("PART_ExpanderGutter", type(Ref<crate::Border>)),
            PseudoClasses(":expanded", ":expandable", ":pressed"),
        ],
    },
});
ferro_impl_classes!(
    TableViewGroupHeader: StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl,
    TemplatedControlImpl,
    ContentControlImpl
);

ferro_properties! {
    impl TableViewGroupHeader {
        /// Defines the `IsExpanded` property.
        pub fn is_expanded_property() -> StyledProperty<bool> {
            FerroProperty::register::<TableViewGroupHeader, _>("IsExpanded", true)
        }

        /// Defines the `IsExpandable` property.
        pub fn is_expandable_property() -> StyledProperty<bool> {
            FerroProperty::register::<TableViewGroupHeader, _>("IsExpandable", true)
        }
    }
}

impl TableViewGroupHeader {
    ferro_routed_event!(
        /// Defines the `ToggleRequested` event: raised when the band is activated.
        pub fn toggle_requested_event() -> RoutedEvent<TableViewGroupHeaderToggleRequestedEventArgs> {
            RoutedEvent::register::<TableViewGroupHeader, _>("ToggleRequested", RoutingStrategies::BUBBLE)
        }
    );
}

#[ferroui_base::ferro_override]
impl FerroObjectImpl for TableViewGroupHeader {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);

        let property = change.property();
        if property == Self::is_expanded_property().as_property() {
            this.pseudo_classes().set(":expanded", this.is_expanded());
        } else if property == Self::is_expandable_property().as_property() {
            this.pseudo_classes().set(":expandable", this.is_expandable());
        }
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for TableViewGroupHeader {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);

        if !e.handled() && e.get_current_point(Some(this)).properties.is_left_button_pressed {
            this.is_toggle_pressed.set(true);
            this.pseudo_classes().set(":pressed", true);
            e.set_handled(true);
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);

        if this.is_toggle_pressed.replace(false) && e.initial_press_mouse_button() == MouseButton::Left {
            this.pseudo_classes().set(":pressed", false);
            e.set_handled(true);

            let position = e.get_position(Some(this));
            let bounds = this.bounds();
            if position.x >= 0.0 && position.y >= 0.0 && position.x <= bounds.width && position.y <= bounds.height {
                this.request_toggle();
            }
        }
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        Self::parent_on_pointer_capture_lost(this, e);

        if this.is_toggle_pressed.replace(false) {
            this.pseudo_classes().set(":pressed", false);
        }
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);

        if !e.handled() && matches!(e.key, Key::Enter | Key::Space) {
            e.set_handled(true);
            this.request_toggle();
        }
    }
}

impl TableViewGroupHeader {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: ContentControl::construct(),
            table_view: RefCell::new(None),
            group: RefCell::new(None),
            is_toggle_pressed: Cell::new(false),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.pseudo_classes().set(":expanded", true);
        this.pseudo_classes().set(":expandable", true);
        this
    }

    /// Gets or sets whether the items of the group are presented (WinUI's `IsExpanded`). The
    /// table sets it from the group.
    pub fn is_expanded(&self) -> bool {
        self.get_value(Self::is_expanded_property())
    }

    pub fn set_is_expanded(&self, value: bool) {
        self.set_value(Self::is_expanded_property(), value)
    }

    /// Gets or sets whether the group can be expanded (WinUI's `IsExpandable`).
    pub fn is_expandable(&self) -> bool {
        self.get_value(Self::is_expandable_property())
    }

    pub fn set_is_expandable(&self, value: bool) {
        self.set_value(Self::is_expandable_property(), value)
    }

    /// Adds a handler of the `ToggleRequested` event.
    pub fn toggle_requested(
        &self,
        handler: impl Fn(&Interactive, &TableViewGroupHeaderToggleRequestedEventArgs) + 'static,
    ) -> RoutedEventHandlerToken {
        self.add_handler(Self::toggle_requested_event(), handler)
    }

    /// The group the header presents.
    pub fn group(&self) -> Option<Ref<TableViewGroupInfo>> {
        self.group.borrow().clone()
    }

    /// Presents `group` for `table_view`, or nothing.
    pub(crate) fn set_group(&self, table_view: Option<&TableView>, group: Option<Ref<TableViewGroupInfo>>) {
        *self.table_view.borrow_mut() = table_view.map(|table_view| table_view.to_ref().downgrade());
        match &group {
            Some(group) => {
                self.set_current_value(Self::is_expanded_property(), group.is_expanded());
                self.set_current_value(Self::is_expandable_property(), group.is_expandable());
            }
            None => {
                self.clear_value(Self::is_expanded_property());
                self.clear_value(Self::is_expandable_property());
            }
        }
        *self.group.borrow_mut() = group;
    }

    /// Raises `ToggleRequested`; unless it is handled, the table expands or collapses the group.
    fn request_toggle(&self) {
        let Some(group) = self.group() else { return };
        if !group.is_expandable() {
            return;
        }
        let args = TableViewGroupHeaderToggleRequestedEventArgs::new(Some(Self::toggle_requested_event()), group.key());
        self.raise_event(&args);
        if args.handled() {
            return;
        }
        let table_view = self.table_view.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(table_view) = table_view {
            table_view.toggle_group(&group);
        }
    }
}
