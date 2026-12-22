//! Markup metadata of the plain (non object-model) classes and of the
//! collections of this crate that markup can name, construct or add to.
//!
//! A collection is a shared handle: the type itself is the handle.

use crate::documents::{Inline, InlineCollection};
use crate::primitives::popup_positioning::{
    CustomPopupPlacement, PopupAnchor, PopupGravity, PopupPositionerConstraintAdjustment,
};
use crate::primitives::CustomPopupPlacementCallbackValue;
use crate::templates::{DataTemplates, IDataTemplate};
use crate::animation::{ColorKeyFrame, DoubleKeyFrame, ObjectKeyFrame, PointKeyFrame, Timeline};
use crate::{
    ItemsSourceView, KeyboardAccelerator, NativeMenuItemBase, Page, StateTriggerBase, SwipeItem, TableViewColumn,
    VisualState, VisualStateGroup, VisualTransition,
};
use ferroui_base::collections::FerroList;
use crate::{
    ColumnDefinition, ColumnDefinitions, Control, Controls, ItemCollection, RowDefinition, RowDefinitions, TrayIcon,
    TrayIcons, WindowIcon,
};
use super::classes::RoutedEventOf;
use crate::ScrollChangedEventArgs;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::interactivity::{IRoutedEventArgs, RoutedEvent};
use ferroui_base::animation::SignedDuration;
use ferroui_base::Vector;
use ferroui_base::ferro_markup_type;
use ferroui_base::metadata::{MarkupDelegate, MarkupType, MarkupTyped};
use ferroui_base::{BoxedValue, Point, Rect, Ref, Size, Thickness, Visual};
use std::cell::RefCell;
use std::rc::Rc;

/// `FerroList<T>.Capacity`.
fn list_capacity<T: Clone>(list: &FerroList<T>) -> i32 {
    i32::try_from(list.capacity()).unwrap_or(i32::MAX)
}

/// The setter of `FerroList<T>.Capacity`: a capacity below the number of
/// items is an error, as in the managed original.
fn set_list_capacity<T: Clone>(list: &FerroList<T>, capacity: i32) -> Result<(), &'static str> {
    match usize::try_from(capacity) {
        Ok(capacity) if capacity >= list.count() => Ok(list.set_capacity(capacity)),
        _ => Err("capacity was less than the current size."),
    }
}

// FerroUI.Controls

ferro_markup_type!(class Controls {
    namespace: "FerroUI.Controls",
    handles: [Controls, Option<Controls>],
    base: FerroList<Ref<Control>>,
    constructors: [() => Controls::new],
    methods: [fn Add(Ref<Control>) => |controls: &Controls, item: Ref<Control>| controls.add(item)],
});

ferro_markup_type!(class RowDefinitions {
    namespace: "FerroUI.Controls",
    handles: [RowDefinitions, Option<RowDefinitions>],
    base: FerroList<Ref<RowDefinition>>,
    parse: RowDefinitions::parse,
    constructors: [
        () => RowDefinitions::new,
        try (String) => |s: String| RowDefinitions::parse(&s),
    ],
    methods: [fn Add(Ref<RowDefinition>) => |definitions: &RowDefinitions, item: Ref<RowDefinition>| definitions.add(item)],
    // Declared on the base class of the definition lists in the managed original.
    attributes: [FerroList(Separators = [",", " "])],
});

ferro_markup_type!(class ColumnDefinitions {
    namespace: "FerroUI.Controls",
    handles: [ColumnDefinitions, Option<ColumnDefinitions>],
    base: FerroList<Ref<ColumnDefinition>>,
    parse: ColumnDefinitions::parse,
    constructors: [
        () => ColumnDefinitions::new,
        try (String) => |s: String| ColumnDefinitions::parse(&s),
    ],
    methods: [
        fn Add(Ref<ColumnDefinition>) =>
            |definitions: &ColumnDefinitions, item: Ref<ColumnDefinition>| definitions.add(item),
    ],
    // Declared on the base class of the definition lists in the managed original.
    attributes: [FerroList(Separators = [",", " "])],
});

ferro_markup_type!(class ItemCollection {
    namespace: "FerroUI.Controls",
    handles: [ItemCollection, Option<ItemCollection>],
    methods: [fn Add(Option<BoxedValue>) -> i32 => |items: &ItemCollection, item: Option<BoxedValue>| items.add(item)],
});

// The tray icons of an application (the value of `TrayIcon.Icons`).
ferro_markup_type!(class TrayIcons {
    namespace: "FerroUI.Controls",
    handles: [Rc<TrayIcons>, Option<Rc<TrayIcons>>],
    this: Rc<TrayIcons>,
    base: FerroList<Ref<TrayIcon>>,
    constructors: [() => TrayIcons::new],
    methods: [fn Add(Ref<TrayIcon>) => |icons: &Rc<TrayIcons>, item: Ref<TrayIcon>| icons.add(item)],
});

ferro_markup_type!(class WindowIcon {
    namespace: "FerroUI.Controls",
    handles: [Rc<WindowIcon>, Option<Rc<WindowIcon>>],
});

/// `ItemsSourceView.Count`: the count does not fit the `int` of markup.
fn items_source_view_count(view: &Rc<ItemsSourceView>) -> Result<i32, &'static str> {
    i32::try_from(view.count()).map_err(|_| "The number of items exceeds the range of Int32.")
}

