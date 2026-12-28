//! Port of the upstream `TypedBindingExpressionTests` and of its
//! `Compatibility` part.
//!
//! `Should_Not_Produce_TypedBindingExpression_For_Non_StyledElement_Target`
//! reads the data context of an anchor, as only elements provide one. The
//! `null` run of `OneWay_Binding_Updates_Target_When_Source_Raises_PropertyChanged_For_All_Properties`
//! is the empty-name run (there is no null name). A getter that throws is a
//! getter that returns an error.

use super::*;
use crate::data::converters::FuncValueConverter;
use crate::data::core::plugins::PropertyInfoAccessorFactory;
use crate::data::core::{
    BindingExpression, ClrPropertyInfo, IPropertyInfo, Maybe, TypedBindingExpression, TypedClrPropertyInfo, Value,
    ValueType, ValueTypes,
};
use crate::data::model::{Event, INotifyPropertyChanged, Model};
use crate::data::{
    BindingBase, BindingError, BindingExpressionBase, BindingMode, BindingPriority, CompiledBinding, CompiledBindingPathBuilder,
};
use crate::layout::{Layoutable, LayoutableImpl};
use crate::logging::{ILogSink, LogArea, LogEventLevel, Logger};
use crate::styling::test_support::TestRoot;
use crate::styling::{Selectors, Setter, Style};
use crate::{
    ferro_class, ferro_impl_classes, ferro_model, ferro_property, instantiate, AnyValue, AttachedProperty, DirectProperty,
    FerroObject, FerroObjectImpl, FerroProperty, Ref, StyledElement, StyledElementImpl, StyledProperty,
    StyledPropertyOptions, VisualImpl,
};
use std::any::Any;
use std::fmt::Display;

struct ViewModel {
    string_value: RefCell<Option<String>>,
    double_value: Cell<f64>,
    /// Counts every setter invocation so that tests can assert that the
    /// binding does not write spurious values back to the source. The change
    /// notification is only raised on a real change.
    string_value_set_count: Cell<i32>,
    /// When set, the getter fails so that tests can verify that getter
    /// failures don't escape the binding's property-changed handler.
    throw_on_get: Cell<bool>,
    property_changed: Event<str>,
}

impl ViewModel {
    fn new() -> Rc<Self> {
        Model::new_model(Self {
            string_value: RefCell::new(None),
            double_value: Cell::new(0.0),
            string_value_set_count: Cell::new(0),
            throw_on_get: Cell::new(false),
            property_changed: Event::new(),
        })
    }

    fn with_string(value: &str) -> Rc<Self> {
        let result = Self::new();
        result.set_string_value(Some(s(value)));
        result
    }

    fn string_value(&self) -> Option<String> {
        self.string_value.borrow().clone()
    }

    /// The getter of the upstream property: fails when `throw_on_get` is set.
    fn try_string_value(&self) -> Result<Option<String>, BindingError> {
        if self.throw_on_get.get() {
            return Err(BindingError::message("Getter failed."));
        }
        Ok(self.string_value())
    }

    fn set_string_value(&self, value: Option<String>) {
        self.string_value_set_count.set(self.string_value_set_count.get() + 1);
        if *self.string_value.borrow() != value {
            self.string_value.replace(value);
            self.property_changed.raise("StringValue");
        }
    }

    fn double_value(&self) -> f64 {
        self.double_value.get()
    }

    fn set_double_value(&self, value: f64) {
        if self.double_value.get() != value {
            self.double_value.set(value);
            self.property_changed.raise("DoubleValue");
        }
    }

    /// Mutates the backing field without raising a change notification, so
    /// that tests can then raise an "all properties changed" notification
    /// and observe the binding react.
    fn set_string_value_without_notification(&self, value: Option<&str>) {
        self.string_value.replace(value.map(s));
    }

    fn raise_property_changed(&self, name: &str) {
        self.property_changed.raise(name);
    }

    fn property_changed_subscription_count(&self) -> usize {
        self.property_changed.handler_count()
    }
}

impl INotifyPropertyChanged for ViewModel {
    fn property_changed(&self) -> &Event<str> {
        &self.property_changed
    }
}

ferro_model!(ViewModel, |b| b
    .notify_property_changed()
    .property::<Maybe<String>>("StringValue", |o| o.string_value(), |o, v| o.set_string_value(v))
    .property::<Value<f64>>("DoubleValue", |o| o.double_value(), |o, v| o.set_double_value(v)));

/// `new { Baz = "baz" }`.
struct BazData {
    baz: String,
}

ferro_model!(BazData, |b| b.read_only::<Value<String>>("Baz", |o| o.baz.clone()));

/// `new { StringValue = 1.5 }`.
struct DoubleStringData {
    string_value: f64,
}

ferro_model!(DoubleStringData, |b| b.read_only::<Value<f64>>("StringValue", |o| o.string_value));

static_type!(TextElement);

impl TextElement {
    ferro_property!(pub fn font_size_property() -> AttachedProperty<f64> {
        FerroProperty::register_attached_with::<TextElement, StyledElement, _>(
            "FontSize",
            StyledPropertyOptions::new(12.0).inherits(true),
        )
    });
}

/// The equivalent of the upstream text block (and selectable text block).
#[repr(C)]
pub struct TextBlock {
    base: Layoutable,
    selected_text: RefCell<Option<String>>,
}

ferro_class!(TextBlock: Layoutable);
ferro_impl_classes!(TextBlock: FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl);

impl TextBlock {
    ferro_property!(pub fn text_property() -> StyledProperty<Option<String>> {
        FerroProperty::register::<TextBlock, _>("Text", None)
    });
    ferro_property!(pub fn tag_property() -> StyledProperty<Option<BoxedValue>> {
        FerroProperty::register::<TextBlock, _>("Tag", None)
    });
    ferro_property!(pub fn opacity_property() -> StyledProperty<f64> {
        FerroProperty::register::<TextBlock, _>("TextOpacity", 1.0)
    });
    ferro_property!(pub fn selected_text_property() -> DirectProperty<TextBlock, Option<String>> {
        FerroProperty::register_direct::<TextBlock, _>(
            "SelectedText",
            |o| o.selected_text.borrow().clone(),
            None,
            None,
        )
    });

    fn new() -> Ref<Self> {
        instantiate(Self { base: Layoutable::construct(), selected_text: RefCell::new(None) })
    }

    fn with_data_context(data: Option<&Rc<ViewModel>>) -> Ref<Self> {
        let result = Self::new();
        result.set_data_context(data.map(|d| d.clone() as BoxedValue));
        result
    }

    fn text(&self) -> Option<String> {
        self.get_value(Self::text_property())
    }

    fn set_text(&self, value: Option<&str>) {
        self.set_value(Self::text_property(), value.map(s))
    }

    fn tag(&self) -> Option<BoxedValue> {
        self.get_value(Self::tag_property())
    }

    fn font_size(&self) -> f64 {
        self.get_value(TextElement::font_size_property())
    }

    fn set_selected_text(&self, value: Option<&str>) {
        self.set_and_raise(Self::selected_text_property(), &self.selected_text, value.map(s));
    }

    /// The priority of the effective value of a property: what the upstream
    /// diagnostics report. A value that is not set on the object itself is
    /// inherited (or the default).
    fn priority_of(&self, property: &'static FerroProperty) -> BindingPriority {
        match self.values().get_priority(property) {
            BindingPriority::Unset => BindingPriority::Inherited,
            priority => priority,
        }
    }
}

