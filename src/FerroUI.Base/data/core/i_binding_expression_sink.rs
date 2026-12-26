use crate::data::BindingExpressionBase;
use crate::{FerroObject, Ref, WeakRef};
use std::rc::{Rc, Weak};

/// Receives the notifications of a binding expression.
pub(crate) trait IBindingExpressionSink {
    /// Called when a binding expression's value or error state changes.
    fn on_changed(&self, instance: &Rc<dyn BindingExpressionBase>, has_value_changed: bool, has_error_changed: bool);

    /// Called when a binding expression completes.
    fn on_completed(&self, instance: &Rc<dyn BindingExpressionBase>);
}

/// A non-owning reference to a binding expression sink: the value store of
/// an object, or another sink (an observable adapter or a parent
/// expression).
#[derive(Clone)]
pub enum SinkRef {
    #[doc(hidden)]
    Store(WeakRef<FerroObject>),
    #[doc(hidden)]
    #[allow(private_interfaces)]
    Other(Weak<dyn IBindingExpressionSink>),
}

/// A sink that is there, for as long as it is told something.
pub(crate) enum Sink {
    Store(Ref<FerroObject>),
    Other(Rc<dyn IBindingExpressionSink>),
}

impl SinkRef {
    pub(crate) fn upgrade(&self) -> Option<Sink> {
        match self {
            SinkRef::Store(owner) => owner.upgrade().map(Sink::Store),
            SinkRef::Other(sink) => sink.upgrade().map(Sink::Other),
        }
    }

    pub(crate) fn on_changed(
        &self,
        instance: &Rc<dyn BindingExpressionBase>,
        has_value_changed: bool,
        has_error_changed: bool,
    ) {
        if let Some(sink) = self.upgrade() {
            sink.on_changed(instance, has_value_changed, has_error_changed);
        }
    }

    pub(crate) fn on_completed(&self, instance: &Rc<dyn BindingExpressionBase>) {
        match self.upgrade() {
            Some(Sink::Store(owner)) => owner.values().on_expression_completed(&owner, instance),
            Some(Sink::Other(sink)) => sink.on_completed(instance),
            None => {}
        }
    }
}

impl Sink {
    pub(crate) fn on_changed(
        &self,
        instance: &Rc<dyn BindingExpressionBase>,
        has_value_changed: bool,
        has_error_changed: bool,
    ) {
        match self {
            Sink::Store(owner) => owner.values().on_expression_changed(owner, instance, has_value_changed, has_error_changed),
            Sink::Other(sink) => sink.on_changed(instance, has_value_changed, has_error_changed),
        }
    }
}