/// `ItemsSourceView.GetAt`: an index that is not the index of an item is an error.
fn items_source_view_get_at(view: &Rc<ItemsSourceView>, index: i32) -> Result<Option<BoxedValue>, &'static str> {
    match usize::try_from(index) {
        Ok(index) if index < view.count() => Ok(view.get_at(index)),
        _ => Err("Index was out of range. Must be non-negative and less than the size of the collection."),
    }
}

/// `ItemsSourceView.KeyFromIndex`: a source without unique keys, or an index that is not the
/// index of an item, is an error.
fn items_source_view_key_from_index(view: &Rc<ItemsSourceView>, index: i32) -> Result<String, &'static str> {
    if !view.has_key_index_mapping() {
        return Err("The items source does not implement IKeyIndexMapping.");
    }
    match usize::try_from(index) {
        Ok(item) if item < view.count() => Ok(view.key_from_index(index)),
        _ => Err("Argument index is invalid."),
    }
}

/// `ItemsSourceView.IndexFromKey`: a source without unique keys is an error.
fn items_source_view_index_from_key(view: &Rc<ItemsSourceView>, key: String) -> Result<i32, &'static str> {
    if !view.has_key_index_mapping() {
        return Err("The items source does not implement IKeyIndexMapping.");
    }
    Ok(view.index_from_key(&key))
}

// The view of an items source: upstream's public members, with the public constructor and the
// unique keys of WinUI's `ItemsSourceView` (DEVIATIONS.md, Items sources). A view is an
// enumerable itself, so it is assignable to an items source.
ferro_markup_type!(class ItemsSourceView {
    namespace: "FerroUI.Controls",
    handles: [Rc<ItemsSourceView>, Option<Rc<ItemsSourceView>>],
    this: Rc<ItemsSourceView>,
    interfaces: [crate::ItemsSource],
    constructors: [(crate::ItemsSource) => ItemsSourceView::new],
    properties: [
        Count: i32 { try_get: items_source_view_count },
        HasKeyIndexMapping: bool { get: |view: &Rc<ItemsSourceView>| view.has_key_index_mapping() },
    ],
    methods: [
        try fn GetAt(i32) -> Option<BoxedValue> => items_source_view_get_at,
        fn IndexOf(Option<BoxedValue>) -> i32 => |view: &Rc<ItemsSourceView>, item: Option<BoxedValue>| view.index_of(&item),
        try fn KeyFromIndex(i32) -> String => items_source_view_key_from_index,
        try fn IndexFromKey(String) -> i32 => items_source_view_index_from_key,
    ],
});

// FerroUI.Controls.Notifications

/// The setter of `Notification.Expiration`: a negative time span is an error, as a negative
/// delay is upstream when the notification is shown.
fn set_notification_expiration(
    notification: &Rc<crate::notifications::Notification>,
    value: SignedDuration,
) -> Result<(), &'static str> {
    match value.to_duration() {
        Some(expiration) => Ok(notification.set_expiration(expiration)),
        None => Err("The expiration of a notification cannot be negative."),
    }
}

// A notification created in markup (`<Notification Title=".." Message=".."/>`, the content of
// an action that shows it). `OnClick` and `OnClose` are actions, which markup cannot state, and
// are not declared.
ferro_markup_type!(class crate::notifications::Notification as "Notification" {
    namespace: "FerroUI.Controls.Notifications",
    handles: [
        crate::notifications::Notification,
        Rc<crate::notifications::Notification>,
        Option<Rc<crate::notifications::Notification>>
    ],
    this: Rc<crate::notifications::Notification>,
    interfaces: [Rc<dyn crate::notifications::INotification>],
    constructors: [() => crate::notifications::Notification::empty],
    properties: [
        Title: Option<String> {
            get: |n: &Rc<crate::notifications::Notification>| n.title(),
            set: |n: &Rc<crate::notifications::Notification>, value: Option<String>| n.set_title(value)
        },
        Message: Option<String> {
            get: |n: &Rc<crate::notifications::Notification>| n.message(),
            set: |n: &Rc<crate::notifications::Notification>, value: Option<String>| n.set_message(value)
        },
        Type: crate::notifications::NotificationType {
            get: |n: &Rc<crate::notifications::Notification>| n.type_(),
            set: |n: &Rc<crate::notifications::Notification>, value: crate::notifications::NotificationType| n.set_type(value)
        },
        Expiration: SignedDuration {
            get: |n: &Rc<crate::notifications::Notification>| SignedDuration::from(n.expiration()),
            try_set: set_notification_expiration
        },
    ],
    notify_property_changed: crate::notifications::Notification,
});

// FerroUI.Controls.Documents

ferro_markup_type!(class InlineCollection {
    namespace: "FerroUI.Controls.Documents",
    handles: [InlineCollection, Option<InlineCollection>],
    base: FerroList<Ref<Inline>>,
    constructors: [() => InlineCollection::new],
    methods: [
        fn Add(Ref<Inline>) => |inlines: &InlineCollection, inline: Ref<Inline>| inlines.add(inline),
        fn Add(String) => |inlines: &InlineCollection, text: String| inlines.add_text(&text),
        fn Add(Ref<Control>) => |inlines: &InlineCollection, control: Ref<Control>| inlines.add_control(control),
    ],
    attributes: [WhitespaceSignificantCollection],
});

// FerroUI.Controls.Templates