test_class!(NonStyledTarget: FerroObject);

impl NonStyledTarget {
    ferro_property!(pub fn value_property() -> StyledProperty<Option<String>> {
        FerroProperty::register::<NonStyledTarget, _>("Value", None)
    });
}

struct TestLogSink {
    errors: RefCell<Vec<String>>,
}

impl TestLogSink {
    fn start() -> Rc<Self> {
        let result = Rc::new(Self { errors: RefCell::new(Vec::new()) });
        Logger::set_thread_sink(Some(result.clone()));
        result
    }
}

impl ILogSink for TestLogSink {
    fn is_enabled(&self, level: LogEventLevel, area: &str) -> bool {
        level >= LogEventLevel::Warning && area == LogArea::BINDING
    }

    fn log(&self, _level: LogEventLevel, _area: &str, _source: Option<&dyn Any>, message_template: &str) {
        self.errors.borrow_mut().push(message_template.to_string());
    }

    fn log_with_values(
        &self,
        _level: LogEventLevel,
        _area: &str,
        _source: Option<&dyn Any>,
        message_template: &str,
        _property_values: &[&dyn Display],
    ) {
        self.errors.borrow_mut().push(message_template.to_string());
    }
}

type Typed = TypedBindingExpression<ViewModel, Option<String>>;

#[track_caller]
fn bind_and_assert(target: &TextBlock, binding: &dyn BindingBase) -> Rc<dyn BindingExpressionBase> {
    let expression = target.bind_binding(TextBlock::text_property(), binding);
    assert!(expression.as_any().is::<Typed>());
    expression
}

fn create_binding_with_setter(mode: BindingMode, settable: bool) -> Rc<CompiledBinding> {
    let setter: Option<Rc<dyn Fn(&ViewModel, Option<String>)>> =
        if settable { Some(Rc::new(|o, v| o.set_string_value(v))) } else { None };
    let property_info =
        TypedClrPropertyInfo::<ViewModel, Option<String>>::new_fallible("StringValue", |v| v.try_string_value(), setter);
    let path = CompiledBindingPathBuilder::new().typed_property_info(property_info).build();
    CompiledBinding::new(path).with_mode(mode)
}

fn create_binding(mode: BindingMode) -> Rc<CompiledBinding> {
    create_binding_with_setter(mode, true)
}

fn create_target(data: Option<&Rc<ViewModel>>, mode: BindingMode) -> Ref<TextBlock> {
    let result = TextBlock::with_data_context(data);
    let binding = create_binding(mode);
    bind_and_assert(&result, &binding);
    result
}

#[test]
fn should_produce_typed_binding_expression() {
    let binding = create_binding(BindingMode::OneWay);
    let target = TextBlock::new();
    bind_and_assert(&target, &binding);
}

#[test]
fn should_bind_string_value() {
    let data = ViewModel::with_string("Hello");
    let target = create_target(Some(&data), BindingMode::OneWay);

    assert_eq!(target.text(), Some(s("Hello")));
}

#[test]
fn one_way_binding_should_track_string_value() {
    let data = ViewModel::with_string("Hello");
    let target = create_target(Some(&data), BindingMode::OneWay);

    assert_eq!(target.text(), Some(s("Hello")));

    data.set_string_value(Some(s("World")));

    assert_eq!(target.text(), Some(s("World")));
}

#[test]
fn one_way_binding_should_track_data_context() {
    let data1 = ViewModel::with_string("Hello");
    let data2 = ViewModel::with_string("World");
    let target = create_target(Some(&data1), BindingMode::OneWay);

    assert_eq!(target.text(), Some(s("Hello")));

    target.set_data_context(Some(data2.clone()));

    assert_eq!(target.text(), Some(s("World")));
}

// The name of this test matches the name of the test in the binding
// expression tests.
#[test]
fn one_way_binding_updates_target_when_changes_and_source_raises_property_changed() {
    let data = ViewModel::with_string("foo");
    let target = create_target(Some(&data), BindingMode::OneWay);

    assert_eq!(target.text(), Some(s("foo")));

    target.set_current_value(TextBlock::text_property(), Some(s("bar")));
    assert_eq!(target.text(), Some(s("bar")));

    data.raise_property_changed("StringValue");
    assert_eq!(target.text(), Some(s("foo")));
}

#[test]
fn two_way_binding_writes_value_to_source() {
    let source = ViewModel::with_string("Hello");
    let target = create_target(Some(&source), BindingMode::TwoWay);

    assert_eq!(target.text(), Some(s("Hello")));

    source.set_string_value(Some(s("World")));

    assert_eq!(target.text(), Some(s("World")));

    target.set_text(Some("Goodbye"));

    assert_eq!(source.string_value(), Some(s("Goodbye")));
}

#[test]
fn two_way_binding_does_not_write_back_to_source_on_attach() {
    let source = ViewModel::with_string("Hello");
    let sets_after_construction = source.string_value_set_count.get();
    let target = create_target(Some(&source), BindingMode::TwoWay);

    assert_eq!(target.text(), Some(s("Hello")));

    // Pushing the source value to the target must not echo it straight back
    // to the source.
    assert_eq!(source.string_value_set_count.get(), sets_after_construction);
}

#[test]
fn two_way_binding_does_not_echo_source_change_back_to_source() {
    let source = ViewModel::with_string("Hello");
    let target = create_target(Some(&source), BindingMode::TwoWay);
    let before = source.string_value_set_count.get();

    source.set_string_value(Some(s("World"))); // One setter call: this assignment.

    assert_eq!(target.text(), Some(s("World")));
    assert_eq!(source.string_value_set_count.get(), before + 1);
}

#[cfg(all(debug_assertions, feature = "hot-reload"))]
#[test]
fn typed_binding_reload_preserves_subscription_and_tracks_context_during_rollback() {
    use crate::data::{BindingOperations, LocalBindingReload};
    let source = ViewModel::with_string("old");
    let target = create_target(Some(&source), BindingMode::TwoWay);
    let expression = BindingOperations::get_binding_expression_base(&target, TextBlock::text_property()).unwrap();
    assert!(expression.as_any().is::<Typed>());
    assert!(expression.pause_for_reload());
    let before = source.string_value_set_count.get();
    target.set_current_value(TextBlock::text_property(), Some(s("stale")));
    assert_eq!(source.string_value_set_count.get(), before);
    source.set_string_value(Some(s("latest")));
    assert_eq!(target.text(), Some(s("stale")));
    expression.resume_after_reload();
    assert_eq!(target.text(), Some(s("latest")));
    assert_eq!(source.string_value_set_count.get(), before + 1);

    let replacement = create_binding(BindingMode::TwoWay);
    let mut change = LocalBindingReload::prepare(
        &target.clone().upcast(), TextBlock::text_property(), Some(&*replacement), None,
    ).unwrap();
    change.commit().unwrap();
    let next_source = ViewModel::with_string("new context");
    target.set_data_context(Some(next_source.clone()));
    let writes = next_source.string_value_set_count.get();
    change.rollback().unwrap();
    assert_eq!(target.text(), Some(s("new context")));
    assert_eq!(next_source.string_value_set_count.get(), writes, "rollback wrote stale input");
    assert!(Rc::ptr_eq(&expression,
        &BindingOperations::get_binding_expression_base(&target, TextBlock::text_property()).unwrap()));
    target.set_current_value(TextBlock::text_property(), Some(s("user")));
    assert_eq!(next_source.string_value(), Some(s("user")));
    assert_eq!(source.string_value(), Some(s("latest")));
}

