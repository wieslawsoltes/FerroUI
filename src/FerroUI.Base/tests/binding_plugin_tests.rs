//! Port of the upstream binding plugin tests: `ExceptionValidationPluginTests`,
//! `IndeiValidationPluginTests`, and `DataAnnotationsValidationPluginTests`.

use super::*;
use crate::data::core::plugins::{
    DataAnnotationsValidationPlugin, ExceptionValidationPlugin, IDataValidationPlugin, IPropertyAccessorPlugin,
    IndeiValidationPlugin, InpcPropertyAccessorPlugin,
};
use crate::data::core::{Value, WeakValue};
use crate::data::model::{Event, INotifyDataErrorInfo, INotifyPropertyChanged, Model};
use crate::data::{
    AggregateException, BindingError, BindingErrorType, BindingNotification, BindingPriority, DataValidationError,
};
use crate::{ferro_markup_type, ferro_model};

/// The message of the managed "argument out of range" error for `value`.
const OUT_OF_RANGE: &str = "Specified argument was out of the range of valid values. (Parameter 'value')";

fn notification(value: &Option<BoxedValue>) -> &BindingNotification {
    value.as_ref().and_then(|v| v.downcast_ref::<BindingNotification>()).expect("a binding notification")
}

#[track_caller]
fn assert_notifications(actual: &[Option<BoxedValue>], expected: &[BindingNotification]) {
    assert_eq!(actual.len(), expected.len());
    for (i, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert!(notification(actual) == expected, "notification {i}: {} != {}", notification(actual), expected);
    }
}

mod exception_validation_plugin_tests {
    use super::*;

    pub struct Data {
        must_be_positive: Cell<i32>,
        property_changed: Event<str>,
    }

    impl Data {
        fn must_be_positive(&self) -> i32 {
            self.must_be_positive.get()
        }

        fn set_must_be_positive(&self, value: i32) -> Result<(), BindingError> {
            if value <= 0 {
                return Err(BindingError::message(OUT_OF_RANGE));
            }
            if value != self.must_be_positive.get() {
                self.must_be_positive.set(value);
                self.property_changed.raise("MustBePositive");
            }
            Ok(())
        }
    }

    impl INotifyPropertyChanged for Data {
        fn property_changed(&self) -> &Event<str> {
            &self.property_changed
        }
    }

    ferro_model!(Data, |b| b.notify_property_changed().validated_property::<Value<i32>>(
        "MustBePositive",
        |o| o.must_be_positive(),
        |o, v| o.set_must_be_positive(v)
    ));

    #[test]
    fn produces_binding_notifications() {
        let inpc_accessor_plugin = InpcPropertyAccessorPlugin;
        let validator_plugin = ExceptionValidationPlugin;
        let data = Model::new_model(Data { must_be_positive: Cell::new(0), property_changed: Event::new() });
        let reference = WeakValue::new(&(data.clone() as BoxedValue));
        let accessor = inpc_accessor_plugin.start(&reference, "MustBePositive").expect("an accessor");
        let validator = validator_plugin.start(&reference, "MustBePositive", accessor);
        let result = Recorder::new();

        let recorder = result.clone();
        validator.subscribe(Rc::new(move |x| recorder.push(x)));
        validator.set_value(Some(&boxed(5)), BindingPriority::LocalValue).unwrap();
        validator.set_value(Some(&boxed(-2)), BindingPriority::LocalValue).unwrap();
        validator.set_value(Some(&boxed(6)), BindingPriority::LocalValue).unwrap();

        assert_notifications(
            &result.get(),
            &[
                BindingNotification::new(Some(boxed(0))),
                BindingNotification::new(Some(boxed(5))),
                BindingNotification::with_error(
                    BindingError::message(OUT_OF_RANGE),
                    BindingErrorType::DataValidationError,
                ),
                BindingNotification::new(Some(boxed(6))),
            ],
        );
    }
}

mod indei_validation_plugin_tests {
    use super::*;

    pub struct Data {
        value: Cell<i32>,
        maximum: Cell<i32>,
        error: RefCell<Option<String>>,
        property_changed: Event<str>,
        errors_changed: Event<str>,
    }

    impl Data {
        fn new(maximum: i32) -> Rc<Self> {
            let result = Model::new_model(Self {
                value: Cell::new(0),
                maximum: Cell::new(0),
                error: RefCell::new(None),
                property_changed: Event::new(),
                errors_changed: Event::new(),
            });
            result.set_maximum(maximum);
            result
        }

