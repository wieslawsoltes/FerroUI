//! Tests of setters whose value is a binding, ported from the upstream
//! `SetterTests` and `StyleTests` (the tests that need binding descriptions;
//! the others are in `styling/style_tests.rs`).
//!
//! The control library is a separate crate, so the tests use minimal styled
//! element classes in place of the controls used by the upstream tests.

use crate::utilities::CultureInfo;
use super::*;
use crate::data::converters::IValueConverter;
use crate::data::core::{Maybe, Value, ValueType};
use crate::data::model::{Event, INotifyPropertyChanged, Model};
use crate::data::{
    BindingError, BindingMode, BindingPriority, ReflectionBinding, RelativeSource, RelativeSourceMode,
    TemplateBinding,
};
use crate::media::{Brushes, IBrush};
use crate::styling::test_support::{record_values, remove_child, set_child, try_attach, Class1, TestRoot};
use crate::styling::{Selectors, Setter, Style};
use crate::{
    ferro_class, ferro_impl_classes, ferro_model, ferro_property, instantiate, ClassBindingManager, DirectProperty,
    FerroObjectImpl, FerroProperty, Ref, StyledElement, StyledElementImpl, StyledProperty,
};

/// An element with a tag.
#[repr(C)]
pub struct Decorator {
    base: StyledElement,
}

ferro_class!(Decorator: StyledElement);
ferro_impl_classes!(Decorator: FerroObjectImpl, StyledElementImpl);

impl Decorator {
    ferro_property!(pub fn tag_property() -> StyledProperty<Option<BoxedValue>> {
        FerroProperty::register::<Decorator, _>("Tag", None)
    });

    pub fn construct() -> Self {
        Self { base: StyledElement::construct() }
    }

    pub fn new() -> Ref<Self> {
        Self::tag_property();
        instantiate(Self::construct())
    }

    pub fn tag(&self) -> Option<BoxedValue> {
        self.get_value(Self::tag_property())
    }
}

/// A decorator with a background.
#[repr(C)]
pub struct Border {
    base: Decorator,
}

ferro_class!(Border: Decorator);
ferro_impl_classes!(Border: FerroObjectImpl, StyledElementImpl);

impl Border {
    ferro_property!(pub fn background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
        FerroProperty::register::<Border, _>("Background", None)
    });

    pub fn new() -> Ref<Self> {
        Decorator::tag_property();
        Self::background_property();
        instantiate(Self { base: Decorator::construct() })
    }

    pub fn background(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::background_property())
    }

    pub fn set_background(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::background_property(), value)
    }
}

#[repr(C)]
pub struct DirectPropertyClass {
    base: StyledElement,
    foo: RefCell<Option<String>>,
}

ferro_class!(DirectPropertyClass: StyledElement);
ferro_impl_classes!(DirectPropertyClass: FerroObjectImpl, StyledElementImpl);

impl DirectPropertyClass {
    ferro_property!(pub fn foo_property() -> DirectProperty<DirectPropertyClass, Option<String>> {
        FerroProperty::register_direct::<DirectPropertyClass, _>(
            "Foo",
            |o| o.foo(),
            Some(|o, v| o.set_foo(v)),
            None,
        )
    });

    pub fn new() -> Ref<Self> {
        Self::foo_property();
        instantiate(Self { base: StyledElement::construct(), foo: RefCell::new(None) })
    }

    pub fn foo(&self) -> Option<String> {
        self.foo.borrow().clone()
    }

    pub fn set_foo(&self, value: Option<String>) {
        self.set_and_raise(Self::foo_property(), &self.foo, value);
    }
}

/// A view model whose properties do not raise change notifications.
pub struct Data {
    foo: RefCell<Option<String>>,
    bar: RefCell<Option<Rc<dyn IBrush>>>,
    property_changed: Event<str>,
}

impl Data {
    fn new(foo: Option<&str>, bar: Option<Rc<dyn IBrush>>) -> Rc<Self> {
        Model::new_model(Self {
            foo: RefCell::new(foo.map(s)),
            bar: RefCell::new(bar),
            property_changed: Event::new(),
        })
    }

    fn foo(&self) -> Option<String> {
        self.foo.borrow().clone()
    }

    fn bar(&self) -> Option<Rc<dyn IBrush>> {
        self.bar.borrow().clone()
    }

    fn property_changed_subscription_count(&self) -> usize {
        self.property_changed.handler_count()
    }
}

