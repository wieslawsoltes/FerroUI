//! Markup metadata of the contracts of this crate that are types of
//! members markup can set: each is published under the name of the
//! interface of the managed original, with the handle types the members of
//! this port use for it.
//!
//! A contract whose handle does not compare (`PartialEq`) cannot be held in
//! an untyped value yet; it is declared so that the type is known by name.

use crate::chrome::IWindowDrawnDecorationsTemplate;
use crate::primitives::IPopupHost;
use crate::selection::ISelectionModel;
use crate::templates::{
    IControlTemplate, IDataTemplate, IDataTemplateComponent, IDataTemplateSelector, IRecyclingDataTemplate, ITemplateOf,
    ITreeDataTemplate, ITypedDataTemplate,
};
use crate::documents::Inline;
use crate::{Control, Panel};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::ferro_markup_type;
use ferroui_base::metadata::{IAddChild, MarkupType, MarkupTyped};
use ferroui_base::styling::ITemplate;
use ferroui_base::{BoxedValue, Ref};
use std::rc::Rc;

// FerroUI.Metadata

// The instantiations of `IAddChild<T>` for the children of this crate. The
// contract belongs to the base crate, so each is declared on a marker.

/// Carries the metadata of `IAddChild<T>` for a child type of this crate.
#[doc(hidden)]
pub struct AddChildOf<T>(std::marker::PhantomData<T>);

ferro_markup_type!(interface AddChildOf<Ref<Control>> as "IAddChild`1" {
    namespace: "FerroUI.Metadata",
    handles: [Rc<dyn IAddChild<Ref<Control>>>, Option<Rc<dyn IAddChild<Ref<Control>>>>],
    this: Rc<dyn IAddChild<Ref<Control>>>,
    generic: "IAddChild`1" [Ref<Control>],
    methods: [
        fn AddChild(Ref<Control>) => |this: &Rc<dyn IAddChild<Ref<Control>>>, child: Ref<Control>| this.add_child(child),
    ],
});

ferro_markup_type!(interface AddChildOf<Ref<Inline>> as "IAddChild`1" {
    namespace: "FerroUI.Metadata",
    handles: [Rc<dyn IAddChild<Ref<Inline>>>, Option<Rc<dyn IAddChild<Ref<Inline>>>>],
    this: Rc<dyn IAddChild<Ref<Inline>>>,
    generic: "IAddChild`1" [Ref<Inline>],
    methods: [
        fn AddChild(Ref<Inline>) => |this: &Rc<dyn IAddChild<Ref<Inline>>>, child: Ref<Inline>| this.add_child(child),
    ],
});

// FerroUI.Controls.Templates

ferro_markup_type!(interface dyn IDataTemplate as "IDataTemplate" {
    namespace: "FerroUI.Controls.Templates",
    handles: [Rc<dyn IDataTemplate>, Option<Rc<dyn IDataTemplate>>],
});

// WinUI's `DataTemplateSelector` contract; the class is `DataTemplateSelector`.
ferro_markup_type!(interface dyn IDataTemplateSelector as "IDataTemplateSelector" {
    namespace: "FerroUI.Controls.Templates",
    handles: [Rc<dyn IDataTemplateSelector>, Option<Rc<dyn IDataTemplateSelector>>],
    this: Rc<dyn IDataTemplateSelector>,
    methods: [
        try fn SelectTemplate(Option<BoxedValue>) -> Option<Rc<dyn IDataTemplate>> =>
            |selector: &Rc<dyn IDataTemplateSelector>, item: Option<BoxedValue>| selector.try_select_template(item.as_ref()),
        try fn SelectTemplate(Option<BoxedValue>, Option<Ref<Control>>) -> Option<Rc<dyn IDataTemplate>> =>
            |selector: &Rc<dyn IDataTemplateSelector>, item: Option<BoxedValue>, container: Option<Ref<Control>>| {
                selector.try_select_template_with_container(item.as_ref(), container.as_ref())
            },
    ],
});

ferro_markup_type!(interface dyn ITreeDataTemplate as "ITreeDataTemplate" {
    namespace: "FerroUI.Controls.Templates",
    handles: [Rc<dyn ITreeDataTemplate>, Option<Rc<dyn ITreeDataTemplate>>],
    interfaces: [Rc<dyn IDataTemplate>],
});