        fn errors_changed_subscription_count(&self) -> usize {
            self.errors_changed.handler_count()
        }

        fn value(&self) -> i32 {
            self.value.get()
        }

        fn set_value(&self, value: i32) {
            self.value.set(value);
            self.property_changed.raise("Value");
            self.update_error();
        }

        fn set_maximum(&self, value: i32) {
            self.maximum.set(value);
            self.update_error();
        }

        fn update_error(&self) {
            if self.value.get() <= self.maximum.get() {
                if self.error.borrow().is_some() {
                    self.error.replace(None);
                    self.errors_changed.raise("Value");
                }
            } else if self.error.borrow().is_none() {
                self.error.replace(Some(s("Must be less than Maximum")));
                self.errors_changed.raise("Value");
            }
        }
    }

    impl INotifyPropertyChanged for Data {
        fn property_changed(&self) -> &Event<str> {
            &self.property_changed
        }
    }

    impl INotifyDataErrorInfo for Data {
        fn has_errors(&self) -> bool {
            self.error.borrow().is_some()
        }

        fn get_errors(&self, property_name: Option<&str>) -> Vec<BoxedValue> {
            match &*self.error.borrow() {
                Some(error) if property_name == Some("Value") => vec![boxed(error.clone())],
                _ => Vec::new(),
            }
        }

        fn errors_changed(&self) -> &Event<str> {
            &self.errors_changed
        }
    }

    ferro_model!(Data, |b| b
        .notify_property_changed()
        .notify_data_error_info()
        .property::<Value<i32>>("Value", |o| o.value(), |o, v| o.set_value(v)));

    fn validation_error() -> BindingNotification {
        BindingNotification::with_error_and_fallback(
            BindingError::new(DataValidationError::new(Some(boxed(s("Must be less than Maximum"))))),
            BindingErrorType::DataValidationError,
            Some(boxed(6)),
        )
    }

    #[test]
    fn produces_binding_notifications() {
        let inpc_accessor_plugin = InpcPropertyAccessorPlugin;
        let validator_plugin = IndeiValidationPlugin;
        let data = Data::new(5);
        let reference = WeakValue::new(&(data.clone() as BoxedValue));
        let accessor = inpc_accessor_plugin.start(&reference, "Value").expect("an accessor");
        let validator = validator_plugin.start(&reference, "Value", accessor);
        let result = Recorder::new();

        let recorder = result.clone();
        validator.subscribe(Rc::new(move |x| recorder.push(x)));
        validator.set_value(Some(&boxed(5)), BindingPriority::LocalValue).unwrap();
        validator.set_value(Some(&boxed(6)), BindingPriority::LocalValue).unwrap();
        data.set_maximum(10);
        data.set_maximum(5);

        assert_notifications(
            &result.get(),
            &[
                BindingNotification::new(Some(boxed(0))),
                BindingNotification::new(Some(boxed(5))),
                // The value is first signalled without an error as
                // validation hasn't been updated.
                BindingNotification::new(Some(boxed(6))),
                // Then the errors changed event is raised.
                validation_error(),
                // The maximum is changed to 10 so the value is now valid.
                BindingNotification::new(Some(boxed(6))),
                // And the maximum is changed back to 5.
                validation_error(),
            ],
        );
    }

    /// Not from upstream: a model object a binding read from a property typed with its
    /// handle is held as the handle (`Rc<T>` in the box); the validator finds the
    /// contract of the object behind it.
    #[test]
    fn validates_a_model_held_as_its_handle() {
        let inpc_accessor_plugin = InpcPropertyAccessorPlugin;
        let validator_plugin = IndeiValidationPlugin;
        let data = Data::new(5);
        let object = WeakValue::new(&(data.clone() as BoxedValue));
        let handle: BoxedValue = Rc::new(data.clone());
        let reference = WeakValue::new(&handle);
        assert!(validator_plugin.match_(&reference, "Value"));

        let accessor = inpc_accessor_plugin.start(&object, "Value").expect("an accessor");
        let validator = validator_plugin.start(&reference, "Value", accessor);
        let result = Recorder::new();
        let recorder = result.clone();
        validator.subscribe(Rc::new(move |x| recorder.push(x)));
        assert_eq!(data.errors_changed_subscription_count(), 1);
        validator.set_value(Some(&boxed(6)), BindingPriority::LocalValue).unwrap();
        assert_notifications(
            &result.get(),
            &[BindingNotification::new(Some(boxed(0))), BindingNotification::new(Some(boxed(6))), validation_error()],
        );
        validator.unsubscribe();
        assert_eq!(data.errors_changed_subscription_count(), 0);
    }