impl INotifyPropertyChanged for Data {
    fn property_changed(&self) -> &Event<str> {
        &self.property_changed
    }
}

ferro_model!(Data, |b| b
    .notify_property_changed()
    .property::<Maybe<String>>("Foo", |o| o.foo(), |o, v| {
        o.foo.replace(v);
    })
    .property::<Maybe<Rc<dyn IBrush>>>("Bar", |o| o.bar(), |o, v| {
        o.bar.replace(v);
    }));

pub struct FooBar {
    foo: String,
    bar: String,
}

ferro_model!(FooBar, |b| b
    .read_only::<Value<String>>("Foo", |o| o.foo.clone())
    .read_only::<Value<String>>("Bar", |o| o.bar.clone()));

struct TestConverter;

impl IValueConverter for TestConverter {
    fn convert(
        &self,
        value: Option<&BoxedValue>,
        _target_type: ValueType,
        _parameter: Option<&BoxedValue>,
        _culture: &CultureInfo,
    ) -> Result<Option<BoxedValue>, BindingError> {
        let value = value.and_then(|v| v.downcast_ref::<String>().cloned()).unwrap_or_default();
        Ok(Some(boxed(value + "bar")))
    }

    fn convert_back(
        &self,
        _value: Option<&BoxedValue>,
        _target_type: ValueType,
        _parameter: Option<&BoxedValue>,
        _culture: &CultureInfo,
    ) -> Result<Option<BoxedValue>, BindingError> {
        panic!("The method or operation is not implemented.");
    }
}

fn red() -> Option<Rc<dyn IBrush>> {
    Some(Brushes::red())
}

fn green() -> Option<Rc<dyn IBrush>> {
    Some(Brushes::green())
}

fn blue() -> Option<Rc<dyn IBrush>> {
    Some(Brushes::blue())
}

fn binding_style<T: crate::ObjectType + crate::Upcast<StyledElement>>(
    class: Option<&str>,
    property: &'static FerroProperty,
    binding: Rc<ReflectionBinding>,
) -> Ref<Style> {
    let selector = Selectors::of_type::<T>();
    let selector = match class {
        Some(class) => selector.class(class),
        None => selector,
    };
    Style::with_setters(selector, [Setter::new_binding_base(property, binding)])
}

fn green_style() -> Ref<Style> {
    Style::with_setters(
        Selectors::of_type::<Border>().class("foo"),
        [Setter::new(Border::background_property(), green())],
    )
}

// --- upstream `SetterTests` ---------------------------------------------------

#[test]
fn does_not_call_converter_convert_back_on_one_way_binding() {
    let control = Decorator::new();
    control.set_name(Some(s("foo")));
    control.classes().add("foo");

    let binding = ReflectionBinding::new("Name").with_mode(BindingMode::OneWay);
    binding.set_converter(Some(Rc::new(TestConverter)));
    binding.set_relative_source(Some(RelativeSource::new(RelativeSourceMode::SelfMode)));

    let style = binding_style::<Decorator>(Some("foo"), Decorator::tag_property().as_property(), binding);

    try_attach(&style, &control, None);

    assert_eq!(control.tag().and_then(|v| v.downcast_ref::<String>().cloned()).as_deref(), Some("foobar"));

    // Issue #1218 caused the converter's `convert_back` to be called here.
    control.classes().remove("foo");
    assert!(control.tag().is_none());
}

#[test]
fn setter_should_apply_binding_without_activator_with_style_priority() {
    let control = Border::new();
    control.set_data_context(Some(boxed(s("foo"))));

    let style =
        binding_style::<Border>(None, Decorator::tag_property().as_property(), ReflectionBinding::empty());

    let raised = Counter::new();
    let r = raised.clone();
    control.property_changed(move |e| {
        assert_eq!(e.property(), Decorator::tag_property().as_property());
        assert_eq!(e.priority(), BindingPriority::Style);
        r.increment();
    }).detach();

    try_attach(&style, &control, None);

    assert_eq!(raised.get(), 1);
}

#[test]
fn setter_should_apply_binding_with_activator_with_style_trigger_priority() {
    let control = Border::new();
    control.classes().add("foo");
    control.set_data_context(Some(boxed(s("foo"))));

    let style =
        binding_style::<Border>(Some("foo"), Decorator::tag_property().as_property(), ReflectionBinding::empty());

    let raised = Counter::new();
    let r = raised.clone();
    control.property_changed(move |e| {
        assert_eq!(e.property(), Decorator::tag_property().as_property());
        assert_eq!(e.priority(), BindingPriority::StyleTrigger);
        r.increment();
    }).detach();

    try_attach(&style, &control, None);

    assert_eq!(raised.get(), 1);
}