ferro_markup_type!(class DataTemplates {
    namespace: "FerroUI.Controls.Templates",
    handles: [DataTemplates, Option<DataTemplates>],
    base: FerroList<Rc<dyn IDataTemplate>>,
    constructors: [() => DataTemplates::new],
    methods: [
        // A typed template without a data type is an error, as in the managed original.
        try fn Add(Rc<dyn IDataTemplate>) => |templates: &DataTemplates, item: Rc<dyn IDataTemplate>| {
            if item.as_typed_data_template().is_some_and(|typed| typed.data_type().is_none()) {
                return Err(
                    "DataTemplate inside of DataTemplates must have a DataType set. Set DataType property or use \
                     ItemTemplate with single template instead.",
                );
            }
            Ok(templates.add(item))
        },
    ],
});

// FerroUI.Controls.Primitives.PopupPositioning

// The parameters of a custom placement as a method named in markup receives them: one shared
// object, which the method changes (the record of the managed original is a reference type).
ferro_markup_type!(class CustomPopupPlacement {
    namespace: "FerroUI.Controls.Primitives.PopupPositioning",
    handles: [Rc<RefCell<CustomPopupPlacement>>, Option<Rc<RefCell<CustomPopupPlacement>>>],
    this: Rc<RefCell<CustomPopupPlacement>>,
    properties: [
        PopupSize: Size { get: |placement: &Rc<RefCell<CustomPopupPlacement>>| placement.borrow().popup_size() },
        Deflate: Thickness { get: |placement: &Rc<RefCell<CustomPopupPlacement>>| placement.borrow().deflate() },
        Target: Ref<Visual> { get: |placement: &Rc<RefCell<CustomPopupPlacement>>| placement.borrow().target() },
        AnchorRectangle: Rect {
            get: |placement: &Rc<RefCell<CustomPopupPlacement>>| placement.borrow().anchor_rectangle,
            set: |placement: &Rc<RefCell<CustomPopupPlacement>>, value: Rect| placement.borrow_mut().anchor_rectangle = value
        },
        Anchor: PopupAnchor {
            get: |placement: &Rc<RefCell<CustomPopupPlacement>>| placement.borrow().anchor(),
            set: |placement: &Rc<RefCell<CustomPopupPlacement>>, value: PopupAnchor| placement.borrow_mut().set_anchor(value)
        },
        Gravity: PopupGravity {
            get: |placement: &Rc<RefCell<CustomPopupPlacement>>| placement.borrow().gravity(),
            set: |placement: &Rc<RefCell<CustomPopupPlacement>>, value: PopupGravity| placement.borrow_mut().set_gravity(value)
        },
        ConstraintAdjustment: PopupPositionerConstraintAdjustment {
            get: |placement: &Rc<RefCell<CustomPopupPlacement>>| placement.borrow().constraint_adjustment,
            set: |placement: &Rc<RefCell<CustomPopupPlacement>>, value: PopupPositionerConstraintAdjustment| {
                placement.borrow_mut().constraint_adjustment = value
            }
        },
        Offset: Point {
            get: |placement: &Rc<RefCell<CustomPopupPlacement>>| placement.borrow().offset,
            set: |placement: &Rc<RefCell<CustomPopupPlacement>>, value: Point| placement.borrow_mut().offset = value
        },
    ],
});

// The delegate type of the `CustomPopupPlacementCallback` properties: a delegate with one
// `Invoke` method, so that markup accepts the name of a method of the root object with that
// signature as the value of such a property.
ferro_markup_type!(class CustomPopupPlacementCallbackValue as "CustomPopupPlacementCallback" {
    namespace: "FerroUI.Controls.Primitives.PopupPositioning",
    handles: [CustomPopupPlacementCallbackValue, Option<CustomPopupPlacementCallbackValue>],
    base: MarkupDelegate,
    methods: [
        fn Invoke(Rc<RefCell<CustomPopupPlacement>>) =>
            |callback: &CustomPopupPlacementCallbackValue, placement: Rc<RefCell<CustomPopupPlacement>>| {
                (callback.0)(&mut placement.borrow_mut())
            },
    ],
});

/// The callback that calls a method named in markup: the method receives the parameters as
/// one shared object, and what it leaves in them is the placement.
fn custom_popup_placement_callback(method: &MarkupDelegate) -> CustomPopupPlacementCallbackValue {
    let method = method.clone();
    CustomPopupPlacementCallbackValue(Rc::new(move |placement: &mut CustomPopupPlacement| {
        let shared = Rc::new(RefCell::new(placement.clone()));
        method.invoke(&[Some(Rc::new(shared.clone()) as BoxedValue)]);
        *placement = shared.borrow().clone();
    }))
}

// FerroUI.Collections

/// Carries the metadata of the notifying list of items of this crate (the
/// list type belongs to the base crate).
#[doc(hidden)]
pub struct FerroListOf<T>(std::marker::PhantomData<T>);

// The lists the named collections of this crate derive from.

ferro_markup_type!(class FerroListOf<Ref<Control>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<Control>>, Option<FerroList<Ref<Control>>>],
    this: FerroList<Ref<Control>>,
    generic: "FerroList`1" [Ref<Control>],
    constructors: [() => FerroList::<Ref<Control>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<Control>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<Control>) => |list: &FerroList<Ref<Control>>, item: Ref<Control>| list.add(item)],
});

