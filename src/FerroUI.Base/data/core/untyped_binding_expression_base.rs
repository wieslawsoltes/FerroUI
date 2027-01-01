use super::expression_nodes::ExpressionNode;
use super::{ExpressionError, IBindingExpressionSink, SinkRef, ValueType, ValueTypes};
use crate::data::converters::IValueConverter;
use crate::data::core::plugins::property_value_type;
use crate::data::{
    BindingChainError, BindingError, BindingErrorType, BindingExpressionBase, BindingNotification, BindingPriority,
    BindingValueType,
};
use crate::logging::{LogArea, LogEventLevel, Logger};
use crate::property_store::ImmediateValueFrame;
use crate::reactive::{Disposable, IDisposable, IObservable, IObserver};
use crate::utilities::{CultureInfo, OptionCell};
use crate::{BoxedValue, FerroObject, FerroProperty, Ref, StyledElement, UnsetValueType, WeakRef};
use std::any::Any;
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A value to publish to the target of a binding expression.
pub enum Publish {
    /// Leave the current value untouched (only the error state changes).
    Unchanged,
    Value(Option<BoxedValue>),
}

/// An error, as the state of an expression holds it.
pub(crate) enum HeldError {
    Made(ExpressionError),
    /// The value of this node of a binding path could not be read; without a node it is the source of the path.
    ///
    /// A template that is built before its elements have a parent breaks the path of most of its bindings, and nobody asks
    /// for the error of one that is repaired a moment later. So the state keeps what happened, and
    /// [`error`](UntypedBindingExpressionBase::error) writes the texts of it.
    OfNode { message: Cow<'static, str>, node: Option<Rc<dyn ExpressionNode>> },
}

impl HeldError {
    fn error_type(&self) -> BindingErrorType {
        match self {
            HeldError::Made(error) => error.error_type,
            HeldError::OfNode { .. } => BindingErrorType::Error,
        }
    }

    /// Where an error of `node` is in the description of the path. The text of a node does not change, so it is the same
    /// whether it is read with the error or later.
    pub(crate) fn point(node: Option<&Rc<dyn ExpressionNode>>) -> String {
        let mut point = String::new();
        match node {
            Some(node) => node.build_string(&mut point),
            None => point.push_str("(source)"),
        }
        point
    }
}

/// The state shared by untyped binding expressions.
pub struct UntypedBindingExpressionBase {
    this: Weak<dyn BindingExpressionBase>,
    default_priority: BindingPriority,
    priority: Cell<BindingPriority>,
    target_property: Cell<Option<&'static FerroProperty>>,
    is_data_validation_enabled: Cell<bool>,
    /// What few expressions have (`RareState`): made with the first of them.
    rare: OptionCell<Box<RareState>>,
    frame: OptionCell<Weak<ImmediateValueFrame>>,
    is_running: Cell<bool>,
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    reload_paused: Cell<bool>,
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    reload_pending: Cell<(bool, bool)>,
    produce_value: Cell<bool>,
    sink: OptionCell<SinkRef>,
    target: OptionCell<WeakRef<FerroObject>>,
    /// The value; a null value is a cell that holds nothing.
    value: OptionCell<BoxedValue>,
}

/// The state of an expression that few expressions have: the unset value of a direct
/// property, read when the expression has no value (that of a styled property is in one box
/// for all); an error; and the adapter of an expression that is observed instead of bound.
/// An expression without any of them, which
/// is nearly every expression of a template, keeps one empty cell for the three.
#[derive(Default)]
struct RareState {
    default_value: Option<Option<BoxedValue>>,
    error: Option<HeldError>,
    observable: Weak<ObservableSink>,
}

fn is_unset(value: &Option<BoxedValue>) -> bool {
    value.as_ref().is_some_and(|v| v.is::<UnsetValueType>())
}

impl UntypedBindingExpressionBase {
    /// Creates the state. `this` is the expression the state belongs to.
    pub fn new(
        this: Weak<dyn BindingExpressionBase>,
        default_priority: BindingPriority,
        target_property: Option<&'static FerroProperty>,
        is_data_validation_enabled: bool,
    ) -> Self {
        crate::perf_count!(BindingExpressionsCreated);
        let value = OptionCell::new();
        value.set(Some(FerroProperty::unset_value()));
        Self {
            this,
            default_priority,
            priority: Cell::new(default_priority),
            target_property: Cell::new(target_property),
            is_data_validation_enabled: Cell::new(is_data_validation_enabled),
            rare: OptionCell::new(),
            frame: OptionCell::new(),
            is_running: Cell::new(false),
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            reload_paused: Cell::new(false),
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            reload_pending: Cell::new((false, false)),
            produce_value: Cell::new(true),
            sink: OptionCell::new(),
            target: OptionCell::new(),
            value,
        }
    }