#[test]
fn direct_property_setter_with_two_way_binding_should_update_source() {
    let data = Data::new(Some("foo"), None);
    let control = DirectPropertyClass::new();
    control.set_data_context(Some(data.clone()));

    let style = binding_style::<DirectPropertyClass>(
        None,
        DirectPropertyClass::foo_property().as_property(),
        ReflectionBinding::new("Foo").with_mode(BindingMode::TwoWay),
    );

    try_attach(&style, &control, None);
    assert_eq!(control.foo().as_deref(), Some("foo"));

    control.set_foo(Some(s("bar")));
    assert_eq!(data.foo().as_deref(), Some("bar"));
}

#[test]
fn styled_property_setter_with_two_way_binding_should_update_source() {
    let data = Data::new(None, red());
    let control = Border::new();
    control.set_data_context(Some(data.clone()));

    let style = binding_style::<Border>(
        None,
        Border::background_property().as_property(),
        ReflectionBinding::new("Bar").with_mode(BindingMode::TwoWay),
    );

    try_attach(&style, &control, None);
    assert_eq!(control.background(), red());

    control.set_background(green());
    assert_eq!(data.bar(), green());
}

#[test]
fn non_active_styled_property_binding_should_be_unsubscribed() {
    let data = Data::new(None, red());
    let control = Border::new();
    control.set_data_context(Some(data.clone()));

    let style1 =
        binding_style::<Border>(None, Border::background_property().as_property(), ReflectionBinding::new("Bar"));
    let style2 = green_style();

    try_attach(&style1, &control, None);
    try_attach(&style2, &control, None);

    // `style1` is initially active.
    assert_eq!(control.background(), red());
    assert_eq!(data.property_changed_subscription_count(), 1);

    // Activate `style2`.
    control.classes().add("foo");
    assert_eq!(control.background(), green());

    // The binding from `style1` is now inactive and so should be
    // unsubscribed.
    assert_eq!(data.property_changed_subscription_count(), 0);
}

#[test]
fn non_active_styled_property_setter_with_two_way_binding_should_not_update_source() {
    let data = Data::new(None, red());
    let control = Border::new();
    control.set_data_context(Some(data.clone()));

    let style1 = binding_style::<Border>(
        None,
        Border::background_property().as_property(),
        ReflectionBinding::new("Bar").with_mode(BindingMode::TwoWay),
    );
    let style2 = green_style();

    try_attach(&style1, &control, None);
    try_attach(&style2, &control, None);

    // `style1` is initially active.
    assert_eq!(control.background(), red());

    // Activate `style2`.
    control.classes().add("foo");
    assert_eq!(control.background(), green());

    // The two-way binding from `style1` is now inactive and so should not
    // write back to the data context.
    assert_eq!(data.bar(), red());
}

#[test]
fn styled_property_setter_with_two_way_binding_updates_source_when_made_active() {
    let data = Data::new(None, red());
    let control = Border::new();
    control.classes().add("foo");
    control.set_data_context(Some(data.clone()));

    let style1 = binding_style::<Border>(
        None,
        Border::background_property().as_property(),
        ReflectionBinding::new("Bar").with_mode(BindingMode::TwoWay),
    );
    let style2 = green_style();

    try_attach(&style1, &control, None);
    try_attach(&style2, &control, None);

    // `style2` is initially active.
    assert_eq!(control.background(), green());

    // Deactivate `style2`.
    control.classes().remove("foo");
    assert_eq!(control.background(), red());

    // The two-way binding from `style1` is now active and so should write
    // back to the data context.
    control.set_background(blue());
    assert_eq!(data.bar(), blue());
}

// --- upstream `StyleTests` ----------------------------------------------------

