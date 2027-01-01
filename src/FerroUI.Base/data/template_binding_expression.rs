use crate::data::converters::IValueConverter;
use crate::data::core::plugins::{get_property_value, set_property_value};
use crate::data::core::{
    impl_untyped_binding_expression, ExpressionError, Publish, TargetTypeConverter, UntypedBindingExpression,
    UntypedBindingExpressionBase, ValueTypes,
};
use crate::data::{BindingMode, BindingOperations, BindingPriority};
use crate::ferro_object::PropertyListener;
use crate::logging::LogEventLevel;
use crate::utilities::{CultureInfo, OptionCell};
use crate::{BoxedValue, FerroObject, FerroPropertyChangedEventArgs, FerroProperty, Ref, StyledElement, WeakRef};
use std::any::{Any, TypeId};
use std::cell::{Cell, OnceCell};
use std::rc::{Rc, Weak};

#[cfg(test)]
#[path = "template_binding_tests.rs"]
mod tests;

#[cfg(test)]
crate::ferro_thread_local! {
    /// For a comparison: an expression that begins now converts every value on its way, also between two properties of one type.
    static ALWAYS_CONVERTS: Cell<bool> = const { Cell::new(false) };
    /// How many values were opened, asked for their type and boxed again on their way to a part.
    static CONVERTED: Cell<u32> = const { Cell::new(0) };
}

/// A binding expression that reads a property of the templated parent of
/// its target.
pub struct TemplateBindingExpression {
    this: Weak<TemplateBindingExpression>,
    base: UntypedBindingExpressionBase,
    /// The converter and what it is called with, of an expression that has a converter. Few
    /// have one, and a template makes an expression for every binding of every control it
    /// builds, so the three fields are apart from the expression.
    conversion: Option<Box<Conversion>>,
    mode: BindingMode,
    property: Option<&'static FerroProperty>,
    /// Decided with the first value that goes to a property.
    way: Cell<Option<Way>>,
    has_published_value: Cell<bool>,
    /// What an expression of a mode that writes to the source keeps for its target
    /// (`TargetLink`), made when such an expression starts for the first time.
    target_link: OnceCell<Box<TargetLink>>,
    /// The subscription to the property changes of the templated parent. The templated
    /// parent of the target is told by the store of the target
    /// (`UntypedBindingExpression::templated_parent_changed`).
    parent_subscription: OptionCell<Subscription>,
}

/// How a value goes between the property of the templated parent and the one of the target.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// It is opened, converted, and boxed for the property it comes to.
    Converted,
    /// As it is: nothing converts it, and both properties are of one type.
    AsItIs,
    /// The same between two properties that take any value, for one that is plain ([`ValueTypes::is_plain`]). A binding opens a nullable, and a value of any
    /// type in another one, and does what a mark says.
    AsItIsIfPlain,
}

/// The converter of a template binding, its culture and its parameter.
struct Conversion {
    converter: Rc<dyn IValueConverter>,
    culture: Option<CultureInfo>,
    parameter: Option<BoxedValue>,
}

/// The handler of the property changes of the target, made once and added again at every
/// subscription, and the subscription: a change of the target property is written to the
/// templated parent, in the modes that write to the source.
struct TargetLink {
    handler: Rc<dyn Fn(&FerroPropertyChangedEventArgs<'_>)>,
    subscription: OptionCell<Subscription>,
}

/// A subscription to the property changes of an object.
struct Subscription {
    object: WeakRef<FerroObject>,
    token: u64,
}

impl Subscription {
    fn dispose(self) {
        if let Some(object) = self.object.upgrade() {
            object.remove_property_changed_handler(self.token);
        }
    }
}

impl TemplateBindingExpression {
    pub fn new(
        property: Option<&'static FerroProperty>,
        converter: Option<Rc<dyn IValueConverter>>,
        converter_culture: Option<CultureInfo>,
        converter_parameter: Option<BoxedValue>,
        mode: BindingMode,
    ) -> Rc<Self> {
        crate::perf_count!(TemplateBindingExpressionsCreated);
        // The culture and the parameter are read for a converter alone.
        let conversion = converter.map(|converter| {
            Box::new(Conversion { converter, culture: converter_culture, parameter: converter_parameter })
        });
        Rc::new_cyclic(|this: &Weak<TemplateBindingExpression>| Self {
            this: this.clone(),
            base: UntypedBindingExpressionBase::new(this.clone(), BindingPriority::Template, None, false),
            conversion,
            mode,
            property,
            way: Cell::new(None),
            has_published_value: Cell::new(false),
            target_link: OnceCell::new(),
            parent_subscription: OptionCell::new(),
        })
    }