#[test]
fn one_time_binding_sets_target_only_once_if_data_context_does_not_change() {
    let data = ViewModel::with_string("foo");
    let target = create_target(Some(&data), BindingMode::OneTime);

    assert_eq!(target.text(), Some(s("foo")));

    data.set_string_value(Some(s("bar")));
    assert_eq!(target.text(), Some(s("foo")));
}

#[test]
fn one_time_binding_sets_target_when_data_context_changes() {
    let data = ViewModel::with_string("foo");
    let target = create_target(Some(&data), BindingMode::OneTime);

    assert_eq!(target.text(), Some(s("foo")));

    target.set_data_context(Some(ViewModel::with_string("bar")));
    assert_eq!(target.text(), Some(s("bar")));
}

#[test]
fn one_time_binding_waits_for_data_context() {
    let target = create_target(None, BindingMode::OneTime);

    assert_eq!(target.text(), None);
}

#[test]
fn one_time_binding_waits_for_data_context_with_matching_property_name() {
    let data1 = Model::new_model(BazData { baz: s("baz") });
    let data2 = ViewModel::with_string("foo");
    let target = create_target(None, BindingMode::OneTime);

    target.set_data_context(Some(data1));
    assert_eq!(target.text(), None);

    target.set_data_context(Some(data2.clone()));
    assert_eq!(target.text(), Some(s("foo")));

    data2.set_string_value(Some(s("bar")));
    assert_eq!(target.text(), Some(s("foo")));
}

#[test]
fn one_time_binding_waits_for_data_context_with_matching_property_type() {
    let data1 = Model::new_model(DoubleStringData { string_value: 1.5 });
    let data2 = ViewModel::with_string("foo");
    let target = create_target(None, BindingMode::OneTime);

    target.set_data_context(Some(data1));
    assert_eq!(target.text(), None);

    target.set_data_context(Some(data2.clone()));
    assert_eq!(target.text(), Some(s("foo")));

    data2.set_string_value(Some(s("bar")));
    assert_eq!(target.text(), Some(s("foo")));
}

#[test]
fn one_way_to_source_binding_updates_source_when_target_changes() {
    let data = ViewModel::new();
    let target = create_target(Some(&data), BindingMode::OneWayToSource);

    assert_eq!(data.string_value(), None);

    target.set_text(Some("foo"));

    assert_eq!(data.string_value(), Some(s("foo")));
}

#[test]
fn one_way_to_source_binding_does_not_update_target_when_source_changes() {
    let data = ViewModel::new();
    let target = create_target(Some(&data), BindingMode::OneWayToSource);

    target.set_text(Some("foo"));
    assert_eq!(data.string_value(), Some(s("foo")));

    data.set_string_value(Some(s("bar")));
    assert_eq!(target.text(), Some(s("foo")));
}

#[test]
fn one_way_to_source_binding_updates_source_when_data_context_changes() {
    let data1 = ViewModel::new();
    let data2 = ViewModel::new();
    let target = create_target(Some(&data1), BindingMode::OneWayToSource);

    target.set_text(Some("foo"));
    assert_eq!(data1.string_value(), Some(s("foo")));

    target.set_data_context(Some(data2.clone()));
    assert_eq!(data2.string_value(), Some(s("foo")));
}

#[test]
fn can_bind_readonly_property_one_way_to_source() {
    let data = ViewModel::new();
    let target = TextBlock::with_data_context(Some(&data));
    target.set_text(Some("foobar"));
    target.set_selected_text(Some("foo"));

    let binding = create_binding(BindingMode::OneWayToSource);
    target.bind_binding(TextBlock::selected_text_property(), &binding);

    assert_eq!(data.string_value(), Some(s("foo")));
}

#[test]
fn can_bind_string_to_object() {
    let _logger = TestLogSink::start();
    let source = ViewModel::with_string("Hello");
    let binding = create_binding(BindingMode::OneWay);
    let target = TextBlock::with_data_context(Some(&source));

    let expression = target.bind_binding(TextBlock::tag_property(), &binding);

    assert!(expression.as_any().is::<Typed>());
    assert_eq!(target.tag().and_then(|v| v.downcast_ref::<String>().cloned()), Some(s("Hello")));
}

#[test]
fn disposing_binding_unsubscribes_from_source() {
    let data = ViewModel::with_string("foo");
    let target = TextBlock::with_data_context(Some(&data));
    let binding = create_binding(BindingMode::OneWay);

    let expression = target.bind_binding(TextBlock::text_property(), &binding);

    assert_eq!(target.text(), Some(s("foo")));
    assert_eq!(data.property_changed_subscription_count(), 1);

    expression.dispose();

    assert_eq!(data.property_changed_subscription_count(), 0);

    // Source changes no longer propagate to the (now unbound) target.
    data.set_string_value(Some(s("bar")));
    assert_ne!(target.text(), Some(s("bar")));
}

#[test]
fn rebinding_same_property_unsubscribes_previous_binding() {
    let data = ViewModel::with_string("foo");
    let target = TextBlock::with_data_context(Some(&data));

    target.bind_binding(TextBlock::text_property(), &create_binding(BindingMode::OneWay));
    target.bind_binding(TextBlock::text_property(), &create_binding(BindingMode::OneWay));

    // The first binding is disposed when the second is applied, leaving a
    // single subscription rather than two.
    assert_eq!(data.property_changed_subscription_count(), 1);
}

#[test]
fn should_not_produce_typed_binding_expression_when_binding_string_to_double() {
    let _logger = TestLogSink::start();
    let source = ViewModel::with_string("Hello");
    let binding = create_binding(BindingMode::OneWay);
    let target = TextBlock::with_data_context(Some(&source));

    let expression = target.bind_binding(TextBlock::opacity_property(), &binding);

    assert!(expression.as_any().is::<BindingExpression>());
}

#[test]
fn should_not_produce_typed_binding_expression_when_converter_is_present() {
    let binding = create_binding(BindingMode::OneWay);
    binding.set_converter(Some(Rc::new(FuncValueConverter::<Option<String>, Option<String>>::new(|s| s))));
    let target = TextBlock::new();

    let expression = target.bind_binding(TextBlock::text_property(), &binding);

    assert!(expression.as_any().is::<BindingExpression>());
}

#[test]
fn should_not_produce_typed_binding_expression_when_binding_data_context() {
    let _logger = TestLogSink::start();
    let binding = create_binding(BindingMode::OneWay);
    let target = TextBlock::new();

    let expression = target.bind_binding(StyledElement::data_context_property(), &binding);

    assert!(expression.as_any().is::<BindingExpression>());
}

#[test]
fn one_way_binding_updates_target_when_source_raises_property_changed_for_all_properties() {
    // An empty property name means "all properties changed", so the binding
    // must re-read its source value.
    let data = ViewModel::with_string("foo");
    let target = create_target(Some(&data), BindingMode::OneWay);

    assert_eq!(target.text(), Some(s("foo")));

    data.set_string_value_without_notification(Some("bar"));
    data.raise_property_changed("");

    assert_eq!(target.text(), Some(s("bar")));
}