    /// Reads the rare state, if the expression has it. `read` must not read it again.
    fn read_rare<R>(&self, read: impl FnOnce(Option<&RareState>) -> R) -> R {
        self.rare.with(|rare| read(rare.map(|rare| &**rare)))
    }

    /// Writes the rare state, which is made if the expression has none. What `write` returns
    /// (a value it replaced) is dropped by the caller, after the state is back in its cell.
    fn write_rare<R>(&self, write: impl FnOnce(&mut RareState) -> R) -> R {
        let mut rare = self.rare.take().unwrap_or_default();
        let result = write(&mut rare);
        self.rare.set(Some(rare));
        result
    }

    fn current_value(&self) -> Option<BoxedValue> {
        self.value.get()
    }

    /// Marks an attached expression as one that runs already, with the value it published last (`None`: none yet).
    pub(crate) fn go_on_with(&self, value: Option<Option<BoxedValue>>) {
        crate::perf_count!(BindingExpressionsStarted);
        self.is_running.set(true);
        if let Some(value) = value {
            self.set_value(value);
        }
    }

    /// Whether the value of the expression is `value` (the same, or equal), without the check
    /// that it runs and without a copy of it.
    #[inline(never)]
    pub(crate) fn has_value(&self, value: Option<&BoxedValue>) -> bool {
        // The value stays in its place meanwhile: the comparison of a type of a program may read the binding or give it another value.
        ValueTypes::identity_equals(value, self.value.handle().as_ref())
    }

    /// Whether the value of the expression is equal to `value`, which a property lends; without the check that it runs.
    pub(crate) fn holds(&self, value: &dyn crate::AnyValue) -> bool {
        self.value.handle().is_some_and(|current| current.value_eq(value))
    }

    /// Whether the value of the expression is the unset marker, without the check that it runs.
    pub(crate) fn has_unset_value(&self) -> bool {
        self.value.with(|current| current.is_some_and(|value| value.is::<crate::UnsetValueType>()))
    }

    fn set_value(&self, value: Option<BoxedValue>) {
        self.value.set(value);
    }

    /// Whether the expression has made the state few expressions have.
    #[cfg(test)]
    pub(crate) fn has_rare_state(&self) -> bool {
        self.rare.is_some()
    }

    fn has_error(&self) -> bool {
        self.read_rare(|rare| rare.is_some_and(|rare| rare.error.is_some()))
    }

    fn set_error(&self, error: Option<HeldError>) {
        if error.is_none() && !self.has_error() {
            return;
        }
        drop(self.write_rare(|rare| std::mem::replace(&mut rare.error, error)));
    }

    pub fn priority(&self) -> BindingPriority {
        self.priority.get()
    }

    pub fn default_priority(&self) -> BindingPriority {
        self.default_priority
    }

    pub fn target_property(&self) -> Option<&'static FerroProperty> {
        self.target_property.get()
    }

    pub fn is_data_validation_enabled(&self) -> bool {
        self.is_data_validation_enabled.get()
    }

    /// The current error state of the binding expression.
    pub fn error_type(&self) -> BindingErrorType {
        self.read_rare(|rare| rare.and_then(|rare| rare.error.as_ref()).map(HeldError::error_type))
            .unwrap_or(BindingErrorType::None)
    }