ferro_markup_type!(interface dyn IRecyclingDataTemplate as "IRecyclingDataTemplate" {
    namespace: "FerroUI.Controls.Templates",
    handles: [Rc<dyn IRecyclingDataTemplate>, Option<Rc<dyn IRecyclingDataTemplate>>],
    interfaces: [Rc<dyn IDataTemplate>],
});

// `DataType` (with `[DataType]`) is left out: the port identifies the type by a
// `TypeId`, and a type-typed member is published as a runtime type only.
ferro_markup_type!(interface dyn ITypedDataTemplate as "ITypedDataTemplate" {
    namespace: "FerroUI.Controls.Templates",
    handles: [Rc<dyn ITypedDataTemplate>, Option<Rc<dyn ITypedDataTemplate>>],
    interfaces: [Rc<dyn IDataTemplate>],
});

// The phasing contract of a template instance (WinUI's `IDataTemplateComponent`), moved here from
// `ferroui-controls-repeater`, which drives it and re-exports it.
ferro_markup_type!(interface dyn IDataTemplateComponent as "IDataTemplateComponent" {
    namespace: "FerroUI.Controls.Templates",
    handles: [Rc<dyn IDataTemplateComponent>, Option<Rc<dyn IDataTemplateComponent>>],
    this: Rc<dyn IDataTemplateComponent>,
    methods: [
        fn ProcessBindings(Option<BoxedValue>, i32, i32) -> i32 =>
            |component: &Rc<dyn IDataTemplateComponent>, data: Option<BoxedValue>, index: i32, phase: i32| component.process_bindings(data, index, phase),
        fn Recycle() => |component: &Rc<dyn IDataTemplateComponent>| component.recycle(),
    ],
});

ferro_markup_type!(interface dyn IControlTemplate as "IControlTemplate" {
    namespace: "FerroUI.Controls.Templates",
    handles: [Rc<dyn IControlTemplate>, Option<Rc<dyn IControlTemplate>>],
    attributes: [ControlTemplateScope],
});

// The instantiations of `ITemplate<TControl>` that are types of properties.

ferro_markup_type!(interface dyn ITemplateOf<Option<Ref<Control>>> as "ITemplate`1" {
    namespace: "FerroUI.Controls",
    handles: [Rc<dyn ITemplateOf<Option<Ref<Control>>>>, Option<Rc<dyn ITemplateOf<Option<Ref<Control>>>>>],
    interfaces: [Rc<dyn ITemplate>],
    generic: "ITemplate`1" [Option<Ref<Control>>],
});

ferro_markup_type!(interface dyn ITemplateOf<Ref<Control>> as "ITemplate`1" {
    namespace: "FerroUI.Controls",
    handles: [Rc<dyn ITemplateOf<Ref<Control>>>, Option<Rc<dyn ITemplateOf<Ref<Control>>>>],
    interfaces: [Rc<dyn ITemplate>],
    generic: "ITemplate`1" [Ref<Control>],
});

ferro_markup_type!(interface dyn ITemplateOf<Option<Ref<Panel>>> as "ITemplate`1" {
    namespace: "FerroUI.Controls",
    handles: [Rc<dyn ITemplateOf<Option<Ref<Panel>>>>, Option<Rc<dyn ITemplateOf<Option<Ref<Panel>>>>>],
    interfaces: [Rc<dyn ITemplate>],
    generic: "ITemplate`1" [Option<Ref<Panel>>],
});

// FerroUI.Controls.Chrome

ferro_markup_type!(interface dyn IWindowDrawnDecorationsTemplate as "IWindowDrawnDecorationsTemplate" {
    namespace: "FerroUI.Controls.Chrome",
    handles: [Rc<dyn IWindowDrawnDecorationsTemplate>, Option<Rc<dyn IWindowDrawnDecorationsTemplate>>],
    attributes: [ControlTemplateScope],
});

// FerroUI.Controls.Selection

ferro_markup_type!(interface dyn ISelectionModel as "ISelectionModel" {
    namespace: "FerroUI.Controls.Selection",
    handles: [Rc<dyn ISelectionModel>, Option<Rc<dyn ISelectionModel>>],
});