    #[test]
    fn subscribes_and_unsubscribes() {
        let inpc_accessor_plugin = InpcPropertyAccessorPlugin;
        let validator_plugin = IndeiValidationPlugin;
        let data = Data::new(5);
        let reference = WeakValue::new(&(data.clone() as BoxedValue));
        let accessor = inpc_accessor_plugin.start(&reference, "Value").expect("an accessor");
        let validator = validator_plugin.start(&reference, "Value", accessor);

        assert_eq!(data.errors_changed_subscription_count(), 0);
        validator.subscribe(Rc::new(|_| {}));
        assert_eq!(data.errors_changed_subscription_count(), 1);
        validator.unsubscribe();
        assert_eq!(data.errors_changed_subscription_count(), 0);
    }

    /// Not from upstream: a type declaring `notify_data_error_info` in `ferro_markup_type!`
    /// (without registering through `ModelTypes`) is validated by `IndeiValidationPlugin`.
    #[test]
    fn validates_a_markup_type_with_notify_data_error_info() {
        struct MarkupIndeiData {
            name: RefCell<String>,
            error: RefCell<Option<String>>,
            property_changed: Event<str>,
            errors_changed: Event<str>,
        }

        impl PartialEq for MarkupIndeiData {
            fn eq(&self, other: &Self) -> bool {
                std::ptr::eq(self, other)
            }
        }

        impl MarkupIndeiData {
            fn new() -> Rc<Self> {
                Rc::new(Self {
                    name: RefCell::new("John".to_string()),
                    error: RefCell::new(None),
                    property_changed: Event::new(),
                    errors_changed: Event::new(),
                })
            }

            fn name(&self) -> String {
                self.name.borrow().clone()
            }

            fn set_name(&self, value: String) {
                let empty = value.trim().is_empty();
                *self.name.borrow_mut() = value;
                if empty {
                    *self.error.borrow_mut() = Some("Name Required".to_string());
                } else {
                    *self.error.borrow_mut() = None;
                }
                self.errors_changed.raise("Name");
                self.property_changed.raise("Name");
            }
        }

        impl INotifyPropertyChanged for MarkupIndeiData {
            fn property_changed(&self) -> &Event<str> {
                &self.property_changed
            }
        }

        impl INotifyDataErrorInfo for MarkupIndeiData {
            fn has_errors(&self) -> bool {
                self.error.borrow().is_some()
            }

            fn get_errors(&self, property_name: Option<&str>) -> Vec<BoxedValue> {
                match (&*self.error.borrow(), property_name) {
                    (Some(error), Some("Name")) => vec![boxed(error.clone())],
                    _ => Vec::new(),
                }
            }

            fn errors_changed(&self) -> &Event<str> {
                &self.errors_changed
            }
        }

        ferro_markup_type!(class MarkupIndeiData {
            this: Rc<MarkupIndeiData>,
            handles: [MarkupIndeiData, Rc<MarkupIndeiData>, Option<Rc<MarkupIndeiData>>],
            properties: [
                Name: String {
                    get: |this: &Rc<MarkupIndeiData>| this.name(),
                    set: |this: &Rc<MarkupIndeiData>, value: String| this.set_name(value)
                },
            ],
            notify_property_changed: MarkupIndeiData,
            notify_data_error_info: MarkupIndeiData,
        });

        crate::data::core::ValueTypes::register_reference::<MarkupIndeiData>();
        crate::metadata::MarkupType::register(<MarkupIndeiData as crate::metadata::MarkupTyped>::MARKUP);

        let data = MarkupIndeiData::new();
        let boxed_data: BoxedValue = data.clone();
        let reference = WeakValue::new(&boxed_data);
        let validator_plugin = IndeiValidationPlugin;
        assert!(validator_plugin.match_(&reference, "Name"));

        let accessor = InpcPropertyAccessorPlugin.start(&reference, "Name").expect("an accessor");
        let validator = validator_plugin.start(&reference, "Name", accessor);
        let result = Recorder::new();
        let recorder = result.clone();
        validator.subscribe(Rc::new(move |x| recorder.push(x)));
        validator.set_value(Some(&boxed(String::new())), BindingPriority::LocalValue).unwrap();

        let last = result.get().last().cloned().expect("a notification");
        let note = notification(&last);
        assert_eq!(note.error_type(), BindingErrorType::DataValidationError);
        assert_eq!(note.error().unwrap().to_string(), "Name Required");
        validator.unsubscribe();
    }
}