#[test]
fn style_with_class_selector_should_update_and_restore_value_with_template_binding() {
    let style = Style::with_setters(
        Selectors::of_type::<Class1>().class("foo"),
        [Setter::new(Class1::foo_property(), s("Foo"))],
    );

    let templated_parent = Class1::new();
    templated_parent.set_foo("unset-foo");
    let target = Class1::new();
    target.set_templated_parent(&templated_parent);
    // A template binding binds with template priority.
    target.bind_binding(Class1::foo_property(), &TemplateBinding::new(Class1::foo_property()));

    try_attach(&style, &target, None);
    assert_eq!(target.foo(), "unset-foo");
    target.classes().add("foo");
    assert_eq!(target.foo(), "Foo");
    target.classes().remove("foo");
    assert_eq!(target.foo(), "unset-foo");
}

fn root_with_two_binding_styles() -> Ref<TestRoot> {
    let root = TestRoot::new();
    root.styles().add(binding_style::<Class1>(
        None,
        Class1::foo_property().as_property(),
        ReflectionBinding::new("Foo"),
    ));
    root.styles().add(binding_style::<Class1>(
        None,
        Class1::foo_property().as_property(),
        ReflectionBinding::new("Bar"),
    ));
    root
}

#[test]
fn inactive_bindings_should_not_be_made_active_during_style_attach() {
    let root = root_with_two_binding_styles();

    let target = Class1::new();
    target.set_data_context(Some(Model::new_model(FooBar { foo: s("Foo"), bar: s("Bar") })));

    let values = record_values(&target, Class1::foo_property());
    set_child(&root, &target);

    assert_eq!(*values.borrow(), vec!["foodefault", "Bar"]);
}

#[test]
fn inactive_bindings_should_not_be_made_active_during_style_detach() {
    let root = root_with_two_binding_styles();

    let target = Class1::new();
    target.set_data_context(Some(Model::new_model(FooBar { foo: s("Foo"), bar: s("Bar") })));

    set_child(&root, &target);

    let values = record_values(&target, Class1::foo_property());
    remove_child(&root, &target);

    assert_eq!(*values.borrow(), vec!["Bar", "foodefault"]);
}

// --- class bindings in setters (specific to this port) ---------------------------

/// The upstream setter rejects a class binding property in a style with an
/// activator; there is no upstream test for it.
#[test]
fn cannot_set_class_binding_property_in_style_with_activator() {
    let control = Border::new();
    control.classes().add("foo");
    control.set_data_context(Some(boxed(true)));

    let style = binding_style::<Border>(
        Some("foo"),
        ClassBindingManager::get_class_property("bar"),
        ReflectionBinding::empty(),
    );

    assert_panics(|| {
        try_attach(&style, &control, None);
    });
}

#[test]
fn can_set_class_binding_property_in_style_without_activator() {
    let control = Border::new();
    control.set_data_context(Some(boxed(true)));

    let style =
        binding_style::<Border>(None, ClassBindingManager::get_class_property("bar"), ReflectionBinding::empty());

    try_attach(&style, &control, None);

    assert!(control.classes().contains("bar"));
}

// --- the binding of a setter is instanced when its value is first asked for ------
//
// Specific to this port: the entry a style frame has for a setter with a
// binding makes the binding expression when the store first asks it for a
// value (`SetterBindingEntry`). The managed original makes the expression
// when the style is attached and starts it at the same moment as here.

/// A binding that counts the expressions made from it.
struct CountingBinding {
    inner: Rc<ReflectionBinding>,
    created: Cell<usize>,
}

impl CountingBinding {
    fn new(inner: Rc<ReflectionBinding>) -> Rc<Self> {
        Rc::new(Self { inner, created: Cell::new(0) })
    }
}

impl crate::data::BindingBase for CountingBinding {
    fn create_instance(
        &self,
        target: &crate::FerroObject,
        target_property: Option<&'static FerroProperty>,
        anchor: Option<&Ref<crate::FerroObject>>,
    ) -> Rc<dyn crate::data::BindingExpressionBase> {
        self.created.set(self.created.get() + 1);
        self.inner.create_instance(target, target_property, anchor)
    }
}

fn counting_style<T: crate::ObjectType + crate::Upcast<StyledElement>>(
    class: Option<&str>,
    property: &'static FerroProperty,
    binding: &Rc<CountingBinding>,
) -> Ref<Style> {
    let selector = Selectors::of_type::<T>();
    let selector = match class {
        Some(class) => selector.class(class),
        None => selector,
    };
    Style::with_setters(selector, [Setter::new_binding_base(property, binding.clone())])
}