ferro_markup_type!(class FerroListOf<Ref<Inline>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<Inline>>, Option<FerroList<Ref<Inline>>>],
    this: FerroList<Ref<Inline>>,
    generic: "FerroList`1" [Ref<Inline>],
    constructors: [() => FerroList::<Ref<Inline>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<Inline>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<Inline>) => |list: &FerroList<Ref<Inline>>, item: Ref<Inline>| list.add(item)],
});

ferro_markup_type!(class FerroListOf<Rc<dyn IDataTemplate>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Rc<dyn IDataTemplate>>, Option<FerroList<Rc<dyn IDataTemplate>>>],
    this: FerroList<Rc<dyn IDataTemplate>>,
    generic: "FerroList`1" [Rc<dyn IDataTemplate>],
    constructors: [() => FerroList::<Rc<dyn IDataTemplate>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Rc<dyn IDataTemplate>>| list.count() as i32 },
    ],
    methods: [fn Add(Rc<dyn IDataTemplate>) => |list: &FerroList<Rc<dyn IDataTemplate>>, item: Rc<dyn IDataTemplate>| list.add(item)],
});

ferro_markup_type!(class FerroListOf<Ref<RowDefinition>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<RowDefinition>>, Option<FerroList<Ref<RowDefinition>>>],
    this: FerroList<Ref<RowDefinition>>,
    generic: "FerroList`1" [Ref<RowDefinition>],
    constructors: [() => FerroList::<Ref<RowDefinition>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<RowDefinition>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<RowDefinition>) => |list: &FerroList<Ref<RowDefinition>>, item: Ref<RowDefinition>| list.add(item)],
});

ferro_markup_type!(class FerroListOf<Ref<ColumnDefinition>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<ColumnDefinition>>, Option<FerroList<Ref<ColumnDefinition>>>],
    this: FerroList<Ref<ColumnDefinition>>,
    generic: "FerroList`1" [Ref<ColumnDefinition>],
    constructors: [() => FerroList::<Ref<ColumnDefinition>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<ColumnDefinition>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<ColumnDefinition>) => |list: &FerroList<Ref<ColumnDefinition>>, item: Ref<ColumnDefinition>| list.add(item)],
});

ferro_markup_type!(class FerroListOf<Ref<TrayIcon>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<TrayIcon>>, Option<FerroList<Ref<TrayIcon>>>],
    this: FerroList<Ref<TrayIcon>>,
    generic: "FerroList`1" [Ref<TrayIcon>],
    constructors: [() => FerroList::<Ref<TrayIcon>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<TrayIcon>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<TrayIcon>) => |list: &FerroList<Ref<TrayIcon>>, item: Ref<TrayIcon>| list.add(item)],
});

// The commands of a command bar.
ferro_markup_type!(interface dyn crate::ICommandBarElement as "ICommandBarElement" {
    namespace: "FerroUI.Controls",
    handles: [Rc<dyn crate::ICommandBarElement>, Option<Rc<dyn crate::ICommandBarElement>>],
});

ferro_markup_type!(class FerroListOf<Rc<dyn crate::ICommandBarElement>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Rc<dyn crate::ICommandBarElement>>, Option<FerroList<Rc<dyn crate::ICommandBarElement>>>],
    this: FerroList<Rc<dyn crate::ICommandBarElement>>,
    generic: "FerroList`1" [Rc<dyn crate::ICommandBarElement>],
    constructors: [() => FerroList::<Rc<dyn crate::ICommandBarElement>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Rc<dyn crate::ICommandBarElement>>| list.count() as i32 },
    ],
    methods: [
        fn Add(Rc<dyn crate::ICommandBarElement>) =>
            |list: &FerroList<Rc<dyn crate::ICommandBarElement>>, item: Rc<dyn crate::ICommandBarElement>| list.add(item),
    ],
});

// The items of a native menu.
ferro_markup_type!(class FerroListOf<Ref<NativeMenuItemBase>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<NativeMenuItemBase>>, Option<FerroList<Ref<NativeMenuItemBase>>>],
    this: FerroList<Ref<NativeMenuItemBase>>,
    generic: "FerroList`1" [Ref<NativeMenuItemBase>],
    constructors: [() => FerroList::<Ref<NativeMenuItemBase>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<NativeMenuItemBase>>| list.count() as i32 },
    ],
    methods: [
        fn Add(Ref<NativeMenuItemBase>) =>
            |list: &FerroList<Ref<NativeMenuItemBase>>, item: Ref<NativeMenuItemBase>| list.add(item),
    ],
});

// The pages of a multi page (`MultiPage.Pages`).
ferro_markup_type!(class FerroListOf<Ref<Page>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<Page>>, Option<FerroList<Ref<Page>>>],
    this: FerroList<Ref<Page>>,
    generic: "FerroList`1" [Ref<Page>],
    constructors: [() => FerroList::<Ref<Page>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<Page>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<Page>) => |list: &FerroList<Ref<Page>>, item: Ref<Page>| list.add(item)],
});

// The columns of a table view (`TableView.Columns`).
ferro_markup_type!(class FerroListOf<Ref<TableViewColumn>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<TableViewColumn>>, Option<FerroList<Ref<TableViewColumn>>>],
    this: FerroList<Ref<TableViewColumn>>,
    generic: "FerroList`1" [Ref<TableViewColumn>],
    constructors: [() => FerroList::<Ref<TableViewColumn>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<TableViewColumn>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<TableViewColumn>) => |list: &FerroList<Ref<TableViewColumn>>, item: Ref<TableViewColumn>| list.add(item)],
});