mod data_annotations_validation_plugin_tests {
    use super::*;
    use crate::metadata::{MarkupType, MarkupTyped};

    pub struct Data {
        between_5_and_10: Cell<i32>,
        unvalidated: Cell<i32>,
        phone_number: RefCell<Option<String>>,
        email: RefCell<Option<String>>,
        required_text: RefCell<Option<String>>,
        min_length_text: RefCell<Option<String>>,
        string_length_text: RefCell<Option<String>>,
        url_text: RefCell<Option<String>>,
        card_text: RefCell<Option<String>>,
        exclusive_range: Cell<f64>,
    }

    impl PartialEq for Data {
        fn eq(&self, other: &Self) -> bool {
            std::ptr::eq(self, other)
        }
    }

    impl Data {
        fn new() -> Rc<Self> {
            crate::data::core::ValueTypes::register_reference::<Self>();
            MarkupType::register(<Self as MarkupTyped>::MARKUP);
            Rc::new(Self {
                between_5_and_10: Cell::new(5),
                unvalidated: Cell::new(0),
                phone_number: RefCell::new(None),
                email: RefCell::new(None),
                required_text: RefCell::new(None),
                min_length_text: RefCell::new(None),
                string_length_text: RefCell::new(None),
                url_text: RefCell::new(None),
                card_text: RefCell::new(None),
                exclusive_range: Cell::new(2.0),
            })
        }
    }

    ferro_markup_type!(class Data {
        this: Rc<Data>,
        handles: [Data, Rc<Data>, Option<Rc<Data>>],
        properties: [
            Between5And10: i32 {
                get: |this: &Rc<Data>| this.between_5_and_10.get(),
                set: |this: &Rc<Data>, value: i32| this.between_5_and_10.set(value)
            } [Range(5, 10)],
            Unvalidated: i32 {
                get: |this: &Rc<Data>| this.unvalidated.get(),
                set: |this: &Rc<Data>, value: i32| this.unvalidated.set(value)
            },
            PhoneNumber: Option<String> {
                get: |this: &Rc<Data>| this.phone_number.borrow().clone(),
                set: |this: &Rc<Data>, value: Option<String>| *this.phone_number.borrow_mut() = value
            } [Phone, MaxLength(10)],
            Email: Option<String> {
                get: |this: &Rc<Data>| this.email.borrow().clone(),
                set: |this: &Rc<Data>, value: Option<String>| *this.email.borrow_mut() = value
            } [EmailAddress],
            RequiredText: Option<String> {
                get: |this: &Rc<Data>| this.required_text.borrow().clone(),
                set: |this: &Rc<Data>, value: Option<String>| *this.required_text.borrow_mut() = value
            } [Required(ErrorMessage = "Name is required!")],
            MinLengthText: Option<String> {
                get: |this: &Rc<Data>| this.min_length_text.borrow().clone(),
                set: |this: &Rc<Data>, value: Option<String>| *this.min_length_text.borrow_mut() = value
            } [MinLength(3)],
            StringLengthText: Option<String> {
                get: |this: &Rc<Data>| this.string_length_text.borrow().clone(),
                set: |this: &Rc<Data>, value: Option<String>| *this.string_length_text.borrow_mut() = value
            } [StringLength(5, MinimumLength = 2)],
            UrlText: Option<String> {
                get: |this: &Rc<Data>| this.url_text.borrow().clone(),
                set: |this: &Rc<Data>, value: Option<String>| *this.url_text.borrow_mut() = value
            } [Url],
            CardText: Option<String> {
                get: |this: &Rc<Data>| this.card_text.borrow().clone(),
                set: |this: &Rc<Data>, value: Option<String>| *this.card_text.borrow_mut() = value
            } [CreditCard],
            ExclusiveRange: f64 {
                get: |this: &Rc<Data>| this.exclusive_range.get(),
                set: |this: &Rc<Data>, value: f64| this.exclusive_range.set(value)
            } [Range(1.0, 5.0, MinimumIsExclusive = true, MaximumIsExclusive = true)],
        ],
    });