#[test]
fn getter_exception_does_not_propagate_when_source_raises_property_changed() {
    // The untyped binding path swallows getter failures; the typed path must
    // do the same rather than letting them escape into the event handler.
    let data = ViewModel::with_string("foo");
    let target = create_target(Some(&data), BindingMode::OneWay);

    assert_eq!(target.text(), Some(s("foo")));

    data.throw_on_get.set(true);

    let result =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| data.raise_property_changed("StringValue")));

    assert!(result.is_ok());
}

#[test]
fn should_not_produce_typed_binding_expression_for_read_only_source_in_two_way() {
    // A read-only source property cannot be written back to in two-way and
    // one-way-to-source modes, so the untyped path (which fails silently)
    // must be used instead.
    let binding = create_binding_with_setter(BindingMode::TwoWay, false);
    let target = TextBlock::with_data_context(Some(&ViewModel::new()));

    let expression = target.bind_binding(TextBlock::text_property(), &binding);

    assert!(expression.as_any().is::<BindingExpression>());
}

#[test]
fn should_not_produce_typed_binding_expression_when_target_type_is_wider_in_two_way() {
    // The source is a string but the target property is untyped. The forward
    // assignment is valid but writing an arbitrary value back to the string
    // source could fail, so the untyped path must be used.
    let source = ViewModel::with_string("Hello");
    let binding = create_binding(BindingMode::TwoWay);
    let target = TextBlock::with_data_context(Some(&source));

    let expression = target.bind_binding(TextBlock::tag_property(), &binding);

    assert!(expression.as_any().is::<BindingExpression>());
}

#[test]
fn should_not_produce_typed_binding_expression_for_non_styled_element_target() {
    // The typed expression only supports element targets; other objects must
    // use the untyped path rather than failing at run time.
    let binding = create_binding(BindingMode::OneWay);
    let anchor = TextBlock::with_data_context(Some(&ViewModel::with_string("Hello")));
    let target = NonStyledTarget::new();

    let expression =
        target.bind_binding_with_anchor(NonStyledTarget::value_property(), &binding, Some(&anchor.clone().upcast()));

    assert!(expression.as_any().is::<BindingExpression>());
    assert_eq!(target.get_value(NonStyledTarget::value_property()), Some(s("Hello")));
}

// --- compatibility ----------------------------------------------------------
//
// Tests which compare the behaviour of the typed binding expression with the
// untyped one for bindings which are eligible for the typed path. Each test
// runs twice: once with a binding which produces a typed expression and once
// with an equivalent binding which produces an untyped expression. The
// assertions describe the behaviour of the untyped expression.

#[track_caller]
fn assert_expression_type(typed: bool, expression: &Rc<dyn BindingExpressionBase>) {
    assert_eq!(!expression.as_any().is::<BindingExpression>(), typed);
}

/// The untyped description of `ViewModel.StringValue`, whose getter fails
/// when the view model says so.
struct StringValuePropertyInfo(ClrPropertyInfo);

impl IPropertyInfo for StringValuePropertyInfo {
    fn name(&self) -> &str {
        self.0.name()
    }

    fn get(&self, target: &dyn AnyValue) -> Option<BoxedValue> {
        self.0.get(target)
    }

    fn try_get(&self, target: &dyn AnyValue) -> Result<Option<BoxedValue>, BindingError> {
        if let Some(data) = target.downcast_ref::<ViewModel>() {
            data.try_string_value()?;
        }
        self.0.try_get(target)
    }

    fn set(&self, target: &dyn AnyValue, value: Option<&BoxedValue>) -> Result<(), BindingError> {
        self.0.set(target, value)
    }

    fn can_set(&self) -> bool {
        self.0.can_set()
    }

    fn can_get(&self) -> bool {
        self.0.can_get()
    }

    fn property_type(&self) -> ValueType {
        self.0.property_type()
    }
}

fn create_string_binding(typed: bool) -> Rc<CompiledBinding> {
    if typed {
        return create_binding(BindingMode::OneWay);
    }
    ValueTypes::register_reference::<ViewModel>();
    let path = CompiledBindingPathBuilder::new()
        .property(
            Rc::new(StringValuePropertyInfo(ClrPropertyInfo::read_write::<ViewModel, Maybe<String>>(
                "StringValue",
                |o| o.string_value(),
                |o, v| o.set_string_value(v),
            ))),
            PropertyInfoAccessorFactory::create_inpc_property_accessor::<ViewModel>(),
        )
        .build();
    CompiledBinding::new(path).with_mode(BindingMode::OneWay)
}

fn create_double_binding(typed: bool) -> Rc<CompiledBinding> {
    let builder = CompiledBindingPathBuilder::new();
    let builder = if typed {
        builder.typed_property::<ViewModel, f64>(
            "DoubleValue",
            |o| o.double_value(),
            Some(Rc::new(|o, v| o.set_double_value(v))),
        )
    } else {
        builder.notifying_property::<ViewModel, Value<f64>>("DoubleValue", |o| o.double_value(), |o, v| {
            o.set_double_value(v)
        })
    };
    CompiledBinding::new(builder.build()).with_mode(BindingMode::OneWay)
}

#[test]
fn null_data_context_should_not_override_style_setter() {
    for typed in [true, false] {
        // A binding which has no value must not contribute a value to the
        // target property, otherwise the property's default value is applied
        // at local value priority, hiding the value from the style setter.
        let target = TextBlock::new();
        let root = TestRoot::new();
        root.styles().add(Style::with_setters(
            Selectors::of_type::<TextBlock>(),
            [Setter::new(TextBlock::text_property(), Some(s("styled")))],
        ));
        crate::styling::test_support::set_child(&root, &target);

        assert_expression_type(typed, &target.bind_binding(TextBlock::text_property(), &create_string_binding(typed)));

        assert_eq!(target.text(), Some(s("styled")));
        assert_eq!(target.priority_of(TextBlock::text_property()), BindingPriority::Style);
    }
}

#[test]
fn null_data_context_should_not_break_property_inheritance() {
    for typed in [true, false] {
        // As above, but for an inherited property: applying the property's
        // default value at local value priority stops the value being
        // inherited from the parent.
        let target = TextBlock::new();
        let root = TestRoot::with_child(&target);
        root.set_value(TextElement::font_size_property(), 30.0);

        assert_expression_type(
            typed,
            &target.bind_binding(TextElement::font_size_property(), &create_double_binding(typed)),
        );

        assert_eq!(target.font_size(), 30.0);
        assert_eq!(target.priority_of(TextElement::font_size_property()), BindingPriority::Inherited);
    }
}

#[test]
fn style_priority_binding_with_null_data_context_should_not_break_property_inheritance() {
    for typed in [true, false] {
        // The same problem occurs for bindings at a priority other than
        // local value, such as a binding in a style setter.
        let target = TextBlock::new();
        let root = TestRoot::with_child(&target);
        root.set_value(TextElement::font_size_property(), 30.0);

        let binding = create_double_binding(typed).with_priority(BindingPriority::Style);

        assert_expression_type(typed, &target.bind_binding(TextElement::font_size_property(), &binding));

        assert_eq!(target.font_size(), 30.0);
        assert_eq!(target.priority_of(TextElement::font_size_property()), BindingPriority::Inherited);
    }
}

