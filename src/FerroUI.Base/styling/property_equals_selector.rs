use super::activators::PropertyEqualsActivator;
use super::{Selector, SelectorMatch, SelectorNode, Style, StyleBase};
use crate::data::core::{ValueType, ValueTypes};
use crate::{AnyValue, BoxedValue, FerroProperty, StyledElement, TypeInfo};
use std::any::Any;
use std::cell::OnceCell;
use std::rc::Rc;

/// A test of a property in a way of its own, for values that are not compared as values of their type are
/// ([`Selectors::property_test`](super::Selectors::property_test)).
pub trait PropertyTest {
    /// Whether the selector matches the element now.
    fn is_match(&self, element: &StyledElement) -> bool;
    /// The value as the text of the selector has it.
    fn value_text(&self) -> String;
}

/// What a selector wants a property to be.
#[derive(Clone)]
pub(crate) enum ExpectedValue {
    Value(BoxedValue),
    Test(Rc<dyn PropertyTest>),
}

impl ExpectedValue {
    pub fn is_match(&self, element: &StyledElement, property: &'static FerroProperty) -> bool {
        match self {
            Self::Value(value) => element.with_value_untyped(property, |actual| PropertyEqualsSelector::compare_value(actual, value)),
            Self::Test(test) => test.is_match(element),
        }
    }
}

/// A selector that matches the common case of a type and/or name followed by
/// a collection of style classes and pseudoclasses.
pub(crate) struct PropertyEqualsSelector {
    previous: Option<Selector>,
    property: &'static FerroProperty,
    value: ExpectedValue,
    selector_string: OnceCell<String>,
}

impl PropertyEqualsSelector {
    pub fn new(previous: Option<Selector>, property: &'static FerroProperty, value: BoxedValue) -> Self {
        Self { previous, property, value: ExpectedValue::Value(value), selector_string: OnceCell::new() }
    }

    pub fn with_test(previous: Option<Selector>, property: &'static FerroProperty, test: Rc<dyn PropertyTest>) -> Self {
        Self { previous, property, value: ExpectedValue::Test(test), selector_string: OnceCell::new() }
    }

    /// Compares a property value with the value of a selector.
    ///
    /// A property of an untyped value type (`Option<BoxedValue>`) is compared
    /// by its content, with the type of the content as the type of the
    /// property. A selector value of another type than the property is
    /// converted to it by the type converter of the property type, which
    /// converts from text (with the invariant culture).
    pub(crate) fn compare(property_value: &BoxedValue, value: &BoxedValue) -> bool {
        Self::compare_value(&**property_value, value)
    }

    /// `compare`, with the property value lent.
    pub(crate) fn compare_value(property_value: &dyn AnyValue, value: &BoxedValue) -> bool {
        let selector_value: &dyn AnyValue = &**value;

        // The value the comparison is made with: the content of an untyped
        // property value.
        let actual: &dyn AnyValue = match property_value.downcast_ref::<Option<BoxedValue>>() {
            Some(Some(inner)) => {
                if property_value.value_eq(selector_value) {
                    return true;
                }
                &**inner
            }
            Some(None) => return property_value.value_eq(selector_value),
            None => property_value,
        };

        if actual.value_eq(selector_value) {
            return true;
        }

        if value.is::<String>() {
            if let Some(Some(converted)) = ValueTypes::try_convert(Some(value), ValueType::of_value(actual)) {
                return actual.value_eq(&*converted);
            }
        }

        false
    }

    fn value_string(&self) -> String {
        let value: &dyn AnyValue = match &self.value {
            ExpectedValue::Value(value) => &**value,
            ExpectedValue::Test(test) => return test.value_text(),
        };
        if let Some(v) = value.downcast_ref::<String>() {
            v.clone()
        } else if let Some(v) = value.downcast_ref::<&'static str>() {
            v.to_string()
        } else if let Some(v) = value.downcast_ref::<bool>() {
            if *v { "True".to_string() } else { "False".to_string() }
        } else if let Some(v) = value.downcast_ref::<i32>() {
            v.to_string()
        } else if let Some(v) = value.downcast_ref::<f64>() {
            v.to_string()
        } else {
            value.type_name().to_string()
        }
    }
}

impl SelectorNode for PropertyEqualsSelector {
    fn in_template(&self) -> bool {
        self.previous.as_ref().is_some_and(Selector::in_template)
    }

    fn is_combinator(&self) -> bool {
        false
    }

    fn target_type(&self) -> Option<&'static TypeInfo> {
        self.previous.as_ref().and_then(Selector::target_type)
    }

    fn to_string(&self, owner: Option<&Style>) -> String {
        self.selector_string
            .get_or_init(|| {
                let mut builder = String::new();

                if let Some(previous) = &self.previous {
                    builder.push_str(&previous.to_string_with_next(owner, true));
                }

                builder.push('[');

                if self.property.is_attached() {
                    builder.push('(');
                    builder.push_str(self.property.owner_type().name());
                    builder.push('.');
                }

                builder.push_str(self.property.name());
                if self.property.is_attached() {
                    builder.push(')');
                }
                builder.push('=');
                builder.push_str(&self.value_string());
                builder.push(']');

                builder
            })
            .clone()
    }

    fn evaluate(&self, control: &StyledElement, _parent: Option<&StyleBase>, subscribe: bool) -> SelectorMatch {
        if subscribe {
            SelectorMatch::sometimes(PropertyEqualsActivator::new(control, self.property, self.value.clone()))
        } else if self.value.is_match(control, self.property) {
            SelectorMatch::ALWAYS_THIS_INSTANCE
        } else {
            SelectorMatch::NEVER_THIS_INSTANCE
        }
    }

    fn move_previous(&self) -> Option<&Selector> {
        self.previous.as_ref()
    }

    fn move_previous_or_parent(&self) -> Option<&Selector> {
        self.previous.as_ref()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