    #[test]
    fn should_match_property_with_validator_attribute() {
        let target = DataAnnotationsValidationPlugin;
        let data: BoxedValue = Data::new();

        assert!(target.match_(&WeakValue::new(&data), "Between5And10"));
    }

    #[test]
    fn should_match_property_with_multiple_validator_attributes() {
        let target = DataAnnotationsValidationPlugin;
        let data: BoxedValue = Data::new();

        assert!(target.match_(&WeakValue::new(&data), "PhoneNumber"));
    }

    #[test]
    fn should_not_match_property_without_validator_attribute() {
        let target = DataAnnotationsValidationPlugin;
        let data: BoxedValue = Data::new();

        assert!(!target.match_(&WeakValue::new(&data), "Unvalidated"));
    }

    #[test]
    fn produces_range_binding_notificationsx() {
        let inpc_accessor_plugin = InpcPropertyAccessorPlugin;
        let validator_plugin = DataAnnotationsValidationPlugin;
        let data: BoxedValue = Data::new();
        let reference = WeakValue::new(&data);
        let accessor = inpc_accessor_plugin.start(&reference, "Between5And10").expect("an accessor");
        let validator = validator_plugin.start(&reference, "Between5And10", accessor);
        let result = Recorder::new();

        let errmsg = "The field Between5And10 must be between 5 and 10.";

        let recorder = result.clone();
        validator.subscribe(Rc::new(move |x| recorder.push(x)));
        validator.set_value(Some(&boxed(3i32)), BindingPriority::LocalValue).unwrap();
        validator.set_value(Some(&boxed(7i32)), BindingPriority::LocalValue).unwrap();
        validator.set_value(Some(&boxed(11i32)), BindingPriority::LocalValue).unwrap();

        assert_notifications(
            &result.get(),
            &[
                BindingNotification::new(Some(boxed(5i32))),
                BindingNotification::with_error_and_fallback(
                    BindingError::new(DataValidationError::new(Some(boxed(s(errmsg))))),
                    BindingErrorType::DataValidationError,
                    Some(boxed(3i32)),
                ),
                BindingNotification::new(Some(boxed(7i32))),
                BindingNotification::with_error_and_fallback(
                    BindingError::new(DataValidationError::new(Some(boxed(s(errmsg))))),
                    BindingErrorType::DataValidationError,
                    Some(boxed(11i32)),
                ),
            ],
        );
    }

