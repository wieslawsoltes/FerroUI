use super::{markup_members, AccessorListener, DataValidationBase, IDataValidationPlugin, IPropertyAccessor};
use crate::data::core::{ValueType, WeakValue};
use crate::data::model::ModelTypes;
use crate::data::{
    AggregateException, BindingError, BindingErrorType, BindingNotification, BindingPriority, DataValidationError,
};
use crate::metadata::{attributes, MarkupAttribute, MarkupAttributeValue};
use crate::reactive::IDisposable;
use crate::{AnyValue, BoxedValue};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use std::rc::{Rc, Weak};

/// Validates properties that carry data annotation attributes in their markup
/// metadata (`[Required]`, `[EmailAddress]`, `[Phone]`, `[Range]`,
/// `[MaxLength]`, `[MinLength]`, `[StringLength]`, `[Url]`, `[CreditCard]`).
pub struct DataAnnotationsValidationPlugin;

impl IDataValidationPlugin for DataAnnotationsValidationPlugin {
    fn match_(&self, reference: &WeakValue, member_name: &str) -> bool {
        instance(reference).is_some_and(|target| has_validation_attribute(&*target, member_name))
    }

    fn start(
        &self,
        reference: &WeakValue,
        property_name: &str,
        inner: Rc<dyn IPropertyAccessor>,
    ) -> Rc<dyn IPropertyAccessor> {
        let attributes = instance(reference)
            .map(|target| collect_validation_attributes(&*target, property_name))
            .unwrap_or_default();
        Rc::new_cyclic(|this| Accessor {
            this: this.clone(),
            validation: DataValidationBase::new(inner),
            name: property_name.into(),
            attributes,
        })
    }

    fn is_data_annotations_validation(&self) -> bool {
        true
    }
}

fn instance(reference: &WeakValue) -> Option<BoxedValue> {
    reference.upgrade().map(|target| markup_members::instance_of(&target))
}

fn is_validation_attribute(name: &str) -> bool {
    matches!(
        name,
        attributes::REQUIRED
            | attributes::RANGE
            | attributes::MAX_LENGTH
            | attributes::MIN_LENGTH
            | attributes::STRING_LENGTH
            | attributes::EMAIL_ADDRESS
            | attributes::PHONE
            | attributes::URL
            | attributes::CREDIT_CARD
    )
}

fn has_validation_attribute(target: &dyn AnyValue, member_name: &str) -> bool {
    if let Some(property) = markup_members::find_property(target, member_name) {
        if property.attributes.iter().any(|attr| is_validation_attribute(attr.name)) {
            return true;
        }
    }
    for markup in markup_members::types_of(target) {
        if markup.find_property_attributes(member_name).iter().any(|attr| is_validation_attribute(attr.name)) {
            return true;
        }
    }
    false
}

fn collect_validation_attributes(target: &dyn AnyValue, member_name: &str) -> Vec<&'static MarkupAttribute> {
    let mut found = Vec::new();
    if let Some(property) = markup_members::find_property(target, member_name) {
        found.extend(property.attributes.iter().filter(|attr| is_validation_attribute(attr.name)));
    }
    for markup in markup_members::types_of(target) {
        found.extend(
            markup
                .find_property_attributes(member_name)
                .iter()
                .filter(|attr| is_validation_attribute(attr.name)),
        );
    }
    found
}

struct Accessor {
    this: Weak<Accessor>,
    validation: DataValidationBase,
    name: Box<str>,
    attributes: Vec<&'static MarkupAttribute>,
}

impl Accessor {
    fn inner_value_changed(&self, value: Option<BoxedValue>) {
        // An inner binding/validation error notification passes through without
        // re-validating the notification wrapper itself.
        if let Some(notification) = value.as_ref().and_then(|v| v.downcast_ref::<BindingNotification>()) {
            if notification.error_type() != BindingErrorType::None {
                self.validation.inner_value_changed(value);
                return;
            }
            let inner = notification.value();
            self.validate_and_publish(inner);
            return;
        }
        self.validate_and_publish(value);
    }