// The visual state groups of an element (`VisualStateManager.VisualStateGroups`).
ferro_markup_type!(class FerroListOf<Ref<VisualStateGroup>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<VisualStateGroup>>, Option<FerroList<Ref<VisualStateGroup>>>],
    this: FerroList<Ref<VisualStateGroup>>,
    generic: "FerroList`1" [Ref<VisualStateGroup>],
    constructors: [() => FerroList::<Ref<VisualStateGroup>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<VisualStateGroup>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<VisualStateGroup>) => |list: &FerroList<Ref<VisualStateGroup>>, item: Ref<VisualStateGroup>| list.add(item)],
});

// The states of a visual state group (`VisualStateGroup.States`).
ferro_markup_type!(class FerroListOf<Ref<VisualState>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<VisualState>>, Option<FerroList<Ref<VisualState>>>],
    this: FerroList<Ref<VisualState>>,
    generic: "FerroList`1" [Ref<VisualState>],
    constructors: [() => FerroList::<Ref<VisualState>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<VisualState>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<VisualState>) => |list: &FerroList<Ref<VisualState>>, item: Ref<VisualState>| list.add(item)],
});

// The items of a swipe control side (`SwipeItems`).
ferro_markup_type!(class FerroListOf<Ref<SwipeItem>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<SwipeItem>>, Option<FerroList<Ref<SwipeItem>>>],
    this: FerroList<Ref<SwipeItem>>,
    generic: "FerroList`1" [Ref<SwipeItem>],
    constructors: [() => FerroList::<Ref<SwipeItem>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<SwipeItem>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<SwipeItem>) => |list: &FerroList<Ref<SwipeItem>>, item: Ref<SwipeItem>| list.add(item)],
});

// The keyboard accelerators of a command (`XamlUICommand.KeyboardAccelerators`).
ferro_markup_type!(class FerroListOf<Ref<KeyboardAccelerator>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<KeyboardAccelerator>>, Option<FerroList<Ref<KeyboardAccelerator>>>],
    this: FerroList<Ref<KeyboardAccelerator>>,
    generic: "FerroList`1" [Ref<KeyboardAccelerator>],
    constructors: [() => FerroList::<Ref<KeyboardAccelerator>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<KeyboardAccelerator>>| list.count() as i32 },
    ],
    methods: [
        fn Add(Ref<KeyboardAccelerator>) => |list: &FerroList<Ref<KeyboardAccelerator>>, item: Ref<KeyboardAccelerator>| {
            list.add(item)
        },
    ],
});

// The triggers of a visual state (`VisualState.StateTriggers`).
ferro_markup_type!(class FerroListOf<Ref<StateTriggerBase>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<StateTriggerBase>>, Option<FerroList<Ref<StateTriggerBase>>>],
    this: FerroList<Ref<StateTriggerBase>>,
    generic: "FerroList`1" [Ref<StateTriggerBase>],
    constructors: [() => FerroList::<Ref<StateTriggerBase>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<StateTriggerBase>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<StateTriggerBase>) => |list: &FerroList<Ref<StateTriggerBase>>, item: Ref<StateTriggerBase>| list.add(item)],
});

// The transitions of a visual state group (`VisualStateGroup.Transitions`).
ferro_markup_type!(class FerroListOf<Ref<VisualTransition>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<VisualTransition>>, Option<FerroList<Ref<VisualTransition>>>],
    this: FerroList<Ref<VisualTransition>>,
    generic: "FerroList`1" [Ref<VisualTransition>],
    constructors: [() => FerroList::<Ref<VisualTransition>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<VisualTransition>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<VisualTransition>) => |list: &FerroList<Ref<VisualTransition>>, item: Ref<VisualTransition>| list.add(item)],
});

// The timelines of a storyboard (`Storyboard.Children`).
ferro_markup_type!(class FerroListOf<Ref<Timeline>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<Timeline>>, Option<FerroList<Ref<Timeline>>>],
    this: FerroList<Ref<Timeline>>,
    generic: "FerroList`1" [Ref<Timeline>],
    constructors: [() => FerroList::<Ref<Timeline>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<Timeline>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<Timeline>) => |list: &FerroList<Ref<Timeline>>, item: Ref<Timeline>| list.add(item)],
});

// The group styles of a list view (`ListViewBase.GroupStyle`, #1258).
ferro_markup_type!(class FerroListOf<Ref<crate::GroupStyle>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<crate::GroupStyle>>, Option<FerroList<Ref<crate::GroupStyle>>>],
    this: FerroList<Ref<crate::GroupStyle>>,
    generic: "FerroList`1" [Ref<crate::GroupStyle>],
    constructors: [() => FerroList::<Ref<crate::GroupStyle>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<crate::GroupStyle>>| list.count() as i32 },
    ],
    methods: [
        fn Add(Ref<crate::GroupStyle>) => |list: &FerroList<Ref<crate::GroupStyle>>, item: Ref<crate::GroupStyle>| {
            list.add(item)
        }
    ],
});

// The key frames of a `DoubleAnimationUsingKeyFrames`.
ferro_markup_type!(class FerroListOf<Ref<DoubleKeyFrame>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<DoubleKeyFrame>>, Option<FerroList<Ref<DoubleKeyFrame>>>],
    this: FerroList<Ref<DoubleKeyFrame>>,
    generic: "FerroList`1" [Ref<DoubleKeyFrame>],
    constructors: [() => FerroList::<Ref<DoubleKeyFrame>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<DoubleKeyFrame>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<DoubleKeyFrame>) => |list: &FerroList<Ref<DoubleKeyFrame>>, item: Ref<DoubleKeyFrame>| list.add(item)],
});