    /// The error the expression has now, if any.
    #[doc(hidden)]
    pub fn error(&self) -> Option<ExpressionError> {
        if self.read_rare(|rare| matches!(rare, Some(RareState { error: Some(HeldError::OfNode { .. }), .. }))) {
            self.write_error_texts();
        }
        self.read_rare(|rare| match rare?.error.as_ref()? {
            HeldError::Made(error) => Some(error.clone()),
            HeldError::OfNode { .. } => None,
        })
    }

    /// Writes the texts of the error of a node. Errors compare by identity: whoever asks again gets the one that is made here.
    #[cold]
    #[optimize(size)]
    fn write_error_texts(&self) {
        let this = self.this.upgrade();
        let Some(expression) = this.as_ref().and_then(|this| this.as_untyped()) else { return };
        let description = expression.description();
        let Some(HeldError::OfNode { message, node }) = self.write_rare(|rare| rare.error.take()) else { return };
        let error = BindingChainError::with_expression(message, description, HeldError::point(node.as_ref()));
        let error = HeldError::Made(ExpressionError::new(BindingError::new(error), BindingErrorType::Error));
        self.write_rare(|rare| rare.error = Some(error));
    }

    /// Whether the binding expression is currently running.
    pub fn is_running(&self) -> bool {
        self.is_running.get()
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub(crate) fn is_reload_paused(&self) -> bool {
        self.reload_paused.get()
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    #[doc(hidden)]
    pub fn pause_for_reload(&self) -> bool {
        !self.reload_paused.replace(true)
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    #[doc(hidden)]
    pub fn resume_after_reload(&self) {
        if !self.reload_paused.get() {
            return;
        }
        struct Resume<'a>(&'a Cell<bool>);
        impl Drop for Resume<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _resume = Resume(&self.reload_paused);
        // Keep target-to-source writes suppressed while publishing the latest
        // source value. Reentrant source notifications are coalesced and drained.
        loop {
            let (value_changed, error_changed) = self.reload_pending.replace((false, false));
            if !value_changed && !error_changed {
                break;
            }
            let sink = self.sink.with(|sink| sink.and_then(SinkRef::upgrade));
            if let (Some(sink), Some(this)) = (sink, self.this.upgrade()) {
                sink.on_changed(&this, value_changed, error_changed);
            }
        }
    }

    /// The type that values produced by the expression are converted to: that of the target
    /// property, or `object` where there is none.
    // Read from the property, not kept (docs/porting/desktop-performance.md, section 9.72): the
    // copy was 32 bytes of every binding expression, and a template makes one for every binding
    // of every control it builds.
    pub fn target_type(&self) -> ValueType {
        self.target_property.get().map_or_else(ValueType::object, property_value_type)
    }

    /// The current value of the binding expression, or the unset marker if
    /// the binding was unable to read a value. Panics if the expression has
    /// not been started.
    pub fn get_value(&self) -> Option<BoxedValue> {
        if !self.is_running() {
            crate::refuse!(State, return None, "BindingExpression has not been started.");
        }
        self.current_value()
    }

    /// The current value of the binding expression or the default value of
    /// the target property.
    pub fn get_value_or_default(&self) -> Option<BoxedValue> {
        let result = self.get_value();
        if is_unset(&result) {
            self.default_value()
        } else {
            result
        }
    }

    /// The unset value of a direct property, the default value of a styled property.
    fn default_value(&self) -> Option<BoxedValue> {
        if let Some(value) = self.read_rare(|rare| rare.and_then(|rare| rare.default_value.clone())) {
            return value;
        }
        let (Some(property), Some(target)) = (self.target_property(), self.try_get_target()) else { return Some(FerroProperty::unset_value()) };
        let value = Some(property.routes().route_get_default_value(target.get_type()));
        // That of a styled property is one for all its expressions, which keep nothing of it.
        if property.is_direct() {
            drop(self.write_rare(|rare| rare.default_value.replace(value.clone())));
        }
        value
    }

    #[doc(hidden)]
    pub fn data_validation_state(&self) -> Option<(BindingValueType, Option<BindingError>)> {
        if !self.is_data_validation_enabled() {
            return None;
        }
        Some(match self.error() {
            Some(error) => (
                match error.error_type {
                    BindingErrorType::Error => BindingValueType::BINDING_ERROR,
                    BindingErrorType::DataValidationError => BindingValueType::DATA_VALIDATION_ERROR,
                    BindingErrorType::None => panic!("Invalid BindingErrorType."),
                },
                Some(error.exception.clone()),
            ),
            None => (BindingValueType::VALUE, None),
        })
    }

    #[doc(hidden)]
    pub fn attach(
        &self,
        sink: SinkRef,
        frame: Option<Weak<ImmediateValueFrame>>,
        target: &FerroObject,
        target_property: Option<&'static FerroProperty>,
        priority: BindingPriority,
    ) {
        if self.sink.is_some() {
            crate::refuse!(State, return, "BindingExpression was already attached.");
        }
        if let (Some(existing), Some(new)) = (self.target_property(), target_property) {
            if existing.id() != new.id() {
                crate::refuse!(State, return, "BindingExpression was already attached to a different property.");
            }
        }
        self.sink.set(Some(sink));
        self.frame.set(frame);
        self.target.set(Some(target.to_weak()));
        self.target_property.set(target_property);
        self.priority.set(priority);
    }

    /// The target of the binding expression, if it is attached and alive.
    pub fn try_get_target(&self) -> Option<Ref<FerroObject>> {
        self.target.upgrade()
    }

    /// Converts a value using a value converter, logging a warning if the
    /// converter fails; the result is then the unset marker and `error`
    /// holds the failure.
    ///
    /// `log_target` is the target to log the failure against, if it should
    /// be logged (the `should_log_error` of the expression). It is asked
    /// only when the converter has failed, and after it has.
    pub fn convert(
        &self,
        log_target: &dyn Fn() -> Option<Ref<FerroObject>>,
        description: &dyn Fn() -> String,
        converter: &dyn IValueConverter,
        converter_culture: Option<&CultureInfo>,
        converter_parameter: Option<&BoxedValue>,
        value: Option<&BoxedValue>,
        target_type: ValueType,
        error: &mut Option<ExpressionError>,
    ) -> Option<BoxedValue> {
        let culture = converter_culture.cloned().unwrap_or_else(CultureInfo::current_formatting);
        match converter.convert(value, target_type, converter_parameter, &culture) {
            Ok(v) => v,
            Err(e) => {
                let message = Self::conversion_message(value, target_type);
                if let Some(target) = log_target() {
                    self.log(&target, &description(), &format!("{message}: {e}"), LogEventLevel::Warning);
                }
                *error = Some(ExpressionError::new(
                    BindingError::message(format!("{message}.")),
                    BindingErrorType::Error,
                ));
                Some(FerroProperty::unset_value())
            }
        }
    }

    /// Converts a value using a value converter's `convert_back`, logging a
    /// warning if the converter fails; the result is then the unset marker.
    ///
    /// `log_target` is asked as in [`convert`](Self::convert): only when the
    /// converter has failed.
    pub fn convert_back(
        &self,
        log_target: &dyn Fn() -> Option<Ref<FerroObject>>,
        description: &dyn Fn() -> String,
        converter: &dyn IValueConverter,
        converter_culture: Option<&CultureInfo>,
        converter_parameter: Option<&BoxedValue>,
        value: Option<&BoxedValue>,
        target_type: ValueType,
    ) -> Option<BoxedValue> {
        let culture = converter_culture.cloned().unwrap_or_else(CultureInfo::current_formatting);
        match converter.convert_back(value, target_type, converter_parameter, &culture) {
            Ok(v) => v,
            Err(e) => {
                let message = Self::conversion_message(value, target_type);
                if let Some(target) = log_target() {
                    self.log(&target, &description(), &format!("{message}: {e}"), LogEventLevel::Warning);
                }
                Some(FerroProperty::unset_value())
            }
        }
    }

    fn conversion_message(value: Option<&BoxedValue>, target_type: ValueType) -> String {
        format!(
            "Could not convert '{}' ({}) to '{}' using the value converter",
            ValueTypes::to_display_string(value),
            value.map_or("null", |v| (**v).type_name()),
            target_type
        )
    }

    /// Logs a binding error.
    pub fn log(&self, target: &FerroObject, description: &str, error: &str, level: LogEventLevel) {
        let Some(log) = Logger::try_get(level, LogArea::BINDING) else { return };
        let property = self.target_property().map_or("(unknown)", |p| p.name());
        log.log_with_values(
            Some(target as &dyn Any),
            "An error occurred binding {Property} to {Expression}: {Message}",
            &[&property, &description, &error],
        );
    }

    /// Publishes a new value and/or error state to the target.
    pub fn publish_value(&self, value: Publish, error: Option<ExpressionError>, force_update: bool) {
        self.publish_held(value, error.map(HeldError::Made), force_update);
    }

    /// [`publish_value`](Self::publish_value) with an error whose texts may be written later.
    pub(crate) fn publish_held(&self, value: Publish, error: Option<HeldError>, force_update: bool) {
        self.publish_value_core(value, error, force_update, true);
    }

    /// Keeps source/error state current while a binding deliberately suppresses
    /// a synchronous target echo. A later source reset must compare against the
    /// latest source value, not the value preceding the writeback.
    pub(crate) fn cache_value(&self, value: Publish, error: Option<HeldError>) {
        self.publish_value_core(value, error, false, false);
    }

    fn publish_value_core(
        &self,
        value: Publish,
        error: Option<HeldError>,
        force_update: bool,
        notify_sink: bool,
    ) {
        if !self.is_running() {
            return;
        }
        if notify_sink {
            crate::perf_count!(BindingValuesPublished);
        }

        // When binding to the data context and the expression results in a
        // binding error, the expression produces null rather than the unset
        // marker in order to not propagate incorrect data contexts from
        // parent elements while things are being set up.
        let mut value = value;
        if error.as_ref().is_some_and(|e| e.error_type() == BindingErrorType::Error)
            && matches!(&value, Publish::Value(v) if is_unset(v))
            && self.target_property().is_some_and(|p| p.id() == StyledElement::data_context_property().id())
        {
            value = Publish::Value(Some(Rc::new(Option::<BoxedValue>::None)));
        }

        let has_value_changed = match &value {
            Publish::Unchanged => force_update,
            Publish::Value(v) => {
                force_update || !self.has_value(v.as_ref())
            }
        };
        let has_error_changed = error.is_some() || self.has_error();

        if has_value_changed {
            if let Publish::Value(v) = value {
                self.set_value(v);
            }
        }
        self.set_error(error);

        if !notify_sink || !self.produce_value.get() {
            return;
        }
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        if self.reload_paused.get() {
            let (value, error) = self.reload_pending.get();
            self.reload_pending.set((value || has_value_changed, error || has_error_changed));
            return;
        }
        let sink = self.sink.with(|sink| sink.and_then(SinkRef::upgrade));
        let (Some(sink), Some(this)) = (sink, self.this.upgrade()) else { return };

        // Expressions, their sources and their targets belong to one thread,
        // so the sink is always notified directly.
        sink.on_changed(&this, has_value_changed, has_error_changed);
    }
}

/// The overridable members of an untyped binding expression, together with
/// the operations built on them.
pub trait UntypedBindingExpression: 'static {
    fn base(&self) -> &UntypedBindingExpressionBase;

    /// A description of the binding expression.
    fn description(&self) -> String;

    /// Starts the binding expression. Do not call directly; call
    /// [`start`](Self::start).
    fn start_core(&self);

    /// Stops the binding expression. Do not call directly; call
    /// [`stop`](Self::stop).
    fn stop_core(&self);

    /// Whether the expression keeps running when the store no longer takes its value (`IValueEntry::unsubscribe`),
    /// until it is disposed. An addition to the reference, which stops it: an expression that runs no code of an
    /// application then has its value ready when the store takes it again, instead of starting anew.
    fn keeps_running(&self) -> bool {
        false
    }

    /// Writes the specified value to the binding source if possible. Returns
    /// true if the value could be written.
    fn write_value_to_source(&self, _value: Option<BoxedValue>) -> bool {
        false
    }

    /// The target to log errors against, if an error should be logged given
    /// the current state of the binding expression.
    fn should_log_error(&self) -> Option<Ref<FerroObject>> {
        self.base().try_get_target()
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    fn supports_reload_pause(&self) -> bool {
        false
    }

    fn update_source_core(&self) {}

    fn update_target_core(&self) {}

    /// The templated parent of the target changed: the store of the target
    /// tells each of its binding expressions (`ValueStore::templated_parent_changed`),
    /// so that an expression that reads the templated parent does not observe
    /// every property change of its target to see it. An expression that
    /// holds the expressions of other bindings on its target (a multi-binding)
    /// tells them.
    fn templated_parent_changed(&self) {}

    /// Starts the binding expression.
    fn start(&self, produce_value: bool) {
        let base = self.base();
        if base.is_running.get() {
            return;
        }
        base.is_running.set(true);
        crate::perf_count!(BindingExpressionsStarted);
        base.produce_value.set(produce_value);
        self.start_core();
        base.produce_value.set(true);
    }

    /// Stops the binding expression.
    fn stop(&self) {
        let base = self.base();
        if !base.is_running.get() {
            return;
        }
        self.stop_core();
        base.is_running.set(false);
        base.set_value(Some(FerroProperty::unset_value()));
    }

    /// Terminates the binding.
    fn dispose_expression(&self) {
        let base = self.base();
        if !base.sink.is_some() {
            return;
        }
        self.stop();
        let sink = base.sink.take();
        let frame = base.frame.take();
        let this = base.this.upgrade();
        if let (Some(sink), Some(this)) = (sink, &this) {
            sink.on_completed(this);
        }
        if let (Some(frame), Some(property)) = (frame.and_then(|f| f.upgrade()), base.target_property()) {
            frame.on_entry_disposed(property);
        }
    }

    /// Logs a binding error against the target, if there is one.
    fn log_error(&self, error: &str, level: LogEventLevel) {
        if let Some(target) = self.base().try_get_target() {
            self.base().log(&target, &self.description(), error, level);
        }
    }
}

/// Implements the value entry, disposable and binding expression traits for
/// a type that implements [`UntypedBindingExpression`]: what makes the type
/// a binding expression class deriving from
/// [`UntypedBindingExpressionBase`].
///
/// The type holds the base (`UntypedBindingExpressionBase::new(this, ..)`,
/// created with `Rc::new_cyclic` so that the base knows its expression),
/// returns it from [`UntypedBindingExpression::base`], and overrides
/// `description`, `start_core`, `stop_core` and, where needed, the other
/// members of that trait. It can be defined in any crate:
///
/// ```ignore
/// pub struct ConstantExpression { base: UntypedBindingExpressionBase, value: BoxedValue }
///
/// impl UntypedBindingExpression for ConstantExpression {
///     fn base(&self) -> &UntypedBindingExpressionBase { &self.base }
///     fn description(&self) -> String { "Constant".to_string() }
///     fn start_core(&self) { self.base.publish_value(Publish::Value(Some(self.value.clone())), None, false) }
///     fn stop_core(&self) {}
/// }
///
/// ferroui_base::impl_untyped_binding_expression!(ConstantExpression);
/// ```
#[macro_export]
macro_rules! impl_untyped_binding_expression {
    ($ty:ty) => {
        impl $crate::reactive::IDisposable for $ty {
            fn dispose(&self) {
                $crate::data::core::UntypedBindingExpression::dispose_expression(self)
            }
        }

        impl $crate::property_store::IValueEntry for $ty {
            fn property(&self) -> &'static $crate::FerroProperty {
                $crate::data::core::UntypedBindingExpression::base(self)
                    .target_property()
                    .expect("The binding expression is not attached.")
            }

            fn has_value(&self) -> bool {
                $crate::data::core::UntypedBindingExpression::start(self, false);
                true
            }

            fn try_get_value(&self, _out: &mut dyn ::std::any::Any) -> bool {
                false
            }

            fn get_value_boxed(&self) -> ::std::option::Option<$crate::BoxedValue> {
                $crate::data::core::UntypedBindingExpression::start(self, false);
                $crate::data::core::UntypedBindingExpression::base(self).get_value_or_default()
            }

            fn get_data_validation_state(
                &self,
            ) -> ::std::option::Option<(
                $crate::data::BindingValueType,
                ::std::option::Option<$crate::data::BindingError>,
            )> {
                $crate::data::core::UntypedBindingExpression::base(self).data_validation_state()
            }

            fn unsubscribe(&self) {
                if !$crate::data::core::UntypedBindingExpression::keeps_running(self) {
                    $crate::data::core::UntypedBindingExpression::stop(self)
                }
            }

            fn as_binding_expression(
                self: ::std::rc::Rc<Self>,
            ) -> ::std::option::Option<::std::rc::Rc<dyn $crate::data::BindingExpressionBase>> {
                ::std::option::Option::Some(self)
            }

            fn templated_parent_changed(&self) {
                $crate::data::core::UntypedBindingExpression::templated_parent_changed(self)
            }
        }

        #[allow(private_interfaces)]
        impl $crate::data::BindingExpressionBase for $ty {
            fn priority(&self) -> $crate::data::BindingPriority {
                $crate::data::core::UntypedBindingExpression::base(self).priority()
            }

            fn target_property(&self) -> ::std::option::Option<&'static $crate::FerroProperty> {
                $crate::data::core::UntypedBindingExpression::base(self).target_property()
            }

            fn default_priority(&self) -> $crate::data::BindingPriority {
                $crate::data::core::UntypedBindingExpression::base(self).default_priority()
            }

            fn is_data_validation_enabled(&self) -> bool {
                $crate::data::core::UntypedBindingExpression::base(self).is_data_validation_enabled()
            }

            fn update_source(&self) {
                $crate::data::core::UntypedBindingExpression::update_source_core(self)
            }

            fn update_target(&self) {
                $crate::data::core::UntypedBindingExpression::update_target_core(self)
            }

            fn attach(
                &self,
                sink: $crate::data::core::SinkRef,
                frame: ::std::option::Option<::std::rc::Weak<$crate::property_store::ImmediateValueFrame>>,
                target: &$crate::FerroObject,
                target_property: &'static $crate::FerroProperty,
                priority: $crate::data::BindingPriority,
            ) {
                $crate::data::core::UntypedBindingExpression::base(self).attach(
                    sink,
                    frame,
                    target,
                    ::std::option::Option::Some(target_property),
                    priority,
                )
            }

            fn start(&self, produce_value: bool) {
                $crate::data::core::UntypedBindingExpression::start(self, produce_value)
            }

            fn as_untyped(&self) -> ::std::option::Option<&dyn $crate::data::core::UntypedBindingExpression> {
                ::std::option::Option::Some(self)
            }

            $crate::__impl_binding_reload_members!();

            fn as_any(&self) -> &dyn ::std::any::Any {
                self
            }
        }
    };
}
pub(crate) use impl_untyped_binding_expression;