    fn validate_and_publish(&self, value: Option<BoxedValue>) {
        let mut errors = Vec::new();
        for attr in &self.attributes {
            if let Some(message) = validate_attribute(attr, &self.name, value.as_ref()) {
                errors.push(message);
            }
        }
        if errors.is_empty() {
            self.validation.inner_value_changed(value);
        } else {
            self.validation.inner_value_changed(Some(Rc::new(BindingNotification::with_error_and_fallback(
                create_exception(errors),
                BindingErrorType::DataValidationError,
                value,
            ))));
        }
    }
}

fn create_exception(mut errors: Vec<String>) -> BindingError {
    if errors.len() == 1 {
        let message: BoxedValue = Rc::new(errors.pop().unwrap());
        BindingError::new(DataValidationError::new(Some(message)))
    } else {
        BindingError::new(AggregateException::new(
            errors
                .into_iter()
                .map(|message| DataValidationError::new(Some(Rc::new(message) as BoxedValue)))
                .collect(),
        ))
    }
}

fn format_error_message(attr: &MarkupAttribute, default_template: &str, name: &str, arg1: Option<&str>, arg2: Option<&str>) -> String {
    let template = match attr.property("ErrorMessage") {
        Some(MarkupAttributeValue::Str(custom)) => custom,
        _ => default_template,
    };
    let mut formatted = template.replace("{0}", name);
    if let Some(a1) = arg1 {
        formatted = formatted.replace("{1}", a1);
    }
    if let Some(a2) = arg2 {
        formatted = formatted.replace("{2}", a2);
    }
    formatted
}

fn validate_attribute(attr: &MarkupAttribute, name: &str, value: Option<&BoxedValue>) -> Option<String> {
    match attr.name {
        attributes::REQUIRED => validate_required(attr, name, value),
        attributes::EMAIL_ADDRESS => validate_email(attr, name, value),
        attributes::PHONE => validate_phone(attr, name, value),
        attributes::MAX_LENGTH => validate_max_length(attr, name, value),
        attributes::MIN_LENGTH => validate_min_length(attr, name, value),
        attributes::STRING_LENGTH => validate_string_length(attr, name, value),
        attributes::RANGE => validate_range(attr, name, value),
        attributes::URL => validate_url(attr, name, value),
        attributes::CREDIT_CARD => validate_credit_card(attr, name, value),
        _ => None,
    }
}

fn validate_required(attr: &MarkupAttribute, name: &str, value: Option<&BoxedValue>) -> Option<String> {
    let allow_empty = matches!(attr.property("AllowEmptyStrings"), Some(MarkupAttributeValue::Bool(true)));
    let valid = match value {
        None => false,
        Some(v) => match v.downcast_ref::<String>() {
            Some(s) if !allow_empty => !s.trim().is_empty(),
            _ => true,
        },
    };
    if valid {
        None
    } else {
        Some(format_error_message(attr, "The {0} field is required.", name, None, None))
    }
}

fn validate_email(attr: &MarkupAttribute, name: &str, value: Option<&BoxedValue>) -> Option<String> {
    let Some(v) = value else { return None };
    let valid = v.downcast_ref::<String>().is_some_and(|s| is_valid_email(s));
    if valid {
        None
    } else {
        Some(format_error_message(attr, "The {0} field is not a valid e-mail address.", name, None, None))
    }
}

/// Exact `System.ComponentModel.DataAnnotations.EmailAddressAttribute.IsValid` rule:
/// exactly one `'@'`, neither first nor last character.
fn is_valid_email(s: &str) -> bool {
    let Some(index) = s.find('@') else { return false };
    index > 0 && index + 1 < s.len() && s.rfind('@') == Some(index)
}

fn validate_phone(attr: &MarkupAttribute, name: &str, value: Option<&BoxedValue>) -> Option<String> {
    let Some(v) = value else { return None };
    let valid = v.downcast_ref::<String>().is_some_and(|s| is_valid_phone(s));
    if valid {
        None
    } else {
        Some(format_error_message(attr, "The {0} field is not a valid phone number.", name, None, None))
    }
}