#[test]
fn setter_binding_below_the_effective_value_is_not_instanced() {
    let foo = CountingBinding::new(ReflectionBinding::new("Foo"));
    let bar = CountingBinding::new(ReflectionBinding::new("Bar"));
    let root = TestRoot::new();
    root.styles().add(counting_style::<Class1>(None, Class1::foo_property().as_property(), &foo));
    root.styles().add(counting_style::<Class1>(None, Class1::foo_property().as_property(), &bar));

    let target = Class1::new();
    target.set_data_context(Some(Model::new_model(FooBar { foo: s("Foo"), bar: s("Bar") })));
    set_child(&root, &target);

    // The later style has the value; the binding of the earlier one was
    // never asked for a value.
    assert_eq!(target.get_value(Class1::foo_property()), "Bar");
    assert_eq!((foo.created.get(), bar.created.get()), (0, 1));

    remove_child(&root, &target);
    assert_eq!(target.get_value(Class1::foo_property()), "foodefault");
    assert_eq!((foo.created.get(), bar.created.get()), (0, 1));
}

#[test]
fn setter_binding_of_an_inactive_style_is_instanced_when_the_style_becomes_active() {
    let data = Data::new(None, red());
    let control = Border::new();
    control.set_data_context(Some(data.clone()));

    let binding = CountingBinding::new(ReflectionBinding::new("Bar"));
    let style = counting_style::<Border>(Some("foo"), Border::background_property().as_property(), &binding);
    try_attach(&style, &control, None);

    assert_eq!(control.background(), None);
    assert_eq!(binding.created.get(), 0);
    assert_eq!(data.property_changed_subscription_count(), 0);

    control.classes().add("foo");
    assert_eq!(control.background(), red());
    assert_eq!(binding.created.get(), 1);
    assert_eq!(data.property_changed_subscription_count(), 1);

    control.classes().remove("foo");
    assert_eq!(control.background(), None);
    assert_eq!(data.property_changed_subscription_count(), 0);

    // The expression that was made is the one that is started again.
    control.classes().add("foo");
    assert_eq!(control.background(), red());
    assert_eq!(binding.created.get(), 1);
    assert_eq!(data.property_changed_subscription_count(), 1);
}

#[test]
fn setter_binding_below_a_local_value_is_instanced_when_the_local_value_is_cleared() {
    let data = Data::new(None, red());
    let control = Border::new();
    control.set_data_context(Some(data.clone()));
    control.set_background(green());

    let binding = CountingBinding::new(ReflectionBinding::new("Bar"));
    let style = counting_style::<Border>(None, Border::background_property().as_property(), &binding);
    try_attach(&style, &control, None);

    assert_eq!(control.background(), green());
    assert_eq!(binding.created.get(), 0);

    control.clear_value(Border::background_property());
    assert_eq!(control.background(), red());
    assert_eq!(binding.created.get(), 1);
    assert_eq!(data.property_changed_subscription_count(), 1);
}

#[test]
fn setter_binding_follows_its_source_and_replaces_a_current_value() {
    let data = Data::new(None, red());
    let control = Border::new();
    control.set_data_context(Some(data.clone()));

    let binding = CountingBinding::new(ReflectionBinding::new("Bar"));
    let style = counting_style::<Border>(None, Border::background_property().as_property(), &binding);
    try_attach(&style, &control, None);
    assert_eq!(control.background(), red());

    let raised = Counter::new();
    let r = raised.clone();
    control.property_changed(move |e| {
        assert_eq!(e.property(), Border::background_property().as_property());
        r.increment();
    }).detach();

    data.bar.replace(green());
    data.property_changed.raise("Bar");
    assert_eq!(control.background(), green());
    assert_eq!(raised.get(), 1);

    // A current value stands in for the value of the binding until the
    // binding has another one: the change is one of the entry the current
    // value overrides.
    control.set_current_value(Border::background_property(), blue());
    assert_eq!(control.background(), blue());
    data.bar.replace(red());
    data.property_changed.raise("Bar");
    assert_eq!(control.background(), red());
    assert_eq!(binding.created.get(), 1);
}