    /// An expression that takes over from a value that follows the templated parent without one
    /// (`value_store::template_part`): attached to `target` and running, with the value that was there, and with the
    /// subscription that value had, at its place among those of the templated parent.
    pub(crate) fn going_on(
        source: &'static FerroProperty,
        target: &FerroObject,
        property: &'static FerroProperty,
        frame: &Rc<crate::property_store::ImmediateValueFrame>,
        value: Option<BoxedValue>,
        subscription: Option<(WeakRef<FerroObject>, u64)>,
    ) -> Rc<Self> {
        let this = Self::new(Some(source), None, None, None, BindingMode::Default);
        let sink = crate::data::core::SinkRef::Store(target.to_weak());
        this.base.attach(sink, Some(Rc::downgrade(frame)), target, Some(property), BindingPriority::Template);
        this.has_published_value.set(value.is_some());
        this.base.go_on_with(value.map(|value| this.handed_on(value)));
        if let Some((object, token)) = subscription {
            if let Some(parent) = object.upgrade() {
                parent.give_to_property_listener(token, source, this.this.clone());
            }
            this.parent_subscription.set(Some(Subscription { object, token }));
        }
        this
    }

    /// The property of the templated parent.
    pub(crate) fn source(&self) -> Option<&'static FerroProperty> {
        self.property
    }

    fn try_get_templated_parent(&self) -> Option<Ref<FerroObject>> {
        let target = self.base.try_get_target()?;
        target.downcast_ref::<StyledElement>()?.templated_parent()
    }

    #[inline]
    fn way(&self) -> Way {
        self.way.get().unwrap_or_else(|| self.choose_way())
    }

    #[cold]
    #[optimize(size)]
    fn choose_way(&self) -> Way {
        // One of the bindings of a multi binding gives its value to no property, and nothing is kept for one that has not been given a property.
        let Some(target) = self.base.target_property().map(FerroProperty::property_type) else { return Way::Converted };
        let source = self.property.filter(|_| self.conversion.is_none()).map(FerroProperty::property_type);
        let way = match source.filter(|source| *source == target) {
            Some(type_) if type_ == TypeId::of::<Option<BoxedValue>>() => Way::AsItIsIfPlain,
            Some(type_) if !ValueTypes::is_untyped(type_) => Way::AsItIs,
            _ => Way::Converted,
        };
        #[cfg(test)]
        let way = if ALWAYS_CONVERTS.with(Cell::get) { Way::Converted } else { way };
        self.way.set(Some(way));
        way
    }

    /// Whether `value`, that of one of the two properties, goes to the other one as it is.
    fn goes_as_it_is(&self, value: &dyn Any) -> bool {
        match self.way() {
            Way::Converted => false,
            Way::AsItIs => true,
            Way::AsItIsIfPlain => {
                value.downcast_ref::<Option<BoxedValue>>().is_some_and(|value| value.as_ref().is_none_or(ValueTypes::is_plain))
            }
        }
    }

    /// What the expression gives for `value`, the one of the property of the templated parent.
    fn handed_on(&self, value: BoxedValue) -> Option<BoxedValue> {
        if self.goes_as_it_is((*value).as_any()) {
            return Some(value);
        }
        self.convert_to_target_type(ValueTypes::normalize(value))
    }

    fn convert_to_target_type(&self, value: Option<BoxedValue>) -> Option<BoxedValue> {
        #[cfg(test)]
        CONVERTED.with(|count| count.set(count.get() + 1));
        let target_type = self.base.target_type();
        if self.base.target_property().is_none() && target_type.is_object() {
            return value;
        }
        match TargetTypeConverter::get_default_converter().try_convert(
            value.as_ref(),
            target_type,
            &CultureInfo::invariant_culture(),
        ) {
            Some(result) => result,
            None => {
                let message = format!(
                    "Could not convert '{}' ({}) to '{}'.",
                    ValueTypes::to_display_string(value.as_ref()),
                    value.as_ref().map_or("null", |v| (**v).type_name()),
                    target_type
                );
                self.log_error(&message, LogEventLevel::Warning);
                Some(FerroProperty::unset_value())
            }
        }
    }

    pub(crate) fn publish(&self) {
        if self.mode == BindingMode::OneWayToSource {
            return;
        }

        if let Some(templated_parent) = self.try_get_templated_parent() {
            let value = match self.property {
                Some(property) => templated_parent.values().shared_value(&templated_parent, property),
                None => Rc::new(templated_parent.clone()) as BoxedValue,
            };
            let mut error: Option<ExpressionError> = None;
            let value = match &self.conversion {
                Some(conversion) => {
                    let converted = self.base.convert(
                        &|| self.should_log_error(),
                        &|| self.description(),
                        &*conversion.converter,
                        conversion.culture.as_ref(),
                        conversion.parameter.as_ref(),
                        ValueTypes::normalize(value).as_ref(),
                        self.base.target_type(),
                        &mut error,
                    );
                    self.convert_to_target_type(converted)
                }
                None => self.handed_on(value),
            };
            self.base.publish_value(Publish::Value(value), error, false);
            self.has_published_value.set(true);

            if self.mode == BindingMode::OneTime {
                self.stop();
            }
        } else if self.has_published_value.get() {
            self.base.publish_value(Publish::Value(Some(FerroProperty::unset_value())), None, false);
        }
    }

    fn unsubscribe_parent(&self) {
        if let Some(s) = self.parent_subscription.take() {
            s.dispose();
        }
    }