/// Exact `System.ComponentModel.DataAnnotations.PhoneAttribute.IsValid` rule.
fn is_valid_phone(s: &str) -> bool {
    let s = strip_phone_extension(s.trim());
    let s = s.strip_prefix('+').unwrap_or(s);
    let mut digit_found = false;
    for c in s.chars() {
        if c.is_ascii_digit() {
            digit_found = true;
        } else if !c.is_whitespace() && !matches!(c, '-' | '.' | '(' | ')') {
            return false;
        }
    }
    digit_found
}

fn strip_phone_extension(s: &str) -> &str {
    // Strip trailing `ext.`, `ext`, or `x` (ASCII case-insensitive) followed by
    // optional spaces and at least one ASCII digit.
    let bytes = s.as_bytes();
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1].is_ascii_digit() {
        end -= 1;
    }
    if end == bytes.len() {
        return s;
    }
    let prefix = s[..end].trim_end();
    for marker in ["ext.", "ext", "x"] {
        if prefix.len() >= marker.len() {
            let split = prefix.len() - marker.len();
            if prefix.is_char_boundary(split) && prefix[split..].eq_ignore_ascii_case(marker) {
                return prefix[..split].trim_end();
            }
        }
    }
    s
}

fn value_length(value: &BoxedValue) -> Option<usize> {
    if let Some(s) = value.downcast_ref::<String>() {
        return Some(s.encode_utf16().count());
    }
    if let Some(v) = value.downcast_ref::<Vec<BoxedValue>>() {
        return Some(v.len());
    }
    if let Some(v) = value.downcast_ref::<Vec<u8>>() {
        return Some(v.len());
    }
    if let Some(model) = ModelTypes::find(&**value) {
        if let Some(list) = model.as_list(&**value) {
            return Some(list.count());
        }
    }
    None
}

fn validate_max_length(attr: &MarkupAttribute, name: &str, value: Option<&BoxedValue>) -> Option<String> {
    let Some(MarkupAttributeValue::Int(max_len)) = attr.arguments.first().copied() else {
        return None;
    };
    if max_len < 0 {
        return None;
    }
    let Some(v) = value else { return None };
    let valid = value_length(v).is_none_or(|len| len <= max_len as usize);
    if valid {
        None
    } else {
        let max_text = max_len.to_string();
        Some(format_error_message(
            attr,
            "The field {0} must be a string or array type with a maximum length of '{1}'.",
            name,
            Some(&max_text),
            None,
        ))
    }
}

fn validate_min_length(attr: &MarkupAttribute, name: &str, value: Option<&BoxedValue>) -> Option<String> {
    let Some(MarkupAttributeValue::Int(min_len)) = attr.arguments.first().copied() else {
        return None;
    };
    if min_len <= 0 {
        return None;
    }
    let Some(v) = value else { return None };
    let valid = value_length(v).is_none_or(|len| len >= min_len as usize);
    if valid {
        None
    } else {
        let min_text = min_len.to_string();
        Some(format_error_message(
            attr,
            "The field {0} must be a string or array type with a minimum length of '{1}'.",
            name,
            Some(&min_text),
            None,
        ))
    }
}

fn validate_string_length(attr: &MarkupAttribute, name: &str, value: Option<&BoxedValue>) -> Option<String> {
    let Some(MarkupAttributeValue::Int(max_len)) = attr.arguments.first().copied() else {
        return None;
    };
    let min_len = match attr.property("MinimumLength") {
        Some(MarkupAttributeValue::Int(min)) => min.max(0) as usize,
        _ => 0,
    };
    let Some(v) = value else { return None };
    let Some(s) = v.downcast_ref::<String>() else { return None };
    let len = s.encode_utf16().count();
    let valid = len >= min_len && (max_len < 0 || len <= max_len as usize);
    if valid {
        None
    } else {
        let max_text = max_len.to_string();
        let min_text = min_len.to_string();
        let default = if min_len > 0 {
            "The field {0} must be a string with a minimum length of {2} and a maximum length of {1}."
        } else {
            "The field {0} must be a string with a maximum length of {1}."
        };
        Some(format_error_message(attr, default, name, Some(&max_text), Some(&min_text)))
    }
}