#[test]
fn setter_binding_expression_is_the_expression_of_the_property() {
    let data = Data::new(None, red());
    let control = Border::new();
    control.set_data_context(Some(data.clone()));

    let binding = CountingBinding::new(ReflectionBinding::new("Bar"));
    let style = counting_style::<Border>(Some("foo"), Border::background_property().as_property(), &binding);
    try_attach(&style, &control, None);

    // The style is not active: the property has no expression, and asking
    // makes none.
    let property = Border::background_property().as_property();
    assert!(crate::data::BindingOperations::get_binding_expression_base(&control, property).is_none());
    assert_eq!(binding.created.get(), 0);

    control.classes().add("foo");
    let first = crate::data::BindingOperations::get_binding_expression_base(&control, property).expect("expression");
    let second = crate::data::BindingOperations::get_binding_expression_base(&control, property).expect("expression");
    assert!(Rc::ptr_eq(&first, &second));
    assert_eq!(first.priority(), BindingPriority::StyleTrigger);
    assert_eq!(binding.created.get(), 1);
}

/// A reference to a resource, which an element looks up itself: an expression is for whoever asks for it.
struct Reference(Rc<CountingBinding>);

impl crate::data::BindingBase for Reference {
    fn create_instance(
        &self,
        target: &crate::FerroObject,
        target_property: Option<&'static FerroProperty>,
        anchor: Option<&Ref<crate::FerroObject>>,
    ) -> Rc<dyn crate::data::BindingExpressionBase> {
        self.0.create_instance(target, target_property, anchor)
    }

    fn is_resource_reference(&self) -> bool {
        true
    }

    fn resolve_resource(
        &self,
        _target: &StyledElement,
        _property: &'static FerroProperty,
        _found: &mut crate::data::ResourceFound,
    ) -> Option<Option<BoxedValue>> {
        Some(Some(FerroProperty::unset_value()))
    }
}

#[test]
fn setter_of_a_resource_has_an_expression_while_it_gives_the_value() {
    let binding = CountingBinding::new(ReflectionBinding::new("Bar"));
    let property = Class1::foo_property().as_property();
    let root = TestRoot::new();
    let setter = Setter::new_binding_base(property, Rc::new(Reference(binding.clone())));
    root.styles().add(Style::with_setters(Selectors::of_type::<Class1>().class("foo"), [setter]));
    let control = Class1::new();
    set_child(&root, &control);
    let expression = || crate::data::BindingOperations::get_binding_expression_base(&control, property);
    assert!(expression().is_none());

    control.classes().add("foo");
    assert_eq!(control.foo(), "foodefault");
    assert_eq!(binding.created.get(), 0);
    let given = expression().expect("expression");
    assert_eq!(given.priority(), BindingPriority::StyleTrigger);
    assert!(given.target_property().is_some_and(|target| target.id() == property.id()));

    control.classes().remove("foo");
    assert!(expression().is_none());
}

/// A resource that is a number of its own for each theme variant and place. It notes whether it was told the theme variant.
#[cfg(not(feature = "language-binding"))]
struct Themed(f64, Rc<std::cell::RefCell<Vec<(f64, bool)>>>);

#[cfg(not(feature = "language-binding"))]
impl crate::data::BindingBase for Themed {
    fn create_instance(
        &self,
        _target: &crate::FerroObject,
        _target_property: Option<&'static FerroProperty>,
        _anchor: Option<&Ref<crate::FerroObject>>,
    ) -> Rc<dyn crate::data::BindingExpressionBase> {
        unreachable!("the element looks it up itself")
    }

    fn is_resource_reference(&self) -> bool {
        true
    }

    fn resolve_resource(
        &self,
        target: &StyledElement,
        _property: &'static FerroProperty,
        found: &mut crate::data::ResourceFound,
    ) -> Option<Option<BoxedValue>> {
        let theme = target.actual_theme_variant();
        self.1.borrow_mut().push((self.0, found.theme.is_some()));
        assert!(found.theme.is_none_or(|known| Some(known) == theme.as_ref()));
        let of_theme = if theme == Some(crate::styling::ThemeVariant::dark()) { 100.0 } else { 0.0 };
        let of_place = if target.is_attached_to_logical_tree() { 10.0 } else { 0.0 };
        Some(Some(Rc::new(self.0 + of_theme + of_place)))
    }
}