// FerroUI.Controls.Primitives

ferro_markup_type!(interface dyn IPopupHost as "IPopupHost" {
    namespace: "FerroUI.Controls.Primitives",
    handles: [Rc<dyn IPopupHost>, Option<Rc<dyn IPopupHost>>],
});

// System.Collections

// The collection handle of the items controls is the list behind the enumerable of the
// managed original (`IEnumerable? ItemsSource`, whose values are lists: `IList`): a list created
// in markup is assignable to a property that holds the handle, and a binding path indexes it
// (`Items[0]`, the indexer of `IList`) and reads its count (`Count`, a reflection binding).
// Deviation (DEVIATIONS.md, Run-time type system of markup): upstream types the property as
// `IEnumerable` and assigns any enumerable; here the handle is published as `IList`, and a
// collection is cast to it by the cast registered for its type.
ferro_markup_type!(interface crate::ItemsSource as "IList" {
    namespace: "System.Collections",
    handles: [crate::ItemsSource, Option<crate::ItemsSource>],
    this: crate::ItemsSource,
    properties: [
        Count: i32 { try_get: items_source_count },
    ],
    indexers: [
        (i32) -> Option<BoxedValue> { try_get: items_source_item },
    ],
});

/// `IList.Count` of an items source: the count does not fit the `int` of markup.
fn items_source_count(source: &crate::ItemsSource) -> Result<i32, &'static str> {
    i32::try_from(source.count()).map_err(|_| "The number of items exceeds the range of Int32.")
}

/// `IList[index]` of an items source: an index that is not the index of an item is an
/// error, as it is upstream (`ArgumentOutOfRangeException`).
fn items_source_item(source: &crate::ItemsSource, index: i32) -> Result<Option<BoxedValue>, &'static str> {
    match usize::try_from(index) {
        Ok(index) if index < source.count() => Ok(source.get_at(index)),
        _ => Err("Index was out of range. Must be non-negative and less than the size of the collection."),
    }
}

// FerroUI.Controls.Notifications: the data type of the notification templates of the themes.
ferro_markup_type!(interface dyn crate::notifications::INotification as "INotification" {
    namespace: "FerroUI.Controls.Notifications",
    handles: [
        Rc<dyn crate::notifications::INotification>,
        Option<Rc<dyn crate::notifications::INotification>>
    ],
    this: Rc<dyn crate::notifications::INotification>,
    properties: [
        Title: Option<String> { get: |n: &Rc<dyn crate::notifications::INotification>| n.title() },
        Message: Option<String> { get: |n: &Rc<dyn crate::notifications::INotification>| n.message() },
        Type: crate::notifications::NotificationType { get: |n: &Rc<dyn crate::notifications::INotification>| n.type_() },
    ],
});

/// The types declared in this file.
pub(super) const TYPES: &[&MarkupType] = &[
    <dyn crate::notifications::INotification as MarkupTyped>::MARKUP,
    <AddChildOf<Ref<Control>> as MarkupTyped>::MARKUP,
    <AddChildOf<Ref<Inline>> as MarkupTyped>::MARKUP,
    <dyn IDataTemplate as MarkupTyped>::MARKUP,
    <dyn IDataTemplateSelector as MarkupTyped>::MARKUP,
    <dyn ITreeDataTemplate as MarkupTyped>::MARKUP,
    <dyn IRecyclingDataTemplate as MarkupTyped>::MARKUP,
    <dyn ITypedDataTemplate as MarkupTyped>::MARKUP,
    <dyn IDataTemplateComponent as MarkupTyped>::MARKUP,
    <dyn IControlTemplate as MarkupTyped>::MARKUP,
    <dyn ITemplateOf<Option<Ref<Control>>> as MarkupTyped>::MARKUP,
    <dyn ITemplateOf<Ref<Control>> as MarkupTyped>::MARKUP,
    <dyn ITemplateOf<Option<Ref<Panel>>> as MarkupTyped>::MARKUP,
    <dyn IWindowDrawnDecorationsTemplate as MarkupTyped>::MARKUP,
    <dyn ISelectionModel as MarkupTyped>::MARKUP,
    <dyn IPopupHost as MarkupTyped>::MARKUP,
    <crate::ItemsSource as MarkupTyped>::MARKUP,
];