#[derive(Clone, Copy)]
enum BoundValue {
    Int(i64),
    Float(f64),
}

impl BoundValue {
    fn from_attr(value: MarkupAttributeValue) -> Option<Self> {
        match value {
            MarkupAttributeValue::Int(i) => Some(Self::Int(i)),
            MarkupAttributeValue::Float(f) => Some(Self::Float(f)),
            MarkupAttributeValue::Str(s) => s
                .trim()
                .parse::<i64>()
                .map(Self::Int)
                .ok()
                .or_else(|| s.trim().parse::<f64>().map(Self::Float).ok()),
            _ => None,
        }
    }

    fn as_f64(self) -> f64 {
        match self {
            Self::Int(i) => i as f64,
            Self::Float(f) => f,
        }
    }

    fn display(self) -> String {
        match self {
            Self::Int(i) => i.to_string(),
            Self::Float(f) => f.to_string(),
        }
    }
}

fn numeric_value(value: &BoxedValue) -> Option<BoundValue> {
    if let Some(&n) = value.downcast_ref::<i32>() {
        return Some(BoundValue::Int(i64::from(n)));
    }
    if let Some(&n) = value.downcast_ref::<i64>() {
        return Some(BoundValue::Int(n));
    }
    if let Some(&n) = value.downcast_ref::<i16>() {
        return Some(BoundValue::Int(i64::from(n)));
    }
    if let Some(&n) = value.downcast_ref::<i8>() {
        return Some(BoundValue::Int(i64::from(n)));
    }
    if let Some(&n) = value.downcast_ref::<isize>() {
        return Some(BoundValue::Int(n as i64));
    }
    if let Some(&n) = value.downcast_ref::<u32>() {
        return Some(BoundValue::Int(i64::from(n)));
    }
    if let Some(&n) = value.downcast_ref::<u16>() {
        return Some(BoundValue::Int(i64::from(n)));
    }
    if let Some(&n) = value.downcast_ref::<u8>() {
        return Some(BoundValue::Int(i64::from(n)));
    }
    if let Some(&n) = value.downcast_ref::<u64>() {
        return Some(match i64::try_from(n) {
            Ok(i) => BoundValue::Int(i),
            Err(_) => BoundValue::Float(n as f64),
        });
    }
    if let Some(&n) = value.downcast_ref::<usize>() {
        return Some(match i64::try_from(n) {
            Ok(i) => BoundValue::Int(i),
            Err(_) => BoundValue::Float(n as f64),
        });
    }
    if let Some(&n) = value.downcast_ref::<f64>() {
        return Some(BoundValue::Float(n));
    }
    if let Some(&n) = value.downcast_ref::<f32>() {
        return Some(BoundValue::Float(f64::from(n)));
    }
    if let Some(&n) = value.downcast_ref::<Decimal>() {
        return n.to_f64().map(BoundValue::Float);
    }
    if let Some(s) = value.downcast_ref::<String>() {
        let trimmed = s.trim();
        return trimmed
            .parse::<i64>()
            .map(BoundValue::Int)
            .ok()
            .or_else(|| trimmed.parse::<f64>().map(BoundValue::Float).ok());
    }
    None
}