// The key frames of a `ColorAnimationUsingKeyFrames`.
ferro_markup_type!(class FerroListOf<Ref<ColorKeyFrame>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<ColorKeyFrame>>, Option<FerroList<Ref<ColorKeyFrame>>>],
    this: FerroList<Ref<ColorKeyFrame>>,
    generic: "FerroList`1" [Ref<ColorKeyFrame>],
    constructors: [() => FerroList::<Ref<ColorKeyFrame>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<ColorKeyFrame>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<ColorKeyFrame>) => |list: &FerroList<Ref<ColorKeyFrame>>, item: Ref<ColorKeyFrame>| list.add(item)],
});

// The key frames of a `PointAnimationUsingKeyFrames`.
ferro_markup_type!(class FerroListOf<Ref<PointKeyFrame>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<PointKeyFrame>>, Option<FerroList<Ref<PointKeyFrame>>>],
    this: FerroList<Ref<PointKeyFrame>>,
    generic: "FerroList`1" [Ref<PointKeyFrame>],
    constructors: [() => FerroList::<Ref<PointKeyFrame>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<PointKeyFrame>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<PointKeyFrame>) => |list: &FerroList<Ref<PointKeyFrame>>, item: Ref<PointKeyFrame>| list.add(item)],
});

// The key frames of an `ObjectAnimationUsingKeyFrames`.
ferro_markup_type!(class FerroListOf<Ref<ObjectKeyFrame>> as "FerroList`1" {
    namespace: "FerroUI.Collections",
    handles: [FerroList<Ref<ObjectKeyFrame>>, Option<FerroList<Ref<ObjectKeyFrame>>>],
    this: FerroList<Ref<ObjectKeyFrame>>,
    generic: "FerroList`1" [Ref<ObjectKeyFrame>],
    constructors: [() => FerroList::<Ref<ObjectKeyFrame>>::new],
    properties: [
        Capacity: i32 { get: list_capacity, try_set: set_list_capacity },
        Count: i32 { get: |list: &FerroList<Ref<ObjectKeyFrame>>| list.count() as i32 },
    ],
    methods: [fn Add(Ref<ObjectKeyFrame>) => |list: &FerroList<Ref<ObjectKeyFrame>>, item: Ref<ObjectKeyFrame>| list.add(item)],
});

// The arguments of `ScrollViewer.ScrollChanged` and the type of its routed event. `classes.rs`
// declares the arguments of the routed events of the classes whose `markup:` part it generates;
// the scroll viewer declares its part in its own file (with its public methods), so the two
// declarations its event needs are written here.

ferro_markup_type!(class RoutedEventOf<ScrollChangedEventArgs> as "RoutedEvent`1" {
    namespace: "FerroUI.Interactivity",
    handles: [RoutedEvent<ScrollChangedEventArgs>, Option<RoutedEvent<ScrollChangedEventArgs>>],
    base: RoutedEvent,
    generic: "RoutedEvent`1" [ScrollChangedEventArgs],
});

/// The arguments of a routed event as the arguments of `ScrollChanged`.
fn scroll_changed_event_args<R>(
    e: &Rc<dyn IRoutedEventArgs>,
    f: impl FnOnce(&ScrollChangedEventArgs) -> R,
) -> Result<R, String> {
    match e
        .query_args(std::any::TypeId::of::<ScrollChangedEventArgs>())
        .and_then(|args| args.downcast_ref::<ScrollChangedEventArgs>())
    {
        Some(args) => Ok(f(args)),
        None => Err(format!("The arguments are not {}.", ferroui_base::type_names::type_name::<ScrollChangedEventArgs>())),
    }
}

ferro_markup_type!(class ScrollChangedEventArgs {
    namespace: "FerroUI.Controls",
    handles: [ScrollChangedEventArgs],
    this: Rc<dyn IRoutedEventArgs>,
    base: Rc<dyn IRoutedEventArgs>,
    properties: [
        ExtentDelta: Vector {
            try_get: |e: &Rc<dyn IRoutedEventArgs>| scroll_changed_event_args(e, |e| e.extent_delta())
        },
        OffsetDelta: Vector {
            try_get: |e: &Rc<dyn IRoutedEventArgs>| scroll_changed_event_args(e, |e| e.offset_delta())
        },
        ViewportDelta: Vector {
            try_get: |e: &Rc<dyn IRoutedEventArgs>| scroll_changed_event_args(e, |e| e.viewport_delta())
        },
    ],
});