#[test]
fn setting_object_target_property_to_a_different_type_should_not_throw() {
    for typed in [true, false] {
        // The binding value type only needs to be convertible to the target
        // property type, so a string can be bound to an untyped property.
        // Writing a value of any other type to that property must not fail
        // when the binding reads the new target value.
        let data = ViewModel::with_string("foo");
        let target = TextBlock::with_data_context(Some(&data));
        let _root = TestRoot::with_child(&target);

        assert_expression_type(typed, &target.bind_binding(TextBlock::tag_property(), &create_string_binding(typed)));

        assert_eq!(target.tag().and_then(|v| v.downcast_ref::<String>().cloned()), Some(s("foo")));

        target.set_value(TextBlock::tag_property(), Some(boxed(5)));

        assert_eq!(target.tag().and_then(|v| v.downcast_ref::<i32>().copied()), Some(5));
    }
}

#[test]
fn setting_object_target_property_to_null_should_not_throw() {
    for typed in [true, false] {
        // As above, but with a number binding: writing null to the untyped
        // target property must not fail when the binding reads the new
        // target value.
        let data = ViewModel::new();
        data.set_double_value(1.0);
        let target = TextBlock::with_data_context(Some(&data));
        let _root = TestRoot::with_child(&target);

        assert_expression_type(typed, &target.bind_binding(TextBlock::tag_property(), &create_double_binding(typed)));

        assert_eq!(target.tag().and_then(|v| v.downcast_ref::<f64>().copied()), Some(1.0));

        target.set_value(TextBlock::tag_property(), None);

        assert!(target.tag().is_none());
    }
}

#[test]
fn incompatible_data_context_should_log_a_binding_error() {
    for typed in [true, false] {
        // When the data context isn't of the expected type a binding error
        // is logged.
        let sink = TestLogSink::start();

        let target = TextBlock::with_data_context(Some(&ViewModel::with_string("foo")));
        let _root = TestRoot::with_child(&target);

        assert_expression_type(typed, &target.bind_binding(TextBlock::text_property(), &create_string_binding(typed)));

        assert_eq!(target.text(), Some(s("foo")));

        target.set_data_context(Some(boxed(())));

        assert!(!sink.errors.borrow().is_empty(), "typed: {typed}");
        Logger::set_thread_sink(None);
    }
}

#[test]
fn source_getter_exception_should_clear_the_target_value() {
    for typed in [true, false] {
        // When the source getter fails, a binding error is reported and the
        // target reverts to its default value.
        let sink = TestLogSink::start();

        let data = ViewModel::with_string("foo");
        let target = TextBlock::with_data_context(Some(&data));
        let _root = TestRoot::with_child(&target);

        assert_expression_type(typed, &target.bind_binding(TextBlock::text_property(), &create_string_binding(typed)));

        assert_eq!(target.text(), Some(s("foo")));

        data.throw_on_get.set(true);
        data.raise_property_changed("StringValue");

        assert_eq!(target.text(), None, "typed: {typed}");
        assert!(!sink.errors.borrow().is_empty(), "typed: {typed}");
        Logger::set_thread_sink(None);
    }
}

// --- assignability (not an upstream test) -----------------------------------
//
// The rule that decides whether the typed expression is used: the equivalent
// of the runtime's "is assignable to" for value types.

#[test]
fn value_type_assignability_follows_the_managed_rules() {
    let of = ValueType::of::<String>;
    ValueTypes::register_reference::<ViewModel>();

    // Identity, "any value" and nullable wrapping.
    assert!(ValueTypes::is_assignable(of(), of()));
    assert!(ValueTypes::is_assignable(of(), ValueType::object()));
    assert!(ValueTypes::is_assignable(ValueType::of::<f64>(), ValueType::object()));
    assert!(ValueTypes::is_assignable(of(), ValueType::of::<Option<String>>()));
    assert!(!ValueTypes::is_assignable(ValueType::of::<Option<String>>(), of()));
    assert!(!ValueTypes::is_assignable(ValueType::object(), of()));

    // Conversions are not assignability.
    assert!(!ValueTypes::is_assignable(ValueType::of::<i32>(), ValueType::of::<f64>()));
    assert!(!ValueTypes::is_assignable(ValueType::of::<i32>(), ValueType::of::<Option<f64>>()));
    assert!(!ValueTypes::is_assignable(of(), ValueType::of::<f64>()));
    assert!(!ValueTypes::is_assignable(ValueType::of::<f64>(), of()));

    // Handles: derived to base, also through nullable handles.
    let derived = ValueType::of::<Ref<StyledElement>>();
    let base = ValueType::of::<Ref<FerroObject>>();
    let layoutable = ValueType::of::<Ref<Layoutable>>();
    assert!(ValueTypes::is_assignable(derived, base));
    assert!(ValueTypes::is_assignable(layoutable, derived));
    assert!(ValueTypes::is_assignable(layoutable, ValueType::of::<Option<Ref<StyledElement>>>()));
    assert!(ValueTypes::is_assignable(ValueType::of::<Option<Ref<Layoutable>>>(), ValueType::of::<Option<Ref<FerroObject>>>()));
    assert!(!ValueTypes::is_assignable(base, derived));
    assert!(!ValueTypes::is_assignable(ValueType::of::<Option<Ref<Layoutable>>>(), derived));

    // Model references.
    assert!(ValueTypes::is_assignable(ValueType::of::<Rc<ViewModel>>(), ValueType::of::<Option<Rc<ViewModel>>>()));
    assert!(!ValueTypes::is_assignable(ValueType::of::<Option<Rc<ViewModel>>>(), ValueType::of::<Rc<ViewModel>>()));
}

#[test]
fn value_type_cast_produces_exactly_the_target_type() {
    let cast = |value: BoxedValue, target: ValueType| ValueTypes::try_cast(&value, target);

    let value = cast(boxed(s("a")), ValueType::of::<Option<String>>()).unwrap();
    assert_eq!(value.downcast_ref::<Option<String>>(), Some(&Some(s("a"))));

    // A nullable value is null or its contents as "any value".
    let value = cast(boxed(Some(s("a"))), ValueType::object()).unwrap();
    let inner = value.downcast_ref::<Option<BoxedValue>>().unwrap().clone().unwrap();
    assert_eq!(inner.downcast_ref::<String>(), Some(&s("a")));
    let value = cast(boxed(Option::<String>::None), ValueType::object()).unwrap();
    assert!(value.downcast_ref::<Option<BoxedValue>>().unwrap().is_none());

    // Handles are cast to base handles, never to derived ones.
    let element: Ref<Layoutable> = TextBlock::new().upcast();
    let value = cast(boxed(Some(element.clone())), ValueType::of::<Option<Ref<StyledElement>>>()).unwrap();
    assert!(value.downcast_ref::<Option<Ref<StyledElement>>>().unwrap().is_some());
    let value = cast(boxed(Option::<Ref<Layoutable>>::None), ValueType::of::<Option<Ref<StyledElement>>>()).unwrap();
    assert!(value.downcast_ref::<Option<Ref<StyledElement>>>().unwrap().is_none());
    let root: Ref<FerroObject> = element.upcast();
    assert!(cast(boxed(root), ValueType::of::<Ref<StyledElement>>()).is_none());

    // Conversions are not casts.
    assert!(cast(boxed(1i32), ValueType::of::<f64>()).is_none());
    assert!(cast(boxed(s("1")), ValueType::of::<i32>()).is_none());
    assert!(cast(boxed(1i32), ValueType::of::<String>()).is_none());
}