// Gate at the defining crate, not the macro caller: external expression
// implementations need not declare a feature named "hot-reload".
#[cfg(all(debug_assertions, feature = "hot-reload"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __impl_binding_reload_members {
    () => {
        fn can_pause_for_reload(&self) -> bool {
            $crate::data::core::UntypedBindingExpression::supports_reload_pause(self)
        }
        fn pause_for_reload(&self) -> bool {
            $crate::data::core::UntypedBindingExpression::supports_reload_pause(self)
                && $crate::data::core::UntypedBindingExpression::base(self).pause_for_reload()
        }
        fn resume_after_reload(&self) {
            $crate::data::core::UntypedBindingExpression::base(self).resume_after_reload()
        }
    };
}

#[cfg(not(all(debug_assertions, feature = "hot-reload")))]
#[doc(hidden)]
#[macro_export]
macro_rules! __impl_binding_reload_members {
    () => {};
}

/// Adapts a binding expression to an observable subject: observers receive
/// the values of the expression, and values pushed into the subject are
/// written to the binding source.
///
/// This preserves the semantics of binding expressions as observed through
/// an observable (mostly for unit tests), not necessarily those of an
/// expression instantiated on an object. An expression may act either as an
/// observable or as a binding on an object, not both.
pub struct ObservableSink {
    this: Weak<ObservableSink>,
    expression: Rc<dyn UntypedBindingExpression>,
    value: RefCell<Option<BoxedValue>>,
    observers: RefCell<Vec<(u64, Rc<dyn IObserver<Option<BoxedValue>>>)>>,
    next_id: Cell<u64>,
}