/// The types declared in this file.
pub(super) const TYPES: &[&MarkupType] = &[
    <crate::notifications::Notification as MarkupTyped>::MARKUP,
    <RoutedEventOf<ScrollChangedEventArgs> as MarkupTyped>::MARKUP,
    <ScrollChangedEventArgs as MarkupTyped>::MARKUP,
    <dyn crate::ICommandBarElement as MarkupTyped>::MARKUP,
    <FerroListOf<Rc<dyn crate::ICommandBarElement>> as MarkupTyped>::MARKUP,
    <Controls as MarkupTyped>::MARKUP,
    <RowDefinitions as MarkupTyped>::MARKUP,
    <ColumnDefinitions as MarkupTyped>::MARKUP,
    <ItemCollection as MarkupTyped>::MARKUP,
    <TrayIcons as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<TrayIcon>> as MarkupTyped>::MARKUP,
    <WindowIcon as MarkupTyped>::MARKUP,
    <ItemsSourceView as MarkupTyped>::MARKUP,
    <InlineCollection as MarkupTyped>::MARKUP,
    <DataTemplates as MarkupTyped>::MARKUP,
    <CustomPopupPlacement as MarkupTyped>::MARKUP,
    <CustomPopupPlacementCallbackValue as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<Control>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<Inline>> as MarkupTyped>::MARKUP,
    <FerroListOf<Rc<dyn IDataTemplate>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<RowDefinition>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<ColumnDefinition>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<NativeMenuItemBase>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<Page>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<TableViewColumn>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<VisualStateGroup>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<VisualState>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<StateTriggerBase>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<SwipeItem>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<KeyboardAccelerator>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<VisualTransition>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<Timeline>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<crate::GroupStyle>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<DoubleKeyFrame>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<ColorKeyFrame>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<PointKeyFrame>> as MarkupTyped>::MARKUP,
    <FerroListOf<Ref<ObjectKeyFrame>> as MarkupTyped>::MARKUP,
];

/// Registers what the untyped value conversions need of the types of this file that
/// no first use shows: the nullable forms and the casts of the types that members of
/// markup types hold (compiled markup converts a value for such a member before it
/// sets it, and setting it registers nothing). Every other type registers when it is
/// first used ([`ValueTypeRegistration`](ferroui_base::data::core::ValueTypeRegistration)).
pub(super) fn register_value_types() {
    ValueTypes::register_cast::<RoutedEvent<ScrollChangedEventArgs>, RoutedEvent>(|event| event.as_routed_event());
    ValueTypes::register_nullable::<FerroList<Rc<dyn crate::ICommandBarElement>>>();
    ValueTypes::register_nullable::<FerroList<Ref<Control>>>();
    ValueTypes::register_nullable::<FerroList<Ref<Inline>>>();
    ValueTypes::register_nullable::<FerroList<Rc<dyn IDataTemplate>>>();
    ValueTypes::register_nullable::<FerroList<Ref<RowDefinition>>>();
    ValueTypes::register_nullable::<FerroList<Ref<ColumnDefinition>>>();
    ValueTypes::register_nullable::<FerroList<Ref<NativeMenuItemBase>>>();
    ValueTypes::register_nullable::<FerroList<Ref<Page>>>();
    ValueTypes::register_nullable::<FerroList<Ref<TableViewColumn>>>();
    ValueTypes::register_nullable::<FerroList<Ref<VisualStateGroup>>>();
    ValueTypes::register_nullable::<FerroList<Ref<VisualState>>>();
    ValueTypes::register_nullable::<FerroList<Ref<StateTriggerBase>>>();
    ValueTypes::register_nullable::<FerroList<Ref<SwipeItem>>>();
    ValueTypes::register_nullable::<FerroList<Ref<VisualTransition>>>();
    ValueTypes::register_nullable::<FerroList<Ref<Timeline>>>();
    ValueTypes::register_nullable::<FerroList<Ref<crate::GroupStyle>>>();
    ValueTypes::register_nullable::<FerroList<Ref<DoubleKeyFrame>>>();
    ValueTypes::register_nullable::<FerroList<Ref<ColorKeyFrame>>>();
    ValueTypes::register_nullable::<FerroList<Ref<PointKeyFrame>>>();
    ValueTypes::register_nullable::<FerroList<Ref<ObjectKeyFrame>>>();
    ValueTypes::register_nullable::<Rc<RefCell<CustomPopupPlacement>>>();
    // A named collection is the list it derives from: the same list, so that the members
    // of the list (`Capacity`) are reached through the collection.
    // The collection handles of items controls: a property that holds one takes the handle
    // (and null) from an untyped value, and a binding delivers a handle to it.
    ValueTypes::register_nullable::<crate::ItemsSource>();
    // A notification is a reference type, boxed as itself, and a notification of the contract.
    crate::notifications::Notification::ensure_registered();
    crate::ItemsSource::register_binding_conversion::<crate::ItemsSource>();
    // The selected items of a selecting control are a list (upstream `IList`), so an
    // enumerable: the handle shares the list, and a binding delivers it to an items source
    // (`{Binding #list.SelectedItems}` as the items of an action).
    ValueTypes::register_cast::<crate::primitives::SelectedItemsList, crate::ItemsSource>(|list| {
        crate::ItemsSource::from(list.0.clone())
    });
    ValueTypes::register_conversion::<crate::primitives::SelectedItemsList, Option<crate::ItemsSource>>(|list| {
        Some(Some(crate::ItemsSource::from(list.0.clone())))
    });
    // A font collection is a read-only list of font families (`IReadOnlyList<FontFamily>` in
    // the managed original), which a binding delivers to an items source
    // (`{Binding SystemFonts, Source={x:Static FontManager.Current}}`): the items are the
    // font families of the collection.
    crate::ItemsSource::register_binding_conversion_with::<Rc<dyn ferroui_base::media::fonts::IFontCollection>>(|fonts| {
        crate::ItemsSource::from_values(fonts.font_families())
    });
    // A list of untyped items is an enumerable (a list of the runtime library the run-time
    // loader creates for markup, `List<T>` or `ArrayList`): the handle shares the list.
    ValueTypes::register_cast::<Rc<FerroList<Option<BoxedValue>>>, crate::ItemsSource>(|list| {
        crate::ItemsSource::from(list.clone())
    });
    // A vector of untyped values is an enumerable too (the errors of a control, an
    // `IEnumerable<object>` in the managed original, which the template of the errors binds
    // to the items of an items control): the handle holds the items of the vector. The
    // conversions are what a binding delivers the vector with, to the handle and to its
    // nullable form.
    ValueTypes::register_cast::<Vec<BoxedValue>, crate::ItemsSource>(|items| crate::ItemsSource::from(items.clone()));
    ValueTypes::register_conversion::<Vec<BoxedValue>, Option<crate::ItemsSource>>(|items| {
        Some(Some(crate::ItemsSource::from(items.clone())))
    });
    ValueTypes::register_cast::<Vec<Option<BoxedValue>>, crate::ItemsSource>(|items| {
        crate::ItemsSource::from(items.clone())
    });
    ValueTypes::register_conversion::<Vec<Option<BoxedValue>>, Option<crate::ItemsSource>>(|items| {
        Some(Some(crate::ItemsSource::from(items.clone())))
    });
    // A view of an items source is an enumerable too (upstream `ItemsSourceView :
    // IReadOnlyList<object?>`): the handle is the view itself, which an items control then
    // reads through (`ItemsSourceView::get_or_create` returns it as it is).
    ValueTypes::register_nullable::<Rc<ItemsSourceView>>();
    ValueTypes::register_cast::<Rc<ItemsSourceView>, crate::ItemsSource>(|view| crate::ItemsSource::from(view.clone()));
    ValueTypes::register_conversion::<Rc<ItemsSourceView>, Option<crate::ItemsSource>>(|view| {
        Some(Some(crate::ItemsSource::from(view.clone())))
    });
    ValueTypes::register_nullable::<FerroList<Ref<TrayIcon>>>();
}