// --- not from upstream: what a recycled target sees --------------------------
//
// A container that is recycled loses its item (the data context), then its
// bindings, and gets the next item and bindings of the same descriptions.
// These tests record the values the target takes on the way.

/// Records the values the text of `target` takes.
fn record_text(target: &TextBlock) -> Rc<RefCell<Vec<Option<String>>>> {
    let values: Rc<RefCell<Vec<Option<String>>>> = Rc::new(RefCell::new(Vec::new()));
    let text = TextBlock::text_property().id();
    let recorded = values.clone();
    target.property_changed(move |e| {
        if e.property().id() == text {
            recorded.borrow_mut().push(e.get_new_value::<Option<String>>());
        }
    }).detach();
    values
}

#[test]
fn recycled_target_takes_the_same_values_from_a_typed_and_an_untyped_binding() {
    for typed in [true, false] {
        let first = ViewModel::with_string("first");
        let second = ViewModel::with_string("second");
        let target = TextBlock::with_data_context(Some(&first));
        let values = record_text(&target);

        assert_expression_type(typed, &target.bind_binding(TextBlock::text_property(), &create_string_binding(typed)));
        assert_eq!(first.property_changed_subscription_count(), 1);

        // Cleared: the item leaves, then the binding.
        target.set_data_context(None);
        assert_eq!(first.property_changed_subscription_count(), 0);
        target.clear_value(TextBlock::text_property());

        // Prepared: the next item arrives, then a binding of the same
        // description.
        target.set_data_context(Some(second.clone() as BoxedValue));
        assert_expression_type(typed, &target.bind_binding(TextBlock::text_property(), &create_string_binding(typed)));
        second.set_string_value(Some(s("changed")));

        // The item that left no longer reaches the target.
        first.set_string_value(Some(s("stale")));

        // Clearing the value does not end a binding of the local value (`ValueStore.ClearValue`
        // reevaluates without the local value and leaves the binding): the first binding
        // publishes the next item, and is replaced when the second one is made.
        assert_eq!(
            values.take(),
            vec![Some(s("first")), None, Some(s("second")), None, Some(s("second")), Some(s("changed"))]
        );
        assert_eq!(target.text(), Some(s("changed")));
        assert_eq!(first.property_changed_subscription_count(), 0);
        assert_eq!(second.property_changed_subscription_count(), 1);
    }
}

/// A binding without a path publishes the data context itself: null for no
/// data context and for a nullable value that is null, the contents of a
/// nullable value otherwise.
#[test]
fn binding_to_the_data_context_itself_follows_it_through_null_and_nullable_values() {
    let target = TextBlock::new();
    let values = record_text(&target);

    let expression = target.bind_binding(TextBlock::text_property(), &CompiledBinding::empty());
    assert!(expression.as_any().is::<BindingExpression>());
    assert_eq!(target.text(), None);

    target.set_data_context(Some(boxed(s("text"))));
    target.set_data_context(Some(boxed(Some(s("nullable")))));
    target.set_data_context(Some(boxed(Option::<String>::None)));
    target.set_data_context(Some(boxed(s("again"))));
    target.set_data_context(None);

    assert_eq!(values.take(), vec![Some(s("text")), Some(s("nullable")), None, Some(s("again")), None]);
}

/// A template binding does not follow the property of a parent its target
/// has left; when the target gets the parent back, it publishes what the
/// property is then.
#[test]
fn template_binding_publishes_what_the_parent_has_when_the_target_gets_it_back() {
    let parent = TextBlock::new();
    parent.set_text(Some("one"));
    let target = TextBlock::new();
    target.set_templated_parent(&parent);
    let values = record_text(&target);

    target.bind_binding(TextBlock::text_property(), &crate::data::TemplateBinding::new(TextBlock::text_property()));
    parent.set_text(Some("two"));

    target.set_templated_parent(Option::<Ref<FerroObject>>::None);
    parent.set_text(Some("three"));
    assert_eq!(target.text(), None);

    target.set_templated_parent(&parent);
    parent.set_text(Some("four"));

    assert_eq!(values.take(), vec![Some(s("one")), Some(s("two")), None, Some(s("three")), Some(s("four"))]);
}

// --- not from upstream: the order of a failed conversion --------------------

/// A converter that records that it ran, and fails when told to.
struct RecordingConverter {
    calls: Rc<RefCell<Vec<&'static str>>>,
    fails: bool,
}

impl RecordingConverter {
    fn result(&self, call: &'static str, value: Option<&BoxedValue>) -> Result<Option<BoxedValue>, BindingError> {
        self.calls.borrow_mut().push(call);
        if self.fails {
            Err(BindingError::message("The converter failed."))
        } else {
            Ok(value.cloned())
        }
    }
}

impl crate::data::converters::IValueConverter for RecordingConverter {
    fn convert(
        &self,
        value: Option<&BoxedValue>,
        _target_type: ValueType,
        _parameter: Option<&BoxedValue>,
        _culture: &crate::utilities::CultureInfo,
    ) -> Result<Option<BoxedValue>, BindingError> {
        self.result("convert", value)
    }

    fn convert_back(
        &self,
        value: Option<&BoxedValue>,
        _target_type: ValueType,
        _parameter: Option<&BoxedValue>,
        _culture: &crate::utilities::CultureInfo,
    ) -> Result<Option<BoxedValue>, BindingError> {
        self.result("convert back", value)
    }
}

/// Upstream's `Convert` and `ConvertBack` call `ShouldLogError` in the
/// handler of the exception of the converter: whom to log against is asked
/// after the converter has failed, and not at all when it has not.
#[test]
fn a_conversion_asks_whom_to_log_against_only_after_the_converter_has_failed() {
    use crate::data::core::UntypedBindingExpression;

    let expression = crate::data::TemplateBindingExpression::new(None, None, None, None, BindingMode::OneWay);
    let calls: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
    let log_target = || -> Option<Ref<FerroObject>> {
        calls.borrow_mut().push("log target");
        None
    };
    let description = || s("description");
    let value = boxed(s("a"));
    let target_type = ValueType::of::<String>();
    let succeeds = RecordingConverter { calls: calls.clone(), fails: false };
    let fails = RecordingConverter { calls: calls.clone(), fails: true };

    let mut error = None;
    let converted =
        expression.base().convert(&log_target, &description, &succeeds, None, None, Some(&value), target_type, &mut error);
    assert!(converted.is_some_and(|converted| Rc::ptr_eq(&converted, &value)));
    assert!(error.is_none());
    assert_eq!(calls.take(), vec!["convert"]);

    let converted =
        expression.base().convert(&log_target, &description, &fails, None, None, Some(&value), target_type, &mut error);
    assert!(converted.is_some_and(|converted| converted.is::<crate::UnsetValueType>()));
    assert!(error.is_some_and(|error| error.error_type == crate::data::BindingErrorType::Error));
    assert_eq!(calls.take(), vec!["convert", "log target"]);

    let converted =
        expression.base().convert_back(&log_target, &description, &succeeds, None, None, Some(&value), target_type);
    assert!(converted.is_some_and(|converted| Rc::ptr_eq(&converted, &value)));
    assert_eq!(calls.take(), vec!["convert back"]);

    let converted =
        expression.base().convert_back(&log_target, &description, &fails, None, None, Some(&value), target_type);
    assert!(converted.is_some_and(|converted| converted.is::<crate::UnsetValueType>()));
    assert_eq!(calls.take(), vec!["convert back", "log target"]);
}