/// Registers what the untyped value conversions need of the types of this file that
/// no first use shows: the nullable forms and the casts of the types that members of
/// markup types hold (compiled markup converts a value for such a member before it
/// sets it, and setting it registers nothing). Every other type registers when it is
/// first used ([`ValueTypeRegistration`](ferroui_base::data::core::ValueTypeRegistration)).
pub(super) fn register_value_types() {
    ValueTypes::register_nullable::<Rc<dyn IAddChild<Ref<Control>>>>();
    ValueTypes::register_nullable::<Rc<dyn IAddChild<Ref<Inline>>>>();
    ValueTypes::register_nullable::<Rc<dyn IDataTemplate>>();
    ValueTypes::register_nullable::<Rc<dyn IDataTemplateSelector>>();
    ValueTypes::register_nullable::<Rc<dyn IDataTemplateComponent>>();
    ValueTypes::register_nullable::<Rc<dyn ITemplateOf<Option<Ref<Control>>>>>();
    ValueTypes::register_cast::<Rc<dyn ITreeDataTemplate>, Rc<dyn IDataTemplate>>(|t| t.clone());
    ValueTypes::register_cast::<Rc<dyn IRecyclingDataTemplate>, Rc<dyn IDataTemplate>>(|t| t.clone());
    ValueTypes::register_cast::<Rc<dyn ITypedDataTemplate>, Rc<dyn IDataTemplate>>(|t| t.clone());
    // A typed template is a template.
    ValueTypes::register_cast::<Rc<dyn ITemplateOf<Option<Ref<Control>>>>, Rc<dyn ITemplate>>(|t| t.clone());
    ValueTypes::register_cast::<Rc<dyn ITemplateOf<Ref<Control>>>, Rc<dyn ITemplate>>(|t| t.clone());
    ValueTypes::register_cast::<Rc<dyn ITemplateOf<Option<Ref<Panel>>>>, Rc<dyn ITemplate>>(|t| t.clone());
}

/// Registers every type of this file that registers when it is first used: what the
/// tables of types (`full-reflection`) register at start-up.
pub(super) fn register_value_type_table() {
    ValueTypes::register_used::<dyn crate::notifications::INotification>();
    ValueTypes::register_used::<dyn IControlTemplate>();
    ValueTypes::register_used::<dyn ITemplateOf<Ref<Control>>>();
    ValueTypes::register_used::<dyn ITemplateOf<Option<Ref<Panel>>>>();
    ValueTypes::register_used::<dyn IWindowDrawnDecorationsTemplate>();
    ValueTypes::register_used::<dyn ISelectionModel>();
    ValueTypes::register_used::<dyn IPopupHost>();
    ValueTypes::register_used::<dyn ITreeDataTemplate>();
    ValueTypes::register_used::<dyn IRecyclingDataTemplate>();
    ValueTypes::register_used::<dyn ITypedDataTemplate>();
}

impl ferroui_base::data::core::ValueTypeRegistration for dyn crate::notifications::INotification {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<dyn crate::notifications::INotification>>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for dyn IControlTemplate {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<dyn IControlTemplate>>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for dyn ITemplateOf<Ref<Control>> {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<dyn ITemplateOf<Ref<Control>>>>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for dyn ITemplateOf<Option<Ref<Panel>>> {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<dyn ITemplateOf<Option<Ref<Panel>>>>>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for dyn IWindowDrawnDecorationsTemplate {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<dyn IWindowDrawnDecorationsTemplate>>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for dyn ISelectionModel {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<dyn ISelectionModel>>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for dyn IPopupHost {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<dyn IPopupHost>>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for dyn ITreeDataTemplate {
    fn register_value_conversions() {
        // The data template contracts derive from the data template.
        ValueTypes::register_nullable::<Rc<dyn ITreeDataTemplate>>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for dyn IRecyclingDataTemplate {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<dyn IRecyclingDataTemplate>>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for dyn ITypedDataTemplate {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<dyn ITypedDataTemplate>>();
    }
}