    fn on_templated_parent_changed(&self) {
        self.unsubscribe_parent();
        if let Some(templated_parent) = self.try_get_templated_parent() {
            let token = match self.property {
                Some(property) => templated_parent.add_property_listener(property, self.this.clone()),
                // The templated parent itself, which no change of a property makes another one.
                None => templated_parent.add_property_changed_handler(Rc::new(|_| {})),
            };
            self.parent_subscription.set(Some(Subscription { object: templated_parent.downgrade(), token }));
        }
        self.publish();
    }

    fn on_target_property_changed(&self, property_id: u32) {
        let Some(property) = self.base.target_property().filter(|property| property.id() == property_id) else { return };
        let Some(target) = self.base.try_get_target() else { return };
        let is_written = self.way() != Way::Converted
            && target.with_value_untyped(property, |value| {
                if !self.goes_as_it_is(value.as_any()) {
                    return false;
                }
                if let (Some(source), Some(templated_parent)) = (self.property, self.try_get_templated_parent()) {
                    // As below: the bindings and styles of the templated parent stay in place.
                    if source.is_valid_value(value.as_any()) {
                        templated_parent.set_current_value_untyped(source, value.as_any());
                    }
                }
                true
            });
        if !is_written {
            self.write_value_to_source(get_property_value(&target, property));
        }
    }
}

/// The property of the templated parent changed.
impl PropertyListener for TemplateBindingExpression {
    fn told(&self, _: &FerroPropertyChangedEventArgs<'_>) {
        self.publish();
    }
}

impl UntypedBindingExpression for TemplateBindingExpression {
    fn base(&self) -> &UntypedBindingExpressionBase {
        &self.base
    }

    /// A template binding without a converter runs no code of an application: it keeps following the templated parent
    /// while the store takes another value, so that a state of the control that gives its own value and goes again finds
    /// the value of the binding ready.
    fn keeps_running(&self) -> bool {
        self.conversion.is_none()
    }

    fn description(&self) -> String {
        format!("{{TemplateBinding {}}}", self.property.map_or("", |p| p.name()))
    }

    fn start_core(&self) {
        self.has_published_value.set(false);
        // The store of the target tells the expression when the templated parent changes.
        if let Some(target) = self.base.try_get_target() {
            target.values().note_templated_parent_reader();
        }
        self.on_templated_parent_changed();
        if !matches!(self.mode, BindingMode::TwoWay | BindingMode::OneWayToSource) {
            return;
        }
        if let Some(target) = self.base.try_get_target() {
            let link = self.target_link.get_or_init(|| {
                let weak = self.this.clone();
                let handler = Rc::new(move |e: &FerroPropertyChangedEventArgs<'_>| {
                    if let Some(this) = weak.upgrade() {
                        this.on_target_property_changed(e.property().id());
                    }
                });
                Box::new(TargetLink { handler, subscription: OptionCell::new() })
            });
            let token = match self.base.target_property() {
                Some(property) => target.add_property_changed_handler_for(property.id(), link.handler.clone()),
                None => target.add_property_changed_handler(link.handler.clone()),
            };
            // As before, a subscription that was left is dropped without being disposed.
            link.subscription.set(Some(Subscription { object: target.downgrade(), token }));
        }
    }

    fn templated_parent_changed(&self) {
        if self.base.is_running() {
            self.on_templated_parent_changed();
        }
    }

    fn stop_core(&self) {
        self.unsubscribe_parent();
        if let Some(s) = self.target_link.get().and_then(|link| link.subscription.take()) {
            s.dispose();
        }
    }

    fn write_value_to_source(&self, value: Option<BoxedValue>) -> bool {
        let (Some(property), Some(templated_parent)) = (self.property, self.try_get_templated_parent()) else {
            return false;
        };
        let mut value = value;
        if let Some(conversion) = &self.conversion {
            value = self.base.convert_back(
                &|| self.should_log_error(),
                &|| self.description(),
                &*conversion.converter,
                conversion.culture.as_ref(),
                conversion.parameter.as_ref(),
                value.as_ref(),
                self.base.target_type(),
            );
        }
        if !BindingOperations::is_do_nothing(value.as_ref()) {
            // Written with the semantics of "set current value": the
            // templated parent's own bindings and styles stay in place.
            let target_type = crate::data::core::plugins::property_value_type(property);
            match ValueTypes::try_convert(value.as_ref(), target_type) {
                Some(Some(v)) if BindingOperations::is_unset(Some(&v)) || property.is_valid_value((*v).as_any()) => {
                    templated_parent.set_current_value_untyped(property, (*v).as_any());
                }
                _ => {
                    if BindingOperations::is_unset(value.as_ref()) {
                        let _ = set_property_value(&templated_parent, property, value.as_ref(), BindingPriority::LocalValue);
                    }
                }
            }
        }
        true
    }
}

impl_untyped_binding_expression!(TemplateBindingExpression);

impl Drop for TemplateBindingExpression {
    fn drop(&mut self) {
        if let Some(s) = self.parent_subscription.take() {
            s.dispose();
        }
        if let Some(s) = self.target_link.get().and_then(|link| link.subscription.take()) {
            s.dispose();
        }
    }
}