fn validate_range(attr: &MarkupAttribute, name: &str, value: Option<&BoxedValue>) -> Option<String> {
    let (min_raw, max_raw) = match attr.arguments {
        [min, max] => (*min, *max),
        [MarkupAttributeValue::Type(_), min, max] => (*min, *max),
        _ => return None,
    };
    let (Some(min), Some(max)) = (BoundValue::from_attr(min_raw), BoundValue::from_attr(max_raw)) else {
        return None;
    };
    let Some(v) = value else { return None };
    if v.downcast_ref::<String>().is_some_and(String::is_empty) {
        return None;
    }
    let min_exclusive = matches!(attr.property("MinimumIsExclusive"), Some(MarkupAttributeValue::Bool(true)));
    let max_exclusive = matches!(attr.property("MaximumIsExclusive"), Some(MarkupAttributeValue::Bool(true)));
    let valid = match numeric_value(v) {
        Some(BoundValue::Int(n)) => match (min, max) {
            (BoundValue::Int(lo), BoundValue::Int(hi)) => {
                (if min_exclusive { n > lo } else { n >= lo }) && (if max_exclusive { n < hi } else { n <= hi })
            }
            _ => {
                let n = n as f64;
                let lo = min.as_f64();
                let hi = max.as_f64();
                (if min_exclusive { n > lo } else { n >= lo }) && (if max_exclusive { n < hi } else { n <= hi })
            }
        },
        Some(BoundValue::Float(n)) if !n.is_nan() => {
            let lo = min.as_f64();
            let hi = max.as_f64();
            (if min_exclusive { n > lo } else { n >= lo }) && (if max_exclusive { n < hi } else { n <= hi })
        }
        _ => false,
    };
    if valid {
        None
    } else {
        let min_text = min.display();
        let max_text = max.display();
        Some(format_error_message(
            attr,
            "The field {0} must be between {1} and {2}.",
            name,
            Some(&min_text),
            Some(&max_text),
        ))
    }
}

fn validate_url(attr: &MarkupAttribute, name: &str, value: Option<&BoxedValue>) -> Option<String> {
    let Some(v) = value else { return None };
    let valid = v.downcast_ref::<String>().is_some_and(|s| {
        let lower = s.to_ascii_lowercase();
        lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("ftp://")
    });
    if valid {
        None
    } else {
        Some(format_error_message(
            attr,
            "The {0} field is not a valid fully-qualified http, https, or ftp URL.",
            name,
            None,
            None,
        ))
    }
}

fn validate_credit_card(attr: &MarkupAttribute, name: &str, value: Option<&BoxedValue>) -> Option<String> {
    let Some(v) = value else { return None };
    let valid = v.downcast_ref::<String>().is_some_and(|s| is_valid_credit_card(s));
    if valid {
        None
    } else {
        Some(format_error_message(attr, "The {0} field is not a valid credit card number.", name, None, None))
    }
}

fn is_valid_credit_card(s: &str) -> bool {
    let mut digits = Vec::new();
    for c in s.chars() {
        if c == '-' || c == ' ' {
            continue;
        }
        let Some(d) = c.to_digit(10) else { return false };
        digits.push(d);
    }
    if digits.is_empty() {
        return false;
    }
    let mut checksum = 0u32;
    let mut even = false;
    for &d in digits.iter().rev() {
        let mut n = d;
        if even {
            n *= 2;
            if n > 9 {
                n -= 9;
            }
        }
        checksum += n;
        even = !even;
    }
    checksum % 10 == 0
}

impl IDisposable for Accessor {
    fn dispose(&self) {
        if self.validation.base.is_subscribed() {
            self.unsubscribe();
        }
    }
}

impl IPropertyAccessor for Accessor {
    fn property_type(&self) -> Option<ValueType> {
        self.validation.inner.property_type()
    }

    fn value(&self) -> Option<BoxedValue> {
        self.validation.inner.value()
    }

    fn set_value(&self, value: Option<&BoxedValue>, priority: BindingPriority) -> Result<bool, BindingError> {
        self.validation.inner.set_value(value, priority)
    }

    fn subscribe(&self, listener: AccessorListener) {
        self.validation.base.set_listener(listener);
        let weak = self.this.clone();
        self.validation.subscribe_core(Rc::new(move |value| {
            if let Some(this) = weak.upgrade() {
                this.inner_value_changed(value);
            }
        }));
    }

    fn unsubscribe(&self) {
        self.validation.unsubscribe_core();
        self.validation.base.clear_listener();
    }
}