    #[test]
    fn produces_aggregate_binding_notificationsx() {
        let inpc_accessor_plugin = InpcPropertyAccessorPlugin;
        let validator_plugin = DataAnnotationsValidationPlugin;
        let data: BoxedValue = Data::new();
        let reference = WeakValue::new(&data);
        let accessor = inpc_accessor_plugin.start(&reference, "PhoneNumber").expect("an accessor");
        let validator = validator_plugin.start(&reference, "PhoneNumber", accessor);
        let result = Recorder::new();

        let recorder = result.clone();
        validator.subscribe(Rc::new(move |x| recorder.push(x)));
        validator.set_value(Some(&boxed(s("123456"))), BindingPriority::LocalValue).unwrap();
        validator.set_value(Some(&boxed(s("abcdefghijklm"))), BindingPriority::LocalValue).unwrap();

        let items = result.get();
        assert_eq!(3, items.len());
        assert_notifications(&items[..2], &[BindingNotification::new(None), BindingNotification::new(Some(boxed(s("123456"))))]);
        let error_result = notification(&items[2]);
        assert_eq!(BindingErrorType::DataValidationError, error_result.error_type());
        assert_eq!(Some(&s("abcdefghijklm")), error_result.value().as_ref().and_then(|v| v.downcast_ref::<String>()));
        let error = error_result.error().expect("an error");
        let aggregate = error
            .inner()
            .downcast_ref::<AggregateException>()
            .expect("an aggregate exception");
        let messages: Vec<String> = aggregate.inner_exceptions().iter().map(|e| e.to_string()).collect();
        assert!(
            messages.iter().any(|m| m.contains("The PhoneNumber field is not a valid phone number.")),
            "missing phone error in {messages:?}"
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("The field PhoneNumber must be a string or array type with a maximum length of '10'.")),
            "missing max length error in {messages:?}"
        );
    }

    #[test]
    fn validates_email_required_length_url_credit_card_and_exclusive_range() {
        let validate = |property: &str, values: &[Option<BoxedValue>]| -> Vec<Option<String>> {
            let data: BoxedValue = Data::new();
            let reference = WeakValue::new(&data);
            let accessor = InpcPropertyAccessorPlugin.start(&reference, property).expect("an accessor");
            let validator = DataAnnotationsValidationPlugin.start(&reference, property, accessor);
            let result = Recorder::new();
            let recorder = result.clone();
            validator.subscribe(Rc::new(move |x| recorder.push(x)));
            for value in values {
                validator.set_value(value.as_ref(), BindingPriority::LocalValue).unwrap();
            }
            result
                .get()
                .iter()
                .map(|item| {
                    let note = notification(item);
                    if note.error_type() == BindingErrorType::None {
                        None
                    } else {
                        note.error().map(|e| e.to_string())
                    }
                })
                .collect()
        };

        // EmailAddress: null is valid (non-Required); empty string and non-email strings are invalid.
        let email = validate("Email", &[Some(boxed(s("dfg"))), Some(boxed(s("a@b"))), Some(boxed(s("a@b@c"))), Some(boxed(s(""))), None]);
        assert_eq!(email[0], None);
        assert_eq!(email[1].as_deref(), Some("The Email field is not a valid e-mail address."));
        assert_eq!(email[2], None);
        assert_eq!(email[3].as_deref(), Some("The Email field is not a valid e-mail address."));
        assert_eq!(email[4].as_deref(), Some("The Email field is not a valid e-mail address."));
        assert_eq!(email[5], None);

        // Required with custom ErrorMessage.
        let req = validate("RequiredText", &[Some(boxed(s("   "))), Some(boxed(s("ok")))]);
        assert_eq!(req[0].as_deref(), Some("Name is required!"));
        assert_eq!(req[1].as_deref(), Some("Name is required!"));
        assert_eq!(req[2], None);

        // MinLength(3).
        let min_len = validate("MinLengthText", &[Some(boxed(s("ab"))), Some(boxed(s("abc")))]);
        assert_eq!(min_len[0], None);
        assert_eq!(min_len[1].as_deref(), Some("The field MinLengthText must be a string or array type with a minimum length of '3'."));
        assert_eq!(min_len[2], None);

        // StringLength(5, MinimumLength = 2).
        let str_len = validate("StringLengthText", &[Some(boxed(s("a"))), Some(boxed(s("abcdef"))), Some(boxed(s("abc")))]);
        assert_eq!(str_len[0], None);
        assert_eq!(str_len[1].as_deref(), Some("The field StringLengthText must be a string with a minimum length of 2 and a maximum length of 5."));
        assert_eq!(str_len[2].as_deref(), Some("The field StringLengthText must be a string with a minimum length of 2 and a maximum length of 5."));
        assert_eq!(str_len[3], None);

        // Url.
        let url = validate("UrlText", &[Some(boxed(s("example.com"))), Some(boxed(s("https://example.com")))]);
        assert_eq!(url[1].as_deref(), Some("The UrlText field is not a valid fully-qualified http, https, or ftp URL."));
        assert_eq!(url[2], None);

        // CreditCard (Luhn).
        let card = validate("CardText", &[Some(boxed(s("4111-1111-1111-1112"))), Some(boxed(s("4111-1111-1111-1111")))]);
        assert_eq!(card[1].as_deref(), Some("The CardText field is not a valid credit card number."));
        assert_eq!(card[2], None);

        // Exclusive Range(1.0, 5.0).
        let range = validate("ExclusiveRange", &[Some(boxed(1.0f64)), Some(boxed(5.0f64)), Some(boxed(3.5f64))]);
        assert_eq!(range[0], None);
        assert_eq!(range[1].as_deref(), Some("The field ExclusiveRange must be between 1 and 5."));
        assert_eq!(range[2].as_deref(), Some("The field ExclusiveRange must be between 1 and 5."));
        assert_eq!(range[3], None);
    }
}