/// An expression keeps what few expressions have (an error, the default value of the target
/// property, the adapter of an observed expression) in a state it makes with the first of
/// them, and a template binding its converter and what it needs to write to its source: a
/// template makes an expression for every binding of every control it builds.
#[test]
fn an_expression_makes_the_state_few_expressions_have_with_the_first_of_it() {
    use crate::data::core::{ExpressionError, Publish, UntypedBindingExpression, UntypedBindingExpressionBase};
    use crate::data::{BindingErrorType, TemplateBindingExpression};

    #[cfg(target_pointer_width = "64")]
    {
        // Without a copy of the target type, which is read from the target property.
        assert!(std::mem::size_of::<UntypedBindingExpressionBase>() <= 112);
        assert!(std::mem::size_of::<TemplateBindingExpression>() <= 192);
        assert!(std::mem::size_of::<BindingExpression>() <= 264);
    }

    let expression = TemplateBindingExpression::new(None, None, None, None, BindingMode::OneWay);
    let base = expression.base();
    BindingExpressionBase::start(&*expression, false);
    assert!(!base.has_rare_state());

    // A value, a null value, and no error where there was none: nothing is made.
    let value = boxed(s("a"));
    base.publish_value(Publish::Value(Some(value.clone())), None, false);
    base.publish_value(Publish::Value(None), None, false);
    base.publish_value(Publish::Unchanged, None, false);
    assert_eq!(base.error_type(), BindingErrorType::None);
    assert!(base.error().is_none());
    assert!(!base.has_rare_state());

    // An error makes it, and is read back.
    let error = ExpressionError::new(BindingError::message("It failed."), BindingErrorType::DataValidationError);
    base.publish_value(Publish::Unchanged, Some(error), false);
    assert!(base.has_rare_state());
    assert_eq!(base.error_type(), BindingErrorType::DataValidationError);
    assert!(base.error().is_some_and(|error| error.error_type == BindingErrorType::DataValidationError));

    // The next value without an error takes the error away.
    base.publish_value(Publish::Value(Some(value)), None, false);
    assert_eq!(base.error_type(), BindingErrorType::None);
    assert!(base.error().is_none());
}

/// The texts of the error of a path are written when somebody asks for the error, once: a template breaks the paths of many
/// bindings before its elements have a parent, and nobody asks. What is written later is what would have been written at once.
#[test]
fn the_texts_of_a_broken_path_are_written_when_the_error_is_read() {
    use crate::data::core::expression_nodes::{ExpressionNode, NodeState};
    use crate::data::core::{BindingExpressionOptions, UntypedBindingExpression};
    use crate::data::{BindingChainError, BindingErrorType};

    /// A node that can read numbers only, or nothing, and counts how often its text is asked for.
    struct Number {
        state: NodeState,
        name: &'static str,
        reads: bool,
        texts: Cell<usize>,
    }

    impl Number {
        fn new(name: &'static str, reads: bool) -> Rc<Self> {
            Rc::new(Self { state: NodeState::new(), name, reads, texts: Cell::new(0) })
        }
    }

    impl ExpressionNode for Number {
        fn state(&self) -> &NodeState {
            &self.state
        }

        fn build_string(&self, builder: &mut String) {
            self.texts.set(self.texts.get() + 1);
            builder.push_str(self.name);
        }

        fn on_source_changed(&self, source: Option<&BoxedValue>, _data_validation_error: Option<&BindingError>) {
            if !self.state.validate_non_null_source(source) {
                return;
            }
            match source.filter(|source| self.reads && source.is::<i32>()) {
                Some(source) => self.state.set_value(Some(source.clone()), None),
                None => self.state.set_error("It is no number."),
            }
        }
    }

    /// The binding of an expression that is there already.
    struct Given(Rc<BindingExpression>);

    impl BindingBase for Given {
        fn create_instance(
            &self,
            _target: &FerroObject,
            _target_property: Option<&'static FerroProperty>,
            _anchor: Option<&Ref<FerroObject>>,
        ) -> Rc<dyn BindingExpressionBase> {
            self.0.clone()
        }
    }

    struct Log(RefCell<Vec<String>>);
    impl ILogSink for Log {
        fn is_enabled(&self, level: LogEventLevel, area: &str) -> bool {
            level == LogEventLevel::Warning && area == LogArea::BINDING
        }

        fn log(&self, _: LogEventLevel, _: &str, _: Option<&dyn Any>, message: &str) {
            self.0.borrow_mut().push(message.to_string());
        }

        fn log_with_values(&self, _: LogEventLevel, _: &str, _: Option<&dyn Any>, _: &str, values: &[&dyn Display]) {
            self.0.borrow_mut().push(values.iter().map(ToString::to_string).collect::<Vec<_>>().join(" | "));
        }
    }

    let node = Number::new("Number", true);
    let options = BindingExpressionOptions { mode: BindingMode::OneWay, ..BindingExpressionOptions::default() };
    let expression = BindingExpression::new(Some(boxed(s("a"))), vec![node.clone() as Rc<dyn ExpressionNode>], options);
    let base = expression.base();
    BindingExpressionBase::start(&*expression, true);

    // The expression knows that there is an error and has not written its texts.
    assert_eq!(base.error_type(), BindingErrorType::Error);
    assert!(base.has_unset_value());
    assert_eq!(node.texts.get(), 0);

    // They are written with the first question: that of the path and that of the place. The next one gets the same error.
    let error = base.error().expect("an error").exception;
    let chain = error.inner().downcast_ref::<BindingChainError>().expect("the error of a path");
    assert_eq!(
        (chain.reason(), chain.expression(), chain.expression_error_point()),
        (Some("It is no number."), Some("Number"), Some("Number"))
    );
    assert_eq!(node.texts.get(), 2);
    assert!(base.error().is_some_and(|again| again.exception == error));
    assert_eq!(node.texts.get(), 2);

    // The source itself is missing: the place is the source.
    expression.on_node_error(-1, "Value is null.".into());
    let error = base.error().expect("an error").exception;
    assert_eq!(error.to_string(), "An error occurred binding to 'Number' at '(source)': 'Value is null.'");

    // A value takes the error away.
    node.state.set_value(Some(boxed(1)), None);
    assert_eq!(base.error_type(), BindingErrorType::None);
    assert!(base.error().is_none());

    // A log that wants the errors gets the texts at once, the same ones.
    let target = TextBlock::new();
    let node = Number::new("Number", true);
    let options = BindingExpressionOptions { mode: BindingMode::OneWay, ..BindingExpressionOptions::default() };
    let expression = BindingExpression::new(Some(boxed(s("a"))), vec![node as Rc<dyn ExpressionNode>], options);
    let log = Rc::new(Log(RefCell::new(Vec::new())));
    let before = Logger::set_thread_sink(Some(log.clone()));
    target.bind_binding(TextBlock::text_property(), &Given(expression.clone()));
    Logger::set_thread_sink(before);
    assert_eq!(log.0.take(), ["Text | Number | Number | It is no number."]);
    assert!(expression.base().error().is_some_and(|error| error.exception.to_string().contains("at 'Number'")));

    // A path that breaks in the middle: the place is the node that could not read, and the texts are those of the last error,
    // whether somebody read the one before it or not.
    let [first, second, third] = [Number::new("First", true), Number::new("Second", false), Number::new("Third", true)];
    let nodes = vec![first.clone() as Rc<dyn ExpressionNode>, second.clone(), third.clone()];
    let options = BindingExpressionOptions { mode: BindingMode::OneWay, ..BindingExpressionOptions::default() };
    let expression = BindingExpression::new(Some(boxed(1)), nodes, options);
    BindingExpressionBase::start(&*expression, true);
    let text = || expression.base().error().expect("an error").exception.to_string();
    assert_eq!([first.texts.get(), second.texts.get(), third.texts.get()], [0, 0, 0]);
    assert_eq!(text(), "An error occurred binding to 'FirstSecondThird' at 'Second': 'It is no number.'");
    second.state.set_error("It went away.");
    first.state.set_error("It is gone.");
    assert_eq!(text(), "An error occurred binding to 'FirstSecondThird' at 'First': 'It is gone.'");
}

