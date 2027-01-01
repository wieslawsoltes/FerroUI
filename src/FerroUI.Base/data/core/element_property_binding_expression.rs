//! A one-way binding to a property of an element that its name scope knows already (`{Binding #name.Property}`, or with
//! `ElementName`): what templates bind the parts of a control to each other with.
//!
//! [`BindingExpression`](super::BindingExpression) reads any path with a node for each of its elements, which find their
//! source, listen to it and tell the next one. The name of an element is given once and for all, so this path has one source
//! and one property, and it hears that property itself: one block of memory for all of it. The target has the type of the source
//! or its nullable form, which a value of the source always converts to. A binding that needs more than that (a converter, a
//! format, another mode, data validation, a value of another type, a name that is not there yet) has the general expression.

use super::plugins::{get_property_value, property_value_type, set_property_value};
use super::{
    impl_untyped_binding_expression, ExpressionError, Publish, UntypedBindingExpression, UntypedBindingExpressionBase, ValueTypes,
};
use crate::controls::INameScope;
use crate::data::{BindingChainError, BindingError, BindingErrorType, BindingOperations, BindingPriority};
use crate::ferro_object::PropertyListener;
use crate::logging::{LogArea, LogEventLevel, Logger};
use crate::{BoxedValue, FerroObject, FerroProperty, FerroPropertyChangedEventArgs, Ref, StyledElement, WeakRef};
use std::any::Any;
use std::cell::Cell;
use std::rc::{Rc, Weak};

pub(crate) struct ElementPropertyBindingExpression {
    this: Weak<ElementPropertyBindingExpression>,
    base: UntypedBindingExpressionBase,
    name_scope: Weak<dyn INameScope>,
    name: Box<str>,
    source: WeakRef<FerroObject>,
    property: &'static FerroProperty,
    /// The subscription at the source, while the expression runs.
    token: Cell<Option<u64>>,
}

impl ElementPropertyBindingExpression {
    /// An expression for the property of the element with this name; `None` where the binding needs the general one.
    pub(crate) fn try_new(
        name_scope: &Weak<dyn INameScope>,
        name: &str,
        property: &'static FerroProperty,
        target: &FerroObject,
        target_property: Option<&'static FerroProperty>,
        priority: BindingPriority,
    ) -> Option<Rc<Self>> {
        let target_property = target_property?;
        let (target_type, type_) = (property_value_type(target_property), property_value_type(property));
        if target_type.id() != type_.id() && ValueTypes::nullable_inner(target_type).is_none_or(|inner| inner.id() != type_.id())
            || target_property.get_metadata_for(target).enable_data_validation() == Some(true)
        {
            return None;
        }
        let source = name_scope.upgrade()?.find(name)?.downgrade();
        Some(Rc::new_cyclic(|this: &Weak<Self>| Self {
            this: this.clone(),
            base: UntypedBindingExpressionBase::new(this.clone(), priority, Some(target_property), false),
            name_scope: name_scope.clone(),
            name: name.into(),
            source,
            property,
            token: Cell::new(None),
        }))
    }

    fn publish(&self, source: &FerroObject) {
        let value = get_property_value(source, self.property);
        if BindingOperations::is_do_nothing(value.as_ref()) {
            return;
        }
        // In the form of the target property: it has the type of the source property, or the nullable form of it.
        let value = match ValueTypes::try_convert(value.as_ref(), self.base.target_type()) {
            Some(value) => value,
            None => value,
        };
        self.base.publish_value(Publish::Value(value), None, true);
    }

    /// The path can not be read: the target gets the value it has without the binding.
    fn publish_error(&self, message: &str) {
        let point = format!("#{}", self.name);
        if let Some(target) = self.should_log_error() {
            if let Some(log) = Logger::try_get(LogEventLevel::Warning, LogArea::BINDING) {
                let property = self.base.target_property().map_or("(unknown)", |property| property.name());
                log.log_with_values(
                    Some(&*target as &dyn Any),
                    "An error occurred binding {Property} to {Expression} at {ExpressionErrorPoint}: {Message}",
                    &[&property, &self.description(), &point, &message],
                );
            }
        }
        let error = BindingError::new(BindingChainError::with_expression(message, self.description(), point));
        let error = ExpressionError::new(error, BindingErrorType::Error);
        self.base.publish_value(Publish::Value(Some(FerroProperty::unset_value())), Some(error), false);
    }

    /// The element does not live any more. The scope says that there is none once it is complete: until then the target keeps the value it has.
    #[cold]
    #[optimize(size)]
    fn source_is_gone(&self, name_scope: &dyn INameScope) {
        let search = name_scope.find_async(&self.name);
        if search.is_completed() {
            return self.publish_error("Value is null.");
        }
        let this = self.this.clone();
        search.on_completed(move || {
            if let Some(this) = this.upgrade().filter(|this| this.base.is_running()) {
                this.publish_error("Value is null.");
            }
        });
    }

    fn stop_listening(&self) {
        if let (Some(token), Some(source)) = (self.token.take(), self.source.upgrade()) {
            source.remove_property_changed_handler(token);
        }
    }
}

/// The property of the named element changed.
impl PropertyListener for ElementPropertyBindingExpression {
    fn told(&self, _: &FerroPropertyChangedEventArgs<'_>) {
        if let Some(source) = self.source.upgrade() {
            self.publish(&source);
        }
    }
}

impl UntypedBindingExpression for ElementPropertyBindingExpression {
    fn base(&self) -> &UntypedBindingExpressionBase {
        &self.base
    }

    fn description(&self) -> String {
        format!("#{}.{}", self.name, self.property.name())
    }

    fn start_core(&self) {
        let Some(name_scope) = self.name_scope.upgrade() else { return self.publish_error("NameScope not found.") };
        let Some(source) = self.source.upgrade() else { return self.source_is_gone(&*name_scope) };
        self.token.set(Some(source.add_property_listener(self.property, self.this.clone())));
        self.publish(&source);
    }

    fn stop_core(&self) {
        self.stop_listening();
    }

    fn update_target_core(&self) {
        // One that does not run has no handler: it gets one when it starts.
        if self.base.is_running() {
            self.stop_listening();
            self.start_core();
        }
    }

    fn write_value_to_source(&self, value: Option<BoxedValue>) -> bool {
        let Some(source) = self.source.upgrade().filter(|_| self.base.is_running()) else { return false };
        if BindingOperations::is_do_nothing(value.as_ref()) {
            return true;
        }
        let Some(value) = ValueTypes::try_convert(value.as_ref(), property_value_type(self.property)) else { return false };
        let is_same = ValueTypes::identity_equals(get_property_value(&source, self.property).as_ref(), value.clone().and_then(ValueTypes::normalize).as_ref());
        is_same || set_property_value(&source, self.property, value.as_ref(), BindingPriority::LocalValue).is_ok()
    }

    /// Errors are not logged while the target is not in a tree.
    fn should_log_error(&self) -> Option<Ref<FerroObject>> {
        let target = self.base.try_get_target()?;
        target.downcast_ref::<StyledElement>().is_none_or(StyledElement::is_attached_to_logical_tree).then_some(target.clone())
    }
}

impl_untyped_binding_expression!(ElementPropertyBindingExpression);

impl Drop for ElementPropertyBindingExpression {
    fn drop(&mut self) {
        self.stop_listening();
    }
}