impl ObservableSink {
    /// Produces an observable which can be used to observe the value of
    /// `expression`. Panics if the expression is already instantiated on an
    /// object.
    pub fn create<E: UntypedBindingExpression>(expression: &Rc<E>, target: Option<&FerroObject>) -> Rc<ObservableSink> {
        let base = expression.base();
        if let Some(existing) = base.read_rare(|rare| rare.and_then(|rare| rare.observable.upgrade())) {
            return existing;
        }
        if base.sink.is_some() {
            panic!(
                "Cannot observe a binding expression which is already instantiated on an object."
            );
        }
        let expression: Rc<dyn UntypedBindingExpression> = expression.clone();
        let sink = Rc::new_cyclic(|this: &Weak<ObservableSink>| ObservableSink {
            this: this.clone(),
            expression,
            value: RefCell::new(Some(FerroProperty::unset_value())),
            observers: RefCell::new(Vec::new()),
            next_id: Cell::new(0),
        });
        let weak: Weak<dyn IBindingExpressionSink> = Rc::downgrade(&sink) as Weak<dyn IBindingExpressionSink>;
        base.sink.set(Some(SinkRef::Other(weak)));
        drop(base.write_rare(|rare| std::mem::replace(&mut rare.observable, Rc::downgrade(&sink))));
        base.target.set(target.map(FerroObject::to_weak));
        sink
    }