/// A template binding in a template, bound to a control that has its templated parent and
/// following it, has made none of the state few expressions have. Nor has one that has no value,
/// because its target has lost the parent: the default value of the target property,
/// which it then stands for, is one for all.
#[test]
fn a_template_binding_that_follows_its_parent_makes_no_rare_state() {
    let parent = TextBlock::new();
    parent.set_text(Some("one"));
    let target = TextBlock::new();
    target.set_templated_parent(&parent);
    let expression =
        target.bind_binding(TextBlock::text_property(), &crate::data::TemplateBinding::new(TextBlock::text_property()));
    let base = expression.as_untyped().expect("a template binding is an untyped expression").base();
    assert_eq!(target.text(), Some(s("one")));
    parent.set_text(Some("two"));
    assert_eq!(target.text(), Some(s("two")));
    assert!(!base.has_rare_state());

    target.set_templated_parent(Option::<Ref<FerroObject>>::None);
    assert_eq!(target.text(), None);
    assert!(!base.has_rare_state());
    target.set_templated_parent(&parent);
    assert_eq!(target.text(), Some(s("two")));
}

/// What a typed binding gives reaches the store as it is: with no box, which would be a block of memory for each change.
#[test]
fn a_typed_value_reaches_the_store_without_a_box() {
    struct Typed(Cell<f64>);
    impl crate::property_store::IValueEntry for Typed {
        fn property(&self) -> &'static FerroProperty {
            Layoutable::width_property()
        }
        fn has_value(&self) -> bool {
            true
        }
        fn try_get_value(&self, out: &mut dyn Any) -> bool {
            let Some(out) = out.downcast_mut::<Option<f64>>() else { return false };
            *out = Some(self.0.get());
            true
        }
        fn get_value_boxed(&self) -> Option<BoxedValue> {
            unreachable!("the value was given")
        }
        fn unsubscribe(&self) {}
    }

    let target = TextBlock::new();
    let entry = Rc::new(Typed(Cell::new(1.0)));
    let given: Rc<dyn crate::property_store::IValueEntry> = entry.clone();
    // The first value makes the place of the property, the next one is written there. The last one goes to a value under an animation.
    for value in [1.0, 2.0, 3.0] {
        if value == 3.0 {
            target.set_value_with_priority(Layoutable::width_property(), 9.0, BindingPriority::Animation);
        }
        entry.0.set(value);
        target.values().on_entry_changed(&target, given.property(), &given, BindingPriority::LocalValue, true, false);
        assert_eq!(target.get_base_value(Layoutable::width_property()), Some(value));
    }
    assert_eq!(target.width(), 9.0);
}

/// The binding of the text to `StringValue` with accessors that are given the handle of the source.
fn bind_by_handle(
    target: &TextBlock,
    mode: BindingMode,
    get: impl Fn(&Rc<ViewModel>) -> Option<String> + 'static,
    set: impl Fn(&Rc<ViewModel>, Option<String>) + 'static,
) {
    let property = TypedClrPropertyInfo::<ViewModel, Option<String>>::from_handle_accessors(
        "StringValue",
        Some(Rc::new(move |source| Ok(get(source)))),
        Some(Rc::new(set)),
    );
    let path = CompiledBindingPathBuilder::new().typed_property_info(property.notifying()).build();
    bind_and_assert(target, &CompiledBinding::new(path).with_mode(mode));
}

/// A value on its way from the source or to it goes by the one handle the binding takes for that time. The accessors are
/// given that one, not another that is counted.
#[test]
fn a_typed_binding_gives_the_accessors_the_handle_it_has() {
    let data = ViewModel::with_string("one");
    let target = TextBlock::with_data_context(Some(&data));
    let held = Rc::strong_count(&data);
    let (reads, writes) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(Vec::new())));
    let (read, written) = (reads.clone(), writes.clone());
    bind_by_handle(
        &target,
        BindingMode::TwoWay,
        move |source| {
            read.borrow_mut().push(Rc::strong_count(source) - held);
            source.string_value()
        },
        move |source, value| {
            written.borrow_mut().push(Rc::strong_count(source) - held);
            source.set_string_value(value);
        },
    );
    assert_eq!(target.text(), Some(s("one")));
    assert_eq!(reads.take().len(), 1);

    data.set_string_value(Some(s("two")));
    assert_eq!(target.text(), Some(s("two")));
    assert_eq!(reads.take(), [1]);
    assert!(writes.borrow().is_empty());

    // Written with the handle of the write, and read again, as the source tells of it, with that of the read as well.
    target.set_text(Some("three"));
    assert_eq!(data.string_value(), Some(s("three")));
    assert_eq!(writes.take(), [1]);
    assert_eq!(reads.take(), [2]);
    assert_eq!(Rc::strong_count(&data), held);
}

/// What a getter does may change the source and ask the target: the value the binding holds is not taken while it runs.
#[test]
fn a_getter_may_tell_of_a_change_and_ask_the_binding() {
    let data = ViewModel::with_string("one");
    let target = TextBlock::with_data_context(Some(&data));
    let (seen, nested) = (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(false)));
    let (see, tell, weak) = (seen.clone(), nested.clone(), target.to_weak());
    bind_by_handle(
        &target,
        BindingMode::OneWay,
        move |source| {
            see.borrow_mut().push(weak.upgrade().and_then(|target| target.downcast_ref::<TextBlock>().and_then(|t| t.text())));
            let value = source.string_value();
            if tell.replace(false) {
                source.set_string_value(Some(s("inner")));
            }
            value
        },
        |_, _| unreachable!("a binding one way writes nothing"),
    );
    assert_eq!(target.text(), Some(s("one")));
    assert_eq!(seen.take(), [None]);

    nested.set(true);
    data.set_string_value(Some(s("outer")));
    // The change inside is read first, and the value that was read before it is told last.
    assert_eq!(seen.take(), [Some(s("one")), Some(s("one"))]);
    assert_eq!(target.text(), Some(s("outer")));

    data.raise_property_changed("StringValue");
    assert_eq!(target.text(), Some(s("inner")));
}