/// Each resource of an element is looked up once for a change, for a theme variant that is read once for all of them. Where a handler of one value changes
/// the theme variant, the others are looked up for the one that is there then.
#[cfg(not(feature = "language-binding"))]
#[test]
fn the_resources_of_an_element_are_looked_up_for_its_theme_variant_of_the_moment() {
    use crate::layout::Layoutable;
    use crate::styling::ThemeVariant;
    let looked = Rc::new(std::cell::RefCell::new(Vec::new()));
    let properties = [Layoutable::min_width_property(), Layoutable::min_height_property(), Layoutable::max_width_property()];
    let setters: Vec<_> = (1..).zip(properties).map(|(at, property)| {
        Setter::new_binding_base(property.as_property(), Rc::new(Themed(f64::from(at), looked.clone())))
    }).collect();
    let root = TestRoot::new();
    root.styles().add(Style::with_setters(Selectors::of_type::<Class1>(), setters));
    let control = Class1::new();
    set_child(&root, &control);
    control.apply_styling();
    let variant = ThemeVariant::actual_theme_variant_property();
    let values = || properties.map(|property| control.get_value(property));
    assert_eq!(values(), [11.0, 12.0, 13.0]);
    looked.take();

    root.set_value(variant, Some(ThemeVariant::dark()));
    assert_eq!((values(), looked.take()), ([111.0, 112.0, 113.0], vec![(1.0, true), (2.0, true), (3.0, true)]));

    // The first of them that changes has the theme variant go back.
    let goes_back = control.downgrade();
    let back = control.property_changed_for(properties[0].as_property().id(), move |_| {
        let control = goes_back.upgrade().expect("held by the test");
        if control.actual_theme_variant() == Some(ThemeVariant::light()) {
            control.set_value(ThemeVariant::actual_theme_variant_property(), Some(ThemeVariant::dark()));
        }
    });
    root.set_value(variant, Some(ThemeVariant::light()));
    assert_eq!((control.actual_theme_variant(), values()), (Some(ThemeVariant::dark()), [111.0, 112.0, 113.0]));
    drop(back);
    control.clear_value(variant);
    assert_eq!(values(), [11.0, 12.0, 13.0]);
}

#[test]
fn setter_binding_entry_is_a_small_record() {
    // The entry is what a style attach creates for every setter with a
    // binding, so it stays a fraction of a binding expression.
    assert!(std::mem::size_of::<crate::property_store::SetterBindingEntry>() <= 64);
}

#[test]
fn setter_binding_work_of_styles_that_are_not_evaluated() {
    use crate::diagnostics::perf_counters::{self, PerfCounter as C};

    // A counter check (with the feature `perf-counters`): thirty-two elements
    // that each match an active style, a style below it for the same property
    // and a style that is not active. An entry is made for every setter, and
    // an expression only for the one whose value is the effective one.
    let root = TestRoot::new();
    let binding = |path: &str| -> Rc<dyn crate::data::BindingBase> { ReflectionBinding::new(path) };
    let property = Class1::foo_property().as_property();
    root.styles().add(Style::with_setters(
        Selectors::of_type::<Class1>(),
        [Setter::new_binding_base(property, binding("Foo"))],
    ));
    root.styles().add(Style::with_setters(
        Selectors::of_type::<Class1>(),
        [Setter::new_binding_base(property, binding("Bar"))],
    ));
    root.styles().add(Style::with_setters(
        Selectors::of_type::<Class1>().class("selected"),
        [Setter::new_binding_base(property, binding("Foo"))],
    ));
    let data = Model::new_model(FooBar { foo: s("Foo"), bar: s("Bar") });

    let before = perf_counters::snapshot();
    let targets: Vec<_> = (0..32)
        .map(|_| {
            let target = Class1::new();
            target.set_data_context(Some(data.clone()));
            set_child(&root, &target);
            assert_eq!(target.get_value(Class1::foo_property()), "Bar");
            target
        })
        .collect();
    let counted = perf_counters::snapshot().since(&before);
    if perf_counters::ENABLED {
        assert_eq!(counted.get(C::SetterBindingEntriesCreated), 96);
        assert_eq!(counted.get(C::BindingExpressionsCreated), 32);
        assert_eq!(counted.get(C::BindingExpressionsStarted), 32);
    }

    // The style that becomes active is instanced for the element it becomes
    // active for.
    let before = perf_counters::snapshot();
    targets[0].classes().add("selected");
    assert_eq!(targets[0].get_value(Class1::foo_property()), "Foo");
    let counted = perf_counters::snapshot().since(&before);
    if perf_counters::ENABLED {
        assert_eq!(counted.get(C::SetterBindingEntriesCreated), 0);
        assert_eq!(counted.get(C::BindingExpressionsCreated), 1);
        assert_eq!(counted.get(C::BindingExpressionsStarted), 1);
    }
}