    /// The expression behind the subject.
    pub fn expression(&self) -> &Rc<dyn UntypedBindingExpression> {
        &self.expression
    }

    /// Writes a value to the binding source.
    pub fn on_next(&self, value: Option<BoxedValue>) {
        self.expression.write_value_to_source(value);
    }

    fn publish_next(&self, value: Option<BoxedValue>) {
        self.value.replace(value.clone());
        let observers: Vec<_> = self.observers.borrow().iter().map(|(_, o)| o.clone()).collect();
        for observer in observers {
            observer.on_next(value.clone());
        }
    }
}

impl IBindingExpressionSink for ObservableSink {
    fn on_changed(&self, _instance: &Rc<dyn BindingExpressionBase>, has_value_changed: bool, _has_error_changed: bool) {
        let base = self.expression.base();
        let error = base.error();
        let value = base.get_value_or_default();

        if base.is_data_validation_enabled() || error.is_some() {
            let notification = match error {
                Some(e) => BindingNotification::with_error_and_fallback(e.exception, e.error_type, value),
                None => BindingNotification::new(value),
            };
            self.publish_next(Some(Rc::new(notification)));
        } else if has_value_changed {
            self.publish_next(value);
        }
    }

    fn on_completed(&self, _instance: &Rc<dyn BindingExpressionBase>) {
        let observers: Vec<_> = self.observers.borrow().iter().map(|(_, o)| o.clone()).collect();
        for observer in observers {
            observer.on_completed();
        }
    }
}

impl IObservable<Option<BoxedValue>> for ObservableSink {
    fn subscribe(&self, observer: Rc<dyn IObserver<Option<BoxedValue>>>) -> Rc<dyn IDisposable> {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        let first = self.observers.borrow().is_empty();
        self.observers.borrow_mut().push((id, observer.clone()));
        if first {
            self.expression.start(true);
        } else {
            let value = self.value.borrow().clone();
            if !is_unset(&value) {
                observer.on_next(value);
            }
        }
        // The subscription keeps the subject (and with it the expression)
        // alive.
        let this = self.this.upgrade().expect("subject is alive");
        Disposable::create(move || {
            let last = {
                let mut observers = this.observers.borrow_mut();
                observers.retain(|(i, _)| *i != id);
                observers.is_empty()
            };
            if last {
                this.expression.stop();
            }
        })
    }
}