/// Registers every type of this file that registers when it is first used: what the
/// tables of types (`full-reflection`) register at start-up.
pub(super) fn register_value_type_table() {
    // Registered with the first command otherwise (`commanding_helpers::install`).
    ValueTypes::register_global(crate::ui_command::register_accelerator_list);
    ValueTypes::register_used::<dyn crate::ICommandBarElement>();
    ValueTypes::register_used::<Controls>();
    ValueTypes::register_used::<RowDefinitions>();
    ValueTypes::register_used::<ColumnDefinitions>();
    ValueTypes::register_used::<ItemCollection>();
    ValueTypes::register_used::<InlineCollection>();
    ValueTypes::register_used::<DataTemplates>();
    ValueTypes::register_used::<WindowIcon>();
    ValueTypes::register_used::<CustomPopupPlacementCallbackValue>();
    ValueTypes::register_used::<crate::primitives::SelectedItemsList>();
    ValueTypes::register_used::<TrayIcons>();
}

impl ferroui_base::data::core::ValueTypeRegistration for dyn crate::ICommandBarElement {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<dyn crate::ICommandBarElement>>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for Controls {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Controls>();
        ValueTypes::register_cast::<Controls, FerroList<Ref<Control>>>(|c| (**c).clone());
        // The named collections whose Rust type dereferences to the list: generated code
        // passes a reference to such a collection where a member of the list takes the list.
        ValueTypes::register_deref::<Controls, FerroList<Ref<Control>>>(|c| c);
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for RowDefinitions {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<RowDefinitions>();
        ValueTypes::register_cast::<RowDefinitions, FerroList<Ref<RowDefinition>>>(|c| (***c).clone());
        ValueTypes::register_deref::<RowDefinitions, FerroList<Ref<RowDefinition>>>(|c| c);
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for ColumnDefinitions {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<ColumnDefinitions>();
        ValueTypes::register_cast::<ColumnDefinitions, FerroList<Ref<ColumnDefinition>>>(|c| (***c).clone());
        ValueTypes::register_deref::<ColumnDefinitions, FerroList<Ref<ColumnDefinition>>>(|c| c);
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for ItemCollection {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<ItemCollection>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for InlineCollection {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<InlineCollection>();
        ValueTypes::register_cast::<InlineCollection, FerroList<Ref<Inline>>>(|c| (**c).clone());
        ValueTypes::register_deref::<InlineCollection, FerroList<Ref<Inline>>>(|c| c);
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for DataTemplates {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<DataTemplates>();
        ValueTypes::register_cast::<DataTemplates, FerroList<Rc<dyn IDataTemplate>>>(|c| (**c).clone());
        ValueTypes::register_deref::<DataTemplates, FerroList<Rc<dyn IDataTemplate>>>(|c| c);
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for WindowIcon {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<WindowIcon>>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for CustomPopupPlacementCallbackValue {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<CustomPopupPlacementCallbackValue>();
        // The delegate of a method named in markup is a callback: the value of a
        // `CustomPopupPlacementCallback` property.
        ValueTypes::register_cast::<MarkupDelegate, CustomPopupPlacementCallbackValue>(custom_popup_placement_callback);
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for crate::primitives::SelectedItemsList {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<crate::primitives::SelectedItemsList>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for TrayIcons {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<TrayIcons>>();
        ValueTypes::register_cast::<Rc<TrayIcons>, FerroList<Ref<TrayIcon>>>(|c| (***c).clone());
    }
}

