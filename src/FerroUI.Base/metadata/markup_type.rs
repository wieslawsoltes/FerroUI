//! Markup metadata: what markup (and other untyped code) needs to know
//! about a type and cannot derive from the property system.
//!
//! The managed original answers these questions with reflection: which
//! property holds the content of an element, which plain (non-registered)
//! properties, collections and events a type has, how to construct it with
//! arguments, how to parse it from text, which attributes it carries. Here a
//! type states them once, as constant data, with the declaration forms of
//! [`ferro_class_info!`](crate::ferro_class_info) (classes),
//! [`ferro_markup_type!`](crate::ferro_markup_type) (every other type) and
//! [`ferro_markup_enum!`](crate::ferro_markup_enum) (enumerations).
//!
//! Everything in this module is plain `'static` data and function pointers:
//! declaring metadata costs nothing at run time until something reads it,
//! and nothing is registered before `main`.
//!
//! # Values
//!
//! Members are invoked with untyped values ([`MarkupValue`]): `None` is
//! null, `Some(box)` holds a value in its untyped form, the form
//! [`ValueTypes`] produces for bindings (the contents of a nullable, the
//! object itself for a reference type, the handle for a class instance).
//! An invoker converts each argument to the declared Rust parameter type
//! with the assignability casts of [`ValueTypes`] (identity, base class and
//! interface handles, wrapping into `Option<T>`, boxing into the "any value"
//! type); conversions that change the value (parsing, numeric conversion)
//! are the caller's business.

use crate::data::core::{ValueType, ValueTypes, WeakValue};
use crate::reactive::IDisposable;
use crate::{BoxedValue, TypeInfo};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;
use std::ptr::NonNull;
use std::rc::{Rc, Weak};
use std::sync::{OnceLock, RwLock};

/// Names a Rust type lazily. Type identities cannot be computed in constant
/// data, so metadata stores a function that returns them.
pub type TypeOf = fn() -> ValueType;

/// An untyped value passed to and returned from an invoker: `None` is null.
pub type MarkupValue = Option<BoxedValue>;

/// An untyped member: a constructor, method, property accessor or event
/// subscription. For instance members the first argument is the instance.
pub type MarkupInvoke = fn(&[MarkupValue]) -> Result<MarkupValue, MarkupInvokeError>;

/// Why an untyped member could not be invoked.
#[derive(Clone, Debug, PartialEq)]
pub enum MarkupInvokeError {
    /// The member was called with the wrong number of arguments (including
    /// the instance).
    ArgumentCount { expected: usize, actual: usize },
    /// An argument is not assignable to the declared parameter type.
    Argument { index: usize, expected: &'static str, actual: String },
    /// The member itself failed (the equivalent of an exception thrown by
    /// the member, for example a parse error).
    Failed(String),
}

impl fmt::Display for MarkupInvokeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArgumentCount { expected, actual } => {
                write!(f, "Expected {expected} argument(s), got {actual}.")
            }
            Self::Argument { index, expected, actual } => {
                write!(f, "Argument {index}: a value of type '{actual}' is not assignable to '{expected}'.")
            }
            Self::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for MarkupInvokeError {}

/// The declared method a [`MarkupDelegate`] was created from: what the
/// `Target` and `Method` of a delegate are in the managed original.
struct MarkupDelegateMethod {
    target: DelegateTarget,
    declaring_type: &'static MarkupType,
    method: &'static MarkupMethod,
    identity: DelegateIdentity,
}

/// The instance the delegate of a declared method is bound to.
#[derive(Clone)]
enum DelegateTarget {
    /// The instance, kept alive by the delegate; `None` for a static method.
    Strong(MarkupValue),
    /// The instance of the delegate of a binding source
    /// ([`MarkupDelegate::for_method_of_source`]).
    Weak(WeakValue),
}

impl DelegateTarget {
    /// The instance; `Err` once an instance that is held weakly is gone.
    fn get(&self) -> Result<MarkupValue, ()> {
        match self {
            DelegateTarget::Strong(target) => Ok(target.clone()),
            DelegateTarget::Weak(target) => target.upgrade().map(Some).ok_or(()),
        }
    }
}

// A delegate compares its target by reference, even when the target overrides
// equality. Keep only a weak identity key; this adds no new ownership edge.
#[derive(Clone)]
enum DelegateIdentity {
    Null,
    Object(crate::WeakRef<crate::FerroObject>),
    Box(Weak<dyn crate::AnyValue>),
}
impl DelegateIdentity {
    fn of(target: &DelegateTarget) -> Self {
        match target {
            DelegateTarget::Strong(value) => Self::value(value.clone()),
            DelegateTarget::Weak(WeakValue::Object(object, _)) => Self::Object(object.clone()),
            DelegateTarget::Weak(WeakValue::Reference(value)) => Self::Box(value.clone()),
            DelegateTarget::Weak(WeakValue::Value(value)) => Self::value(Some(value.clone())),
        }
    }
    fn value(value: MarkupValue) -> Self {
        match value.and_then(ValueTypes::normalize) {
            None => Self::Null,
            Some(value) => match ValueTypes::as_object(&*value) {
                Some(object) => Self::Object(object.downgrade()),
                None => Self::Box(Rc::downgrade(&value)),
            },
        }
    }
}
impl PartialEq for DelegateIdentity {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Object(a), Self::Object(b)) => a.ptr_eq(b),
            (Self::Box(a), Self::Box(b)) => std::ptr::addr_eq(a.as_ptr(), b.as_ptr()),
            _ => false,
        }
    }
}

/// An explicit nominal delegate type and its invocation signature.
///
/// Declare one `static` descriptor per delegate type. Identity is the descriptor
/// address, not its name or signature: two custom delegate types can have the
/// same method shape. This supplies identity to erased callback values without
/// runtime reflection. It is not a complete CLR Type/CreateDelegate model.
pub struct MarkupDelegateType {
    pub name: &'static str,
    pub parameters: &'static [TypeOf],
    pub return_type: Option<TypeOf>,
}
impl MarkupDelegateType {
    pub const fn new(
        name: &'static str,
        parameters: &'static [TypeOf],
        return_type: Option<TypeOf>,
    ) -> Self {
        Self {
            name,
            parameters,
            return_type,
        }
    }
    fn accepts_method(&self, method: &MarkupMethod) -> bool {
        self.parameters.len() == method.parameters.len()
            && self
                .parameters
                .iter()
                .zip(method.parameters)
                .all(|(a, b)| a() == b())
            && Self::value_return_type(self.return_type) == Self::value_return_type(method.return_type)
    }
    // Explicit Rust `-> ()` and an omitted return both mean System.Void.
    fn value_return_type(type_: Option<TypeOf>) -> Option<ValueType> {
        type_.map(|t| t()).filter(|t| !t.is::<()>())
    }
    fn check_arguments(&self, arguments: &[MarkupValue]) -> Result<(), MarkupInvokeError> {
        if arguments.len() != self.parameters.len() {
            return Err(MarkupInvokeError::ArgumentCount {
                expected: self.parameters.len(),
                actual: arguments.len(),
            });
        }
        for (index, (value, expected)) in arguments.iter().zip(self.parameters).enumerate() {
            let expected = expected();
            if !Self::accepts_value(value, expected) {
                return Err(MarkupArguments::argument_error(
                    index,
                    expected.name(),
                    value,
                ));
            }
        }
        Ok(())
    }
    fn accepts_value(value: &MarkupValue, expected: ValueType) -> bool {
        match value.clone().and_then(ValueTypes::normalize) {
            Some(value) => ValueTypes::try_cast(&value, expected).is_some(),
            None => ValueTypes::accepts_null(expected),
        }
    }
    fn check_result(&self, result: &MarkupValue) -> Result<(), MarkupInvokeError> {
        let valid = match Self::value_return_type(self.return_type) {
            Some(expected) => Self::accepts_value(result, expected),
            None => result.is_none(),
        };
        if valid {
            Ok(())
        } else {
            Err(MarkupInvokeError::Failed(format!(
                "Delegate {} returned a value outside its declared signature",
                self.name
            )))
        }
    }
}
/// The nominal parameterless System.Action. Custom void delegates are distinct.
pub static SYSTEM_ACTION_DELEGATE: MarkupDelegateType =
    MarkupDelegateType::new("System.Action", &[], None);

/// An untyped callback (the equivalent of a delegate instance): what an
/// event subscription declared in metadata receives as its handler, and what
/// a binding to a method produces.
#[derive(Clone)]
pub struct MarkupDelegate {
    call: Rc<dyn Fn(&[MarkupValue]) -> MarkupValue>,
    method: Option<Rc<MarkupDelegateMethod>>,
    invocation_list: Option<Rc<[MarkupDelegate]>>,
    nominal_type: Option<&'static MarkupDelegateType>,
}

impl MarkupDelegate {
    pub fn new(f: impl Fn(&[MarkupValue]) -> MarkupValue + 'static) -> Self {
        Self {
            call: Rc::new(f),
            method: None,
            invocation_list: None,
            nominal_type: None,
        }
    }

    /// An explicitly typed erased callback. Arguments and result are checked by
    /// `try_invoke`; the caller supplies the correct nominal descriptor.
    pub fn new_typed(
        type_: &'static MarkupDelegateType,
        f: impl Fn(&[MarkupValue]) -> MarkupValue + 'static,
    ) -> Self {
        Self {
            call: Rc::new(f),
            method: None,
            invocation_list: None,
            nominal_type: Some(type_),
        }
    }

    /// A parameterless System.Action, with its unit result enforced by Rust.
    pub fn action(f: impl Fn() + 'static) -> Self {
        Self::new_typed(&SYSTEM_ACTION_DELEGATE, move |_| {
            f();
            None
        })
    }

    /// The declared nominal type; `None` for legacy untyped callbacks. Never
    /// infer it from the method's argument and return shape.
    pub fn delegate_type(&self) -> Option<&'static MarkupDelegateType> {
        self.nominal_type
    }

    pub fn is_of_type(&self, type_: &'static MarkupDelegateType) -> bool {
        self.nominal_type
            .is_some_and(|own| std::ptr::eq(own, type_))
    }

    /// Binds an exact-signature method with a strong target, as a new instance
    /// of the specified nominal delegate type. Signature variance, open-instance
    /// delegates and a complete CLR Type/CreateDelegate API are not supplied.
    pub fn for_typed_method(
        type_: &'static MarkupDelegateType,
        target: MarkupValue,
        declaring_type: &'static MarkupType,
        method: &'static MarkupMethod,
    ) -> Result<Self, MarkupInvokeError> {
        if !type_.accepts_method(method) {
            return Err(MarkupInvokeError::Failed(format!(
                "Method {} does not match delegate {}",
                method.name, type_.name
            )));
        }
        if !method.is_static {
            let Some(value) = target.as_ref() else {
                return Err(MarkupInvokeError::Failed(
                    "An instance delegate requires a target".into(),
                ));
            };
            if !declaring_type
                .handles
                .iter()
                .any(|handle| ValueTypes::try_cast(value, handle()).is_some())
            {
                return Err(MarkupInvokeError::Failed(
                    "Delegate target is not assignable to the declaring type".into(),
                ));
            }
        }
        let target = DelegateTarget::Strong(if method.is_static { None } else { target });
        Ok(Self::bound_with_type(
            target,
            declaring_type,
            method,
            Some(type_),
        ))
    }

    pub fn for_action_method(
        target: MarkupValue,
        declaring_type: &'static MarkupType,
        method: &'static MarkupMethod,
    ) -> Result<Self, MarkupInvokeError> {
        Self::for_typed_method(&SYSTEM_ACTION_DELEGATE, target, declaring_type, method)
    }

    /// The delegate of a method declared in metadata, bound to `target`
    /// (`method.CreateDelegate(type, target)` in the managed original).
    /// `target` is the instance for an instance method and ignored for a
    /// static one; `declaring_type` is the type whose metadata lists
    /// `method`. The delegate keeps the target alive.
    ///
    /// [`invoke`](Self::invoke) calls the method with the arguments given
    /// (after the instance) and raises a failure on the dispatcher;
    /// [`try_invoke`](Self::try_invoke) returns it.
    pub fn for_method(
        target: MarkupValue,
        declaring_type: &'static MarkupType,
        method: &'static MarkupMethod,
    ) -> Self {
        let target = DelegateTarget::Strong(if method.is_static { None } else { target });
        Self::bound(target, declaring_type, method)
    }

    /// The delegate of a method of a binding source: what a binding to a
    /// method reads. As [`for_method`](Self::for_method), but the delegate
    /// does not keep `target` alive (a source that is a reference; a plain
    /// value is held as a binding holds it, by value). Once the target is
    /// gone [`target`](Self::target) is `None`,
    /// [`is_target_alive`](Self::is_target_alive) is false and invoking the
    /// delegate does nothing.
    ///
    /// Deviation (DEVIATIONS.md, Bindings): the managed delegate has its
    /// target strongly, and so has the command made from it. A template that
    /// binds a command of one of its parts to a method of the templated
    /// control is a cycle there (the control, its template, the part, the
    /// value of its command property, the control), which the collector
    /// frees; without one it would never be freed.
    pub fn for_method_of_source(
        target: &BoxedValue,
        declaring_type: &'static MarkupType,
        method: &'static MarkupMethod,
    ) -> Self {
        let target = match method.is_static {
            true => DelegateTarget::Strong(None),
            false => DelegateTarget::Weak(WeakValue::new(target)),
        };
        Self::bound(target, declaring_type, method)
    }

    fn bound(
        target: DelegateTarget,
        declaring_type: &'static MarkupType,
        method: &'static MarkupMethod,
    ) -> Self {
        Self::bound_with_type(target, declaring_type, method, None)
    }

    fn bound_with_type(
        target: DelegateTarget,
        declaring_type: &'static MarkupType,
        method: &'static MarkupMethod,
        nominal_type: Option<&'static MarkupDelegateType>,
    ) -> Self {
        let bound = target.clone();
        Self {
            call: Rc::new(move |arguments| match bound.get() {
                Ok(target) => match invoke_method(method, &target, arguments) {
                    Ok(value) => value,
                    Err(error) => {
                        // The exception of the delegate of the reference: a handler named in
                        // markup that fails (a `try fn`) reaches the dispatcher (#567).
                        crate::threading::Dispatcher::current_dispatcher().raise_unhandled_exception(error);
                        None
                    }
                },
                Err(()) => None,
            }),
            method: Some(Rc::new(MarkupDelegateMethod {
                identity: DelegateIdentity::of(&target),
                target,
                declaring_type,
                method,
            })),
            invocation_list: None,
            nominal_type,
        }
    }

    /// Whether both handles share the same delegate allocation, independently of
    /// target/method equality (the managed ReferenceEquals distinction).
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.call, &other.call)
    }

    /// Concatenates invocation lists of handlers of the same event (`Delegate.Combine`). Null is
    /// the identity. Explicitly typed callbacks must have the same nominal type: mixing two
    /// nominal types, or a typed and an untyped value, is an error and combines nothing. Two
    /// legacy untyped values retain their previous behavior; their nominal CLR identity is
    /// unknown.
    pub fn combine(a: Option<&Self>, b: Option<&Self>) -> Result<Option<Self>, MarkupInvokeError> {
        match (a, b) {
            (None, b) => Ok(b.cloned()),
            (a, None) => Ok(a.cloned()),
            (Some(a), Some(b)) => {
                Self::check_compatible(a, b)?;
                let mut list = a.invocation_list();
                list.extend(b.invocation_list());
                Ok(Self::from_invocations(list))
            }
        }
    }

    /// Removes the last contiguous equal invocation list, including one spanning
    /// separate additions (`Delegate.Remove`). A missing/null value leaves the original
    /// allocation. Delegates of different nominal types are an error and remove nothing.
    pub fn remove(source: Option<&Self>, value: Option<&Self>) -> Result<Option<Self>, MarkupInvokeError> {
        let Some(source) = source else { return Ok(None) };
        let Some(value) = value else {
            return Ok(Some(source.clone()));
        };
        Self::check_compatible(source, value)?;
        let mut list = source.invocation_list();
        let remove = value.invocation_list();
        let Some(start) = list
            .windows(remove.len())
            .rposition(|window| window == remove)
        else {
            return Ok(Some(source.clone()));
        };
        list.drain(start..start + remove.len());
        Ok(Self::from_invocations(list))
    }

    fn same_nominal_type(&self, other: &Self) -> bool {
        match (self.nominal_type, other.nominal_type) {
            (None, None) => true,
            (Some(a), Some(b)) => std::ptr::eq(a, b),
            _ => false,
        }
    }

    /// The `ArgumentException` of `Delegate.Combine` and `Delegate.Remove` as a value: under
    /// `panic = "abort"` a mismatch must not end the process.
    fn check_compatible(a: &Self, b: &Self) -> Result<(), MarkupInvokeError> {
        if a.same_nominal_type(b) {
            Ok(())
        } else {
            Err(MarkupInvokeError::Failed("delegates must have the same nominal type".into()))
        }
    }

    /// Ordered single-cast handlers, preserving the targets/callbacks themselves.
    pub fn invocation_list(&self) -> Vec<Self> {
        self.invocation_list
            .as_ref()
            .map_or_else(|| vec![self.clone()], |list| list.to_vec())
    }

    fn from_invocations(mut list: Vec<Self>) -> Option<Self> {
        match list.len() {
            0 => None,
            1 => list.pop(),
            _ => {
                let method = list.last().unwrap().method.clone();
                let nominal_type = list.last().unwrap().nominal_type;
                let list: Rc<[Self]> = list.into();
                let calls = list.clone();
                Some(Self {
                    call: Rc::new(move |args| {
                        match calls.iter().try_fold(None, |_, item| item.try_invoke(args)) {
                            Ok(value) => value,
                            Err(error) => {
                                crate::threading::Dispatcher::current_dispatcher()
                                    .raise_unhandled_exception(error);
                                None
                            }
                        }
                    }),
                    method,
                    invocation_list: Some(list),
                    nominal_type,
                })
            }
        }
    }

    /// Calls the callback. For the delegate of a declared method
    /// ([`for_method`](Self::for_method)) a failure of the call (wrong
    /// arguments, a failing `try fn` member, such as the handler of a markup
    /// event) goes to
    /// [`Dispatcher::raise_unhandled_exception`](crate::threading::Dispatcher::raise_unhandled_exception)
    /// and the result is `None`; [`try_invoke`](Self::try_invoke) returns it.
    pub fn invoke(&self, arguments: &[MarkupValue]) -> MarkupValue {
        if self.nominal_type.is_some() {
            self.try_invoke(arguments).unwrap_or_else(|error| {
                crate::threading::Dispatcher::current_dispatcher().raise_unhandled_exception(error);
                None
            })
        } else {
            (self.call)(arguments)
        }
    }

    /// Calls the callback. For the delegate of a declared method
    /// ([`for_method`](Self::for_method)) a failure of the call (wrong
    /// arguments, a failing member) is returned.
    pub fn try_invoke(&self, arguments: &[MarkupValue]) -> Result<MarkupValue, MarkupInvokeError> {
        if let Some(type_) = self.nominal_type {
            type_.check_arguments(arguments)?;
        }
        if let Some(list) = &self.invocation_list {
            return list
                .iter()
                .try_fold(None, |_, item| item.try_invoke(arguments));
        }
        let result = match &self.method {
            Some(bound) => match bound.target.get() {
                Ok(target) => invoke_method(bound.method, &target, arguments),
                Err(()) => Ok(None),
            },
            None => Ok((self.call)(arguments)),
        }?;
        if let Some(type_) = self.nominal_type {
            type_.check_result(&result)?;
        }
        Ok(result)
    }

    /// The instance the delegate of a declared instance method is bound to
    /// (the `Target` of the managed original). `None` for a static method
    /// and for a delegate that was not created from a declared method.
    pub fn target(&self) -> MarkupValue {
        self.method
            .as_ref()
            .and_then(|bound| bound.target.get().ok().flatten())
    }

    /// Whether the delegate can still call what it was created for: false
    /// once the target of the delegate of a binding source
    /// ([`for_method_of_source`](Self::for_method_of_source)) is gone.
    pub fn is_target_alive(&self) -> bool {
        self.invocation_list.as_ref().map_or_else(
            || {
                self.method
                    .as_ref()
                    .is_none_or(|bound| bound.target.get().is_ok())
            },
            |list| list.iter().all(Self::is_target_alive),
        )
    }

    /// The declared method the delegate was created from (the `Method` of
    /// the managed original), if it was created with
    /// [`for_method`](Self::for_method).
    pub fn method(&self) -> Option<&'static MarkupMethod> {
        self.method.as_ref().map(|bound| bound.method)
    }

    /// The type whose metadata declares [`method`](Self::method).
    pub fn declaring_type(&self) -> Option<&'static MarkupType> {
        self.method.as_ref().map(|bound| bound.declaring_type)
    }
}

fn invoke_method(
    method: &'static MarkupMethod,
    target: &MarkupValue,
    arguments: &[MarkupValue],
) -> Result<MarkupValue, MarkupInvokeError> {
    if method.is_static {
        return (method.invoke)(arguments);
    }
    let mut all = Vec::with_capacity(arguments.len() + 1);
    all.push(target.clone());
    all.extend(arguments.iter().cloned());
    (method.invoke)(&all)
}

impl PartialEq for MarkupDelegate {
    fn eq(&self, other: &Self) -> bool {
        if !self.same_nominal_type(other) {
            return false;
        }
        match (&self.invocation_list, &other.invocation_list) {
            (Some(a), Some(b)) => a == b,
            (Some(_), None) | (None, Some(_)) => false,
            (None, None) => match (&self.method, &other.method) {
                (Some(a), Some(b)) => {
                    std::ptr::eq(a.declaring_type, b.declaring_type)
                        && std::ptr::eq(a.method, b.method)
                        && a.identity == b.identity
                }
                (None, None) => Rc::ptr_eq(&self.call, &other.call),
                _ => false,
            },
        }
    }
}

impl fmt::Debug for MarkupDelegate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MarkupDelegate")
    }
}

/// The name of the delegate type, as the managed original prints a delegate
/// (`System.Action`, ``System.Action`1[System.Int32]``,
/// ``System.Func`2[System.Object,System.Boolean]``) for the delegate of a
/// declared method; `System.Delegate` otherwise.
impl fmt::Display for MarkupDelegate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(type_) = self.nominal_type {
            return f.write_str(type_.name);
        }
        let Some(method) = self.method() else {
            return f.write_str("System.Delegate");
        };
        let mut types: Vec<String> = method
            .parameters
            .iter()
            .map(|parameter| ValueTypes::type_full_name(parameter()))
            .collect();
        let definition = match method.return_type {
            Some(return_type) => {
                types.push(ValueTypes::type_full_name(return_type()));
                "System.Func"
            }
            None => "System.Action",
        };
        match types.len() {
            0 => f.write_str(definition),
            count => write!(f, "{definition}`{count}[{}]", types.join(",")),
        }
    }
}

/// Converts a typed value to its untyped form: null for `()` and for an
/// empty nullable, the contents of a nullable, the object itself for a
/// reference type, the value unchanged if it is already untyped.
pub fn into_markup_value<T: PartialEq + 'static>(value: T) -> MarkupValue {
    {
        let any: &dyn Any = &value;
        if let Some(untyped) = any.downcast_ref::<BoxedValue>() {
            return Some(untyped.clone());
        }
        if let Some(untyped) = any.downcast_ref::<Option<BoxedValue>>() {
            return untyped.clone();
        }
        if any.is::<()>() {
            return None;
        }
    }
    untyped_markup_value(Rc::new(value))
}

/// The untyped form of a boxed typed value (the part of
/// [`into_markup_value`] that does not depend on the type of the value).
// Cold, as `MarkupArguments::next_place` is.
#[cold]
#[inline(never)]
#[optimize(size)]
fn untyped_markup_value(boxed: BoxedValue) -> MarkupValue {
    ValueTypes::unwrapped(boxed)
}

/// Converts an untyped value to the Rust type `T` with the assignability
/// casts of [`ValueTypes`]. `None` if the value is not assignable to `T`.
pub fn from_markup_value<T: Clone + 'static>(value: &MarkupValue) -> Option<T> {
    ArgumentPlace::find(value, ValueType::of::<T>()).map(|place| MarkupArgument::<T>::at(place).to_owned_value())
}

/// Where an untyped value is as a value of the type that was asked for: in what was given, or in what that was converted to, which this keeps.
struct ArgumentPlace<'a> {
    at: NonNull<()>,
    _converted: Option<BoxedValue>,
    _given: PhantomData<&'a MarkupValue>,
}

impl<'a> ArgumentPlace<'a> {
    /// The place of `value` as a `target`, `None` if it is not assignable to it. The one body for every type: a generated invoker has a few instructions
    /// with its types, and no conversion of its own.
    #[inline(never)]
    fn find(value: &'a MarkupValue, target: ValueType) -> Option<Self> {
        let given = |at: NonNull<()>| Some(Self { at, _converted: None, _given: PhantomData });
        if target.id() == TypeId::of::<MarkupValue>() {
            return given(NonNull::from(value).cast());
        }
        if let Some(boxed) = value {
            if let Some(exact) = NonNull::new(boxed.place_of(target.id()).cast_mut()) {
                return given(exact);
            }
            if target.id() == TypeId::of::<BoxedValue>() {
                return given(NonNull::from(boxed).cast());
            }
        }
        let converted = coerce_markup_argument(value, target)?;
        let at = NonNull::new(converted.place_of(target.id()).cast_mut())?;
        Some(Self { at, _converted: Some(converted), _given: PhantomData })
    }

    /// The same for argument `index` of a member that takes a `target`.
    fn of_argument(index: usize, value: &'a MarkupValue, target: TypeOf) -> Result<Self, MarkupInvokeError> {
        let target = target();
        Self::find(value, target).ok_or_else(|| MarkupArguments::argument_error(index, target.name(), value))
    }
}

/// An argument of a member as the type `T` the member takes: borrowed from the arguments, or from what one of them was converted to.
#[doc(hidden)]
pub struct MarkupArgument<'a, T> {
    place: ArgumentPlace<'a>,
    _type: PhantomData<&'a T>,
}

impl<'a, T: 'static> MarkupArgument<'a, T> {
    /// `place` was found for the type `T`.
    #[inline]
    fn at(place: ArgumentPlace<'a>) -> Self {
        Self { place, _type: PhantomData }
    }

    /// A clone of the value. What it was converted to is gone when this returns.
    #[inline]
    pub(super) fn to_owned_value(self) -> T
    where
        T: Clone,
    {
        T::clone(&self)
    }
}

impl<T: 'static> std::ops::Deref for MarkupArgument<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        // SAFETY: the place was found for the type `T`, in a value that is borrowed or kept as long as `self`.
        unsafe { self.place.at.cast::<T>().as_ref() }
    }
}

// Null materialization and all registry/class conversions, for a value that is not of the type asked for.
#[inline(never)]
fn coerce_markup_argument(value: &MarkupValue, target: ValueType) -> MarkupValue {
    let Some(value) = value else { return ValueTypes::try_convert(None, target)? };
    if let Some(cast) = ValueTypes::try_cast(value, target) {
        return Some(cast);
    }
    // A base handle can carry an instance of the class the parameter names.
    let object = ValueTypes::as_object(&**value)?;
    ValueTypes::from_object(target.id(), object.clone())
        .or_else(|| ValueTypes::try_convert_registered(&(Rc::new(object) as BoxedValue), target))
}

/// Maps the error of a fallible member to [`MarkupInvokeError::Failed`]; see
/// the `try` forms of [`ferro_markup_type!`](crate::ferro_markup_type).
pub fn markup_result<T, E: fmt::Display>(result: Result<T, E>) -> Result<T, MarkupInvokeError> {
    result.map_err(|error| MarkupInvokeError::Failed(error.to_string()))
}

/// The arguments of an untyped call, read in order by a generated invoker.
pub struct MarkupArguments<'a> {
    arguments: &'a [MarkupValue],
    next: usize,
}

impl<'a> MarkupArguments<'a> {
    /// Checks the number of arguments.
    pub fn new(arguments: &'a [MarkupValue], expected: usize) -> Result<Self, MarkupInvokeError> {
        if arguments.len() != expected {
            return Err(Self::count_error(expected, arguments.len()));
        }
        Ok(Self { arguments, next: 0 })
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn count_error(expected: usize, actual: usize) -> MarkupInvokeError {
        MarkupInvokeError::ArgumentCount { expected, actual }
    }

    /// The next argument as a value of the type `target`.
    // Cold: what a declaration generates for a member runs when the member was found by its name, in a document or by reflection, never for the call of
    // the member itself. There are 4,000 such functions, and the compiler finds each that always calls one of these to be cold, too: a library that is
    // linked with `-hot-cold-split` has it made for size (docs/binary-size.md, section 4.44).
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn next_place(&mut self, target: TypeOf) -> Result<ArgumentPlace<'a>, MarkupInvokeError> {
        let index = self.next;
        self.next += 1;
        ArgumentPlace::of_argument(index, &self.arguments[index], target)
    }

    /// The next argument, as a `T`.
    pub fn next<T: Clone + 'static>(&mut self) -> Result<T, MarkupInvokeError> {
        Ok(MarkupArgument::<T>::at(self.next_place(ValueType::of::<T>)?).to_owned_value())
    }

    /// The next argument, a shared handle, borrowed: the declaration-time receiver
    /// probe limits this to carriers whose clone only shares ownership. No registry
    /// borrow is held when the accessor is invoked.
    #[inline]
    pub(super) fn shared_receiver<T: 'static>(&mut self) -> Result<MarkupArgument<'a, T>, MarkupInvokeError> {
        self.next_place(ValueType::of::<T>).map(MarkupArgument::at)
    }

    /// The receiver of a call without other arguments: [`new`](Self::new) and [`shared_receiver`](Self::shared_receiver).
    #[inline]
    pub(super) fn only_receiver<T: 'static>(arguments: &'a [MarkupValue]) -> Result<MarkupArgument<'a, T>, MarkupInvokeError> {
        Self::one_place(arguments, ValueType::of::<T>).map(MarkupArgument::at)
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn one_place(arguments: &'a [MarkupValue], target: TypeOf) -> Result<ArgumentPlace<'a>, MarkupInvokeError> {
        Self::new(arguments, 1)?.next_place(target)
    }

    /// The receiver of a call with one other argument, and that argument.
    #[inline]
    pub(super) fn receiver_and_value<T: 'static, V: 'static>(
        arguments: &'a [MarkupValue],
    ) -> Result<(MarkupArgument<'a, T>, MarkupArgument<'a, V>), MarkupInvokeError> {
        let (receiver, value) = Self::two_places(arguments, ValueType::of::<T>, ValueType::of::<V>)?;
        Ok((MarkupArgument::at(receiver), MarkupArgument::at(value)))
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn two_places(arguments: &'a [MarkupValue], first: TypeOf, second: TypeOf) -> Result<(ArgumentPlace<'a>, ArgumentPlace<'a>), MarkupInvokeError> {
        let mut arguments = Self::new(arguments, 2)?;
        Ok((arguments.next_place(first)?, arguments.next_place(second)?))
    }

    /// The error of an argument that is not assignable to the type asked for.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn argument_error(index: usize, expected: &'static str, value: &MarkupValue) -> MarkupInvokeError {
        MarkupInvokeError::Argument {
            index,
            expected,
            actual: match value {
                Some(value) => value.type_name().to_string(),
                None => "null".to_string(),
            },
        }
    }
}

/// What kind of type a [`MarkupType`] describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkupTypeKind {
    /// A reference type: a class of the object model or a plain shared type.
    Class,
    /// A value type.
    Struct,
    /// An enumeration; [`MarkupType::enum_members`] lists its members.
    Enum,
    /// A contract (a trait used through a handle).
    Interface,
    /// A type that cannot be instantiated and only owns static members.
    Static,
}

/// A constant argument of a [`MarkupAttribute`].
#[derive(Clone, Copy)]
pub enum MarkupAttributeValue {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(&'static str),
    Type(TypeOf),
    /// An array argument (`new[] { ",", " " }` of the managed original).
    Array(&'static [MarkupAttributeValue]),
}

impl fmt::Debug for MarkupAttributeValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Bool(value) => write!(f, "{value}"),
            Self::Int(value) => write!(f, "{value}"),
            Self::Float(value) => write!(f, "{value:?}"),
            Self::Str(value) => write!(f, "{value:?}"),
            Self::Type(type_) => write!(f, "type({})", type_()),
            Self::Array(items) => f.debug_list().entries(items.iter()).finish(),
        }
    }
}

impl PartialEq for MarkupAttributeValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Float(a), Self::Float(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Type(a), Self::Type(b)) => a() == b(),
            (Self::Array(a), Self::Array(b)) => a == b,
            _ => false,
        }
    }
}

/// Turns a literal of an attribute declaration into a
/// [`MarkupAttributeValue`] in constant context; see
/// [`ferro_markup_type!`](crate::ferro_markup_type).
#[doc(hidden)]
pub struct MarkupLiteral<T>(pub T);

impl MarkupLiteral<&'static str> {
    pub const fn value(self) -> MarkupAttributeValue {
        MarkupAttributeValue::Str(self.0)
    }
}

impl MarkupLiteral<bool> {
    pub const fn value(self) -> MarkupAttributeValue {
        MarkupAttributeValue::Bool(self.0)
    }
}

impl MarkupLiteral<i64> {
    pub const fn value(self) -> MarkupAttributeValue {
        MarkupAttributeValue::Int(self.0)
    }
}

impl MarkupLiteral<f64> {
    pub const fn value(self) -> MarkupAttributeValue {
        MarkupAttributeValue::Float(self.0)
    }
}

impl MarkupLiteral<char> {
    pub const fn value(self) -> MarkupAttributeValue {
        MarkupAttributeValue::Int(self.0 as i64)
    }
}

/// An attribute of a type or member: the data of a custom attribute of the
/// managed original (`[DependsOn("Property")]`,
/// `[TemplateContent(TemplateResultType = typeof(..))]`).
///
/// `name` is the attribute name without the `Attribute` suffix; the names of
/// the attributes the framework itself understands are the constants of
/// [`attributes`](super::attributes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkupAttribute {
    pub name: &'static str,
    /// The constructor arguments.
    pub arguments: &'static [MarkupAttributeValue],
    /// The named arguments.
    pub properties: &'static [(&'static str, MarkupAttributeValue)],
}

impl MarkupAttribute {
    /// The named argument `name`.
    pub fn property(&self, name: &str) -> Option<MarkupAttributeValue> {
        self.properties.iter().find(|(n, _)| *n == name).map(|(_, value)| *value)
    }
}

/// The name and attributes of a parameter of a [`MarkupConstructor`]
/// (`[InheritDataTypeFrom(..)] FerroProperty property` of the managed
/// original).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkupParameter {
    /// The parameter name, when the declaration states it.
    pub name: Option<&'static str>,
    pub attributes: &'static [MarkupAttribute],
}

impl MarkupConstructor {
    /// The declared name of parameter `index`.
    pub fn parameter_name(&self, index: usize) -> Option<&'static str> {
        self.parameter_info.get(index).and_then(|parameter| parameter.name)
    }

    /// The declared attributes of parameter `index`.
    pub fn parameter_attributes(&self, index: usize) -> &'static [MarkupAttribute] {
        self.parameter_info.get(index).map_or(&[], |parameter| parameter.attributes)
    }
}

/// The members of a declaration that only a document or a binding of FerroUI finds by name
/// (constructors with arguments, methods, static properties), as the declaration records them:
/// none in the library of a language that compiles its documents itself (the feature
/// `compiled-documents` of this crate without `named-members`). The value of a table is made at
/// compile time, so what is not recorded is not referred to, and is not linked.
#[doc(hidden)]
pub const fn __named_members<T>(members: &'static [T]) -> &'static [T] {
    if cfg!(all(feature = "compiled-documents", not(feature = "named-members"), not(test))) {
        &[]
    } else {
        members
    }
}

/// A constructor with arguments. (The parameterless constructor of a class
/// is its [`TypeInfo::default_constructor`]; other types list it here with
/// no parameters.)
#[derive(Clone, Copy)]
pub struct MarkupConstructor {
    pub parameters: &'static [TypeOf],
    /// What the declaration states about each parameter beyond its type
    /// (its name and attributes), by index. Empty when the constructor is
    /// declared in the positional form `(A, B) => callable`, otherwise as
    /// long as [`parameters`](Self::parameters).
    pub parameter_info: &'static [MarkupParameter],
    /// Creates the instance from the arguments.
    pub invoke: MarkupInvoke,
    /// The typed function the declaration generated for the constructor
    /// (see [`MarkupEmit`]): `__markup_new_<n>(a0: A, ..) -> T`, where `T` is
    /// the value type of the declared type ([`MarkupType::value`]).
    pub emit: CompilerMetadata<Option<MarkupEmit>>,
}

/// A property that is not a registered property: a plain property with a
/// getter and/or a setter. Collections are read-only properties whose type
/// has an `Add` method.
#[derive(Clone, Copy)]
pub struct MarkupProperty {
    pub name: &'static str,
    pub type_: TypeOf,
    /// Reads the property: `(instance) -> value`.
    pub get: Option<MarkupInvoke>,
    /// Writes the property: `(instance, value)`.
    pub set: Option<MarkupInvoke>,
    pub attributes: &'static [MarkupAttribute],
    /// Adds the TYPED element of this property to a compiled binding path
    /// built at run time (what `CompiledBindingPathBuilder::typed_property`
    /// adds in generated code), so that a binding whose path is this single
    /// property is a typed binding expression. Generated by the declaration
    /// forms from the accessors; the hook returns `None` (and the caller
    /// uses the untyped element) unless the instance type of the declaration
    /// is a shared reference type `Rc<S>` (notifying or not). `None` for a static
    /// property, for a property with a fallible setter and for a declaration
    /// whose instance type cannot be such a handle (a class of the object
    /// model, a `struct` or a contract without `this:`). See
    /// [`typed_path`](super::typed_path). Without the feature `typed-path-metadata` of this
    /// crate, which the run-time XAML loader enables, `None` for every property whose getter
    /// cannot fail: generated code names the typed functions of such a property itself.
    pub typed_path_element: Option<super::typed_path::TypedPathElement>,
    /// The typed accessor functions the declaration generated for the
    /// getter and the setter (see [`MarkupEmit`]); `None` for an accessor
    /// that is not declared.
    pub emit_get: CompilerMetadata<Option<MarkupEmit>>,
    pub emit_set: CompilerMetadata<Option<MarkupEmit>>,
    /// The metadata of the value type of the property, when it has metadata
    /// ([`MarkupTyped`]: `T`, `Option<T>`, `Rc<T>` or `Option<Rc<T>>`). With the tables of
    /// types trimmed (without `full-reflection`), registering a type registers the metadata of
    /// the value types of its properties, which a binding through the property finds by
    /// handle. The declaration forms generate it; `|| None` otherwise.
    pub value_markup: fn() -> Option<&'static MarkupType>,
}

/// What only the emitter of Rust source reads (the typed functions of
/// [`MarkupEmit`], the instance and value types of a declaration): the value
/// itself with the `compiler-metadata` feature, a zero-sized [`NotRecorded`]
/// without it, so that shipped applications carry neither the data nor the
/// code the declaration macros would generate for it.
#[cfg(feature = "compiler-metadata")]
pub type CompilerMetadata<T> = T;

/// What only the emitter of Rust source reads; see the other definition.
#[cfg(not(feature = "compiler-metadata"))]
pub type CompilerMetadata<T> = NotRecorded<T>;

/// The zero-sized stand-in of [`CompilerMetadata`] without the
/// `compiler-metadata` feature: nothing is recorded.
pub struct NotRecorded<T>(std::marker::PhantomData<fn() -> T>);

impl<T> NotRecorded<T> {
    /// Nothing.
    pub const fn new() -> Self {
        Self(std::marker::PhantomData)
    }
}

impl<T> Clone for NotRecorded<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for NotRecorded<T> {}

impl<T> fmt::Debug for NotRecorded<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NotRecorded")
    }
}

/// The value of a [`CompilerMetadata`] slot a declaration leaves empty.
#[cfg(feature = "compiler-metadata")]
pub const fn not_recorded<T>() -> CompilerMetadata<Option<T>> {
    None
}

/// The value of a [`CompilerMetadata`] slot a declaration leaves empty.
#[cfg(not(feature = "compiler-metadata"))]
pub const fn not_recorded<T>() -> CompilerMetadata<Option<T>> {
    NotRecorded::new()
}

/// A typed function the declaration forms generate for a declared member,
/// for the emitter of Rust source: an associated function of the declared
/// type (`#[doc(hidden)] pub fn __markup_get_Child(this: &Ref<Border>) -> ..`),
/// public wherever the type is, that calls the declared callable with
/// exactly the declared types. Generated code calls it by the public path
/// of the type and `function`, whatever form the callable has (a path or a
/// closure).
///
/// | Member | Function |
/// |---|---|
/// | property getter / setter | `__markup_get_<Name>(this: &This) -> T` / `__markup_set_<Name>(this: &This, value: T)` |
/// | static property getter / setter | `__markup_static_get_<Name>() -> T` / `__markup_static_set_<Name>(value: T)` |
/// | method (instance or static), in declaration order `n` | `__markup_<Name>_<n>([this: &This,] a0: A, ..) -> R` |
/// | constructor, in declaration order `n` | `__markup_new_<n>(a0: A, ..) -> T` |
/// | static field | `__markup_field_<Name>() -> T` |
/// | `Parse(string)` | `__markup_parse(text: String) -> Result<T, MarkupInvokeError>` |
///
/// A fallible member (`try`) returns `Result<T, MarkupInvokeError>`
/// ([`markup_result`] of the callable's result).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkupEmit {
    /// The name of the associated function.
    pub function: &'static str,
    /// Whether the function returns `Result<_, MarkupInvokeError>`.
    pub fallible: bool,
}

/// An indexer (`this[..]` of the managed original): a property with index
/// parameters. Binding paths reach it with `Path[0]` / `Path[key]`.
#[derive(Clone, Copy)]
pub struct MarkupIndexer {
    /// The types of the index parameters, in order.
    pub parameters: &'static [TypeOf],
    /// The type of the values of the indexer.
    pub type_: TypeOf,
    /// Reads the value: `(instance, index..) -> value`.
    pub get: Option<MarkupInvoke>,
    /// Writes the value: `(instance, index.., value)`.
    pub set: Option<MarkupInvoke>,
    pub attributes: &'static [MarkupAttribute],
}

/// A method: an instance method (`Add`, a command method, an event handler)
/// or a static one (`Parse`, a factory method, an attached property
/// accessor).
#[derive(Clone, Copy)]
pub struct MarkupMethod {
    pub name: &'static str,
    pub is_static: bool,
    /// The parameter types, without the instance.
    pub parameters: &'static [TypeOf],
    /// `None` for a method that returns nothing.
    pub return_type: Option<TypeOf>,
    /// Calls the method: `(instance, arguments..)`, or `(arguments..)` for
    /// a static method.
    pub invoke: MarkupInvoke,
    pub attributes: &'static [MarkupAttribute],
    /// The typed function the declaration generated for the method (see
    /// [`MarkupEmit`]).
    pub emit: CompilerMetadata<Option<MarkupEmit>>,
}

/// A static field of the managed original: a `static readonly` field or a
/// constant (`Button.ClickEvent`, `ObjectConverters.IsNull`). A static
/// PROPERTY (`static T Name { get; }`: `Brushes.Red`) is declared in
/// [`MarkupType::static_properties`].
#[derive(Clone, Copy)]
pub struct MarkupField {
    pub name: &'static str,
    pub type_: TypeOf,
    pub get: fn() -> MarkupValue,
    pub attributes: &'static [MarkupAttribute],
    /// The typed function of the field, for the emitter of Rust source.
    pub emit: CompilerMetadata<Option<MarkupEmit>>,
}

/// An event that is not a routed event: handlers are attached through
/// `add` (or [`subscribe`](Self::subscribe)).
#[derive(Clone, Copy)]
pub struct MarkupEvent {
    /// A static event subscribes with `(handler)`, without an instance.
    pub is_static: bool,
    pub name: &'static str,
    /// The types of the arguments the event passes to its handlers
    /// (sender first, where the event has one).
    pub arguments: &'static [TypeOf],
    /// Subscribes a handler: `(instance, handler)`, or `(handler)` for a static
    /// event, where the handler is a
    /// [`MarkupDelegate`] called with the event arguments in untyped form.
    /// Returns the subscription as an untyped `Rc<dyn IDisposable>`
    /// ([`subscription_of`](Self::subscription_of)), or null when the event
    /// offers no way to remove the handler.
    pub add: MarkupInvoke,
    /// Optional removal with the same receiver convention as add.
    pub remove: Option<MarkupInvoke>,
    /// Whether this event's accessor declarations accept a null delegate.
    pub handler_nullable: bool,
    /// Public add_/remove_ descriptors of a paired declaration. These are separate
    /// from explicit methods so declaration order cannot overwrite either list.
    pub accessor_methods: &'static [MarkupMethod],
}

impl MarkupEvent {
    /// Attaches `handler` to the event of `target` (the `add` accessor of the
    /// managed event, `EventInfo.AddEventHandler`) and returns the
    /// subscription: disposing it removes the handler (the `remove`
    /// accessor, `EventInfo.RemoveEventHandler`). `Ok(None)` when the event
    /// declares no way to remove a handler.
    ///
    /// `target` is the instance in untyped form, as for every member
    /// invoker. The error is the one of `add`: a target that is not an
    /// instance of the declaring type, or the failure of a fallible
    /// subscription.
    pub fn subscribe(
        &self,
        target: MarkupValue,
        handler: MarkupDelegate,
    ) -> Result<Option<Rc<dyn IDisposable>>, MarkupInvokeError> {
        let handler: BoxedValue = Rc::new(handler);
        let result = (self.add)(&[target, Some(handler)])?;
        Ok(Self::subscription_of(&result))
    }

    /// The subscription in the result of `add`: the untyped
    /// `Rc<dyn IDisposable>` the declaration boxed, `None` for null.
    pub fn subscription_of(value: &MarkupValue) -> Option<Rc<dyn IDisposable>> {
        value.as_ref()?.downcast_ref::<Rc<dyn IDisposable>>().cloned()
    }

    /// The result of `add` for what a subscription function returned: the
    /// disposable boxed as an untyped value, null for none. Used by the
    /// `events:` declarations of the metadata macros, and by a hand-written
    /// `add`.
    pub fn subscription_value(subscription: impl IntoMarkupSubscription) -> MarkupValue {
        subscription.into_markup_subscription().map(|subscription| Rc::new(subscription) as BoxedValue)
    }
}

/// What the subscription function of an event declaration may return: a
/// disposable that removes the handler, or nothing (`()`) for an event that
/// offers no way to remove a handler.
pub trait IntoMarkupSubscription {
    /// The subscription as a shared disposable, if there is one.
    fn into_markup_subscription(self) -> Option<Rc<dyn IDisposable>>;
}

impl IntoMarkupSubscription for () {
    fn into_markup_subscription(self) -> Option<Rc<dyn IDisposable>> {
        None
    }
}

impl IntoMarkupSubscription for Rc<dyn IDisposable> {
    fn into_markup_subscription(self) -> Option<Rc<dyn IDisposable>> {
        Some(self)
    }
}

impl<T: IDisposable + 'static> IntoMarkupSubscription for Rc<T> {
    fn into_markup_subscription(self) -> Option<Rc<dyn IDisposable>> {
        Some(self)
    }
}

/// A guard is detached: markup keeps the handler for the life of its element
/// unless it removes it through the handle.
impl IntoMarkupSubscription for crate::reactive::Subscription {
    fn into_markup_subscription(self) -> Option<Rc<dyn IDisposable>> {
        Some(self.detach())
    }
}

impl IntoMarkupSubscription for Option<Rc<dyn IDisposable>> {
    fn into_markup_subscription(self) -> Option<Rc<dyn IDisposable>> {
        self
    }
}

/// A member of an enumeration.
#[derive(Clone, Copy)]
pub struct MarkupEnumMember {
    pub name: &'static str,
    /// The numeric value (the bits, for a flags enumeration). The member as a
    /// value of the enumeration type is [`get`](Self::get): the conversion
    /// of this value ([`MarkupType::enum_from_value`]), so that a member
    /// costs no code of its own.
    pub value: i64,
    /// The identifier of the Rust variant of a plain enumeration (the member
    /// name unless the declaration renames it), for the emitter of Rust
    /// source: the member is `<public path of the type>::<rust_variant>`.
    /// `None` for the members of a set of flags (their constants are
    /// arbitrary expressions).
    pub rust_variant: Option<&'static str>,
}

impl MarkupEnumMember {
    /// The member as a value of the enumeration type `markup` (the
    /// enumeration that lists it): the value of the enumeration with the
    /// numeric value of the member. `None` only for metadata without
    /// [`MarkupType::enum_values`].
    pub fn get(&self, markup: &MarkupType) -> Option<BoxedValue> {
        markup.enum_from_value(self.value)
    }
}

/// How the values of an enumeration and its numeric values convert to one another: the casts
/// `(TEnum)value` and `(int)value` of the managed original ([`MarkupType::enum_from_value`],
/// [`MarkupType::enum_to_value`]).
#[derive(Clone, Copy)]
pub enum MarkupEnumValues {
    /// The members of an enumeration declared with [`ferro_markup_enum!`](crate::ferro_markup_enum):
    /// the table of its members, static values of the type in the order of
    /// [`MarkupType::enum_members`] ([`StyledValue::MEMBERS`](crate::StyledValue::MEMBERS)). The
    /// conversions are code that every enumeration shares: a number converts to the member that
    /// has it (a box of the static member), a number no member has to nothing, and a value of the
    /// type to its numeric value.
    Members(&'static crate::EnumMembers),
    /// The conversions of a declaration written by hand, or of a set of flags: an enumeration
    /// that accepts numbers no member has, or values that combine members.
    Functions {
        /// `(TEnum)value`: the value of the enumeration with the numeric value, `None` for a number
        /// that is not a value of the type.
        from_value: fn(i64) -> Option<BoxedValue>,
        /// `(int)value`: the numeric value of a value of the enumeration, `None` for a value that
        /// is not of the type.
        to_value: fn(&dyn crate::AnyValue) -> Option<i64>,
    },
}

/// States that a type is an instantiation of a generic type
/// (`FerroList<T>`): the name of the definition with its arity, as the
/// managed original spells it (``FerroList`1``), and the type arguments.
#[derive(Clone, Copy)]
pub struct MarkupGeneric {
    pub definition: &'static str,
    pub arguments: &'static [TypeOf],
}

/// The markup metadata of a type. Built by the declaration macros as
/// constant data; see the [module documentation](self).
///
/// A `MarkupType` is built only through [`MarkupType::new`] and the struct
/// update syntax (`MarkupType { events: .., ..MarkupType::new(name, kind, module_path!()) }`):
/// its fields grow with the compiler metadata of the markup compiler, and an
/// added field is not a breaking change of the API (docs/release.md, "API
/// stability").
#[derive(Clone, Copy)]
pub struct MarkupType {
    /// The type name, without namespace, as markup spells it.
    pub name: &'static str,
    /// The dotted namespace, when it is not the namespace registered for
    /// [`module_path`](Self::module_path) (types that mirror runtime library
    /// types state `"System"` here).
    pub explicit_namespace: Option<&'static str>,
    /// The Rust module that declares the type (`module_path!()`).
    pub module_path: &'static str,
    pub kind: MarkupTypeKind,
    /// The Rust types values of this type are held in, the untyped
    /// (canonical) form first: `[Ref<T>, Option<Ref<T>>]` for a class,
    /// `[T, Rc<T>, Option<Rc<T>>]` for a reference type, `[T]` for a
    /// value type (its nullable form `Option<T>` is a type of its own, as
    /// in the managed original), `[Rc<dyn I>, Option<Rc<dyn I>>]` for a
    /// contract. Empty for static types.
    pub handles: &'static [TypeOf],
    /// The nullable form of a value type or enumeration (`Option<T>`), which
    /// is a type of its own (the `Nullable<T>` of the managed original).
    /// `None` for every other kind of type.
    pub nullable: Option<TypeOf>,
    /// The class of the object model this metadata belongs to, if any.
    pub type_info: Option<fn() -> &'static TypeInfo>,
    /// The base type (by one of its handles). Classes of the object model
    /// leave this empty: their base is [`TypeInfo::base_type`].
    pub base: Option<TypeOf>,
    /// The contracts the type implements (by their handles), in addition
    /// to the ones of its base type.
    pub interfaces: &'static [TypeOf],
    pub generic: Option<MarkupGeneric>,
    /// The name of the content property (the `[Content]` attribute of the
    /// managed original). Inherited by deriving types.
    pub content_property: Option<&'static str>,
    /// Converts text to a value of the type: `(text) -> value`. The
    /// `Parse(string)` method of the managed original.
    pub parse: Option<MarkupInvoke>,
    pub constructors: &'static [MarkupConstructor],
    pub properties: &'static [MarkupProperty],
    /// The indexers the type declares (not the ones of its base types), in
    /// declaration order.
    pub indexers: &'static [MarkupIndexer],
    /// Attributes of REGISTERED properties (styled, direct, attached) the
    /// type declares or owns, by property name. Registered properties need
    /// no declaration; this only carries what the property system does not
    /// know about them (`[DependsOn]`, `[ResolveByName]`,
    /// `[InheritDataTypeFromItems]`, `[TemplateContent]`, ...).
    pub property_attributes: &'static [(&'static str, &'static [MarkupAttribute])],
    pub methods: &'static [MarkupMethod],
    /// The static fields and constants (`static readonly` / `const` of the
    /// managed original).
    pub fields: &'static [MarkupField],
    /// The static properties (`static T Name { get; set; }` of the managed
    /// original): the accessors take no instance, `get` is `() -> value`
    /// and `set` is `(value)`.
    pub static_properties: &'static [MarkupProperty],
    pub events: &'static [MarkupEvent],
    pub enum_members: &'static [MarkupEnumMember],
    /// Whether an enumeration is a set of flags.
    pub is_flags: bool,
    /// How the values of an enumeration and its numeric values convert to one another
    /// ([`enum_from_value`](Self::enum_from_value), [`enum_to_value`](Self::enum_to_value)): the
    /// table of the members of a declared enumeration, or the conversions of a declaration written
    /// by hand. `None` for every other type.
    pub enum_values: Option<&'static MarkupEnumValues>,
    /// Explicit associated function `fn(i32) -> enum value` on the public metadata
    /// carrier, for unnamed numeric literals of an open plain enumeration.
    /// Declares support for every signed Int32 value; absent for closed enums.
    /// Compiler metadata names the typed function; it never guesses a constructor.
    pub enum_i32_factory: CompilerMetadata<Option<&'static str>>,
    pub attributes: &'static [MarkupAttribute],
    /// Views an untyped value of this type as a source of property change
    /// notifications (the `INotifyPropertyChanged` of the managed original),
    /// for types that are not classes of the object model: view models.
    /// Bindings resolved through metadata (reflection bindings, compiled
    /// bindings built at run time) subscribe through it; `None` means the
    /// properties of the type are read once.
    pub notify_property_changed:
        Option<fn(&dyn crate::AnyValue) -> Option<&dyn crate::data::model::INotifyPropertyChanged>>,
    /// Views an untyped value of this type as a source of data validation error
    /// notifications (the `INotifyDataErrorInfo` of the managed original), for
    /// types that are not classes of the object model: view models and models.
    /// `IndeiValidationPlugin` observes it without needing a separate
    /// `ModelTypes` registration.
    pub notify_data_error_info:
        Option<fn(&dyn crate::AnyValue) -> Option<&dyn crate::data::model::INotifyDataErrorInfo>>,
    /// The Rust type instance members receive (`&This`): the `this:` of the
    /// declaration, else the declared type (`Ref<Class>` for a class). The
    /// typed functions of the instance members ([`MarkupEmit`]) take it.
    pub this: CompilerMetadata<Option<TypeOf>>,
    /// The Rust type of a value of the type as its constructors and its
    /// `Parse` return it, and so their typed functions ([`MarkupEmit`]):
    /// the instance type when the declaration states `this:`, else the
    /// first of its handles, else the declared type (`Rc<dyn Trait>` for a
    /// contract). `Ref<Class>` for a class.
    pub value: CompilerMetadata<Option<TypeOf>>,
    /// The actual Rust declaration that owns the typed metadata functions.
    /// It can differ from `this`/`value` for external-model descriptor carriers.
    /// Compiler-only, like the typed function and public-path tables.
    pub owner_rust_name: CompilerMetadata<Option<fn() -> &'static str>>,
    /// Registers the declared type with the untyped value conversions when the metadata
    /// becomes known (#566): the [`ValueTypeRegistration`](crate::data::core::ValueTypeRegistration)
    /// of the type, when it has one, made a used type ([`ValueTypes::register_used`](crate::data::core::ValueTypes::register_used)).
    /// The declaration macros state it; it does nothing for a type without registrations. It
    /// runs once, when the metadata is first registered: as the value type of a property of a
    /// registered type, as a type of an application, or with the tables of types.
    pub value_types: Option<fn()>,
}

impl MarkupType {
    /// Metadata that states nothing but the name and kind of the type.
    pub const fn new(name: &'static str, kind: MarkupTypeKind, module_path: &'static str) -> Self {
        Self {
            name,
            explicit_namespace: None,
            module_path,
            kind,
            handles: &[],
            nullable: None,
            type_info: None,
            base: None,
            interfaces: &[],
            generic: None,
            content_property: None,
            parse: None,
            constructors: &[],
            properties: &[],
            indexers: &[],
            property_attributes: &[],
            methods: &[],
            fields: &[],
            static_properties: &[],
            events: &[],
            enum_members: &[],
            is_flags: false,
            enum_values: None,
            enum_i32_factory: not_recorded(),
            attributes: &[],
            notify_property_changed: None,
            notify_data_error_info: None,
            this: not_recorded(),
            value: not_recorded(),
            owner_rust_name: not_recorded(),
            value_types: None,
        }
    }

    #[cfg(feature = "compiler-metadata")]
    /// Declares the public Rust paths of markup types: the metadata of a
    /// type, the path another crate names the type by
    /// (`"ferroui_base::layout::HorizontalAlignment"`) and whether the path
    /// names a trait (a contract, whose values are `Rc<dyn Trait>`). Called
    /// from the `register_types()` of a crate with the table of its
    /// generated `rust_paths.rs` ([`ferro_rust_paths!`](crate::ferro_rust_paths)).
    /// The emitter of Rust source reads the table; nothing else does.
    pub fn register_rust_paths(paths: &[(&'static MarkupType, &'static str, bool)]) {
        let mut table = rust_paths().write().unwrap_or_else(|e| e.into_inner());
        for &(markup, path, is_trait) in paths {
            table.insert(markup as *const MarkupType as usize, (markup, path, is_trait));
        }
    }

    #[cfg(feature = "compiler-metadata")]
    /// The public Rust path of the type
    /// ([`register_rust_paths`](Self::register_rust_paths)), if its crate
    /// recorded one; for a contract, the path of the trait.
    pub fn rust_path(&'static self) -> Option<&'static str> {
        self.rust_path_entry().map(|entry| entry.1)
    }

    #[cfg(feature = "compiler-metadata")]
    /// Whether the recorded public Rust path names a trait.
    pub fn rust_path_is_trait(&'static self) -> bool {
        self.rust_path_entry().is_some_and(|entry| entry.2)
    }

    #[cfg(feature = "compiler-metadata")]
    fn rust_path_entry(&'static self) -> Option<(&'static MarkupType, &'static str, bool)> {
        rust_paths().read().unwrap_or_else(|e| e.into_inner()).get(&(self as *const MarkupType as usize)).copied()
    }

    #[cfg(feature = "compiler-metadata")]
    /// Every markup type with a registered public Rust path, with the path
    /// and whether it names a trait, in no particular order.
    pub fn all_rust_paths() -> Vec<(&'static MarkupType, &'static str, bool)> {
        rust_paths().read().unwrap_or_else(|e| e.into_inner()).values().copied().collect()
    }

    /// The dotted, markup-facing namespace of the type.
    pub fn namespace(&self) -> &'static str {
        match self.explicit_namespace {
            Some(namespace) => namespace,
            None => TypeInfo::namespace_of_module(self.module_path),
        }
    }

    /// The namespace-qualified name of the type.
    pub fn full_name(&self) -> String {
        match self.namespace() {
            "" => self.name.to_string(),
            namespace => format!("{namespace}.{}", self.name),
        }
    }

    /// The untyped (canonical) handle type of the type, if it has values.
    pub fn handle(&self) -> Option<ValueType> {
        self.handles.first().map(|handle| handle())
    }

    /// The plain property `name` declared by this type (not by its base
    /// types).
    pub fn find_property(&self, name: &str) -> Option<&'static MarkupProperty> {
        self.properties.iter().find(|p| p.name == name)
    }

    /// The indexer this type declares (not its base types) that takes
    /// `parameter_count` index arguments.
    pub fn find_indexer(&self, parameter_count: usize) -> Option<&'static MarkupIndexer> {
        self.indexers.iter().find(|indexer| indexer.parameters.len() == parameter_count)
    }

    /// The registered metadata of the base type ([`base`](Self::base)): for
    /// a class of the object model the metadata of the nearest base class
    /// that has any, otherwise the registered type that the base handle
    /// belongs to. This is how untyped code walks the hierarchy of a type,
    /// as reflection walks base classes.
    pub fn base_type(&self) -> Option<&'static MarkupType> {
        if let Some(type_info) = self.type_info {
            let mut current = type_info().base_type();
            while let Some(class) = current {
                if let Some(markup) = class.markup() {
                    return Some(markup);
                }
                current = class.base_type();
            }
        }
        Self::find_by_handle(self.base?().id())
    }

    /// The attributes this type declares for its registered property `name`.
    pub fn find_property_attributes(&self, name: &str) -> &'static [MarkupAttribute] {
        self.property_attributes.iter().find(|(n, _)| *n == name).map_or(&[], |(_, attributes)| *attributes)
    }

    /// Explicit methods and the public accessors of paired event declarations.
    pub fn declared_methods(&self) -> impl Iterator<Item = &'static MarkupMethod> + 'static {
        self.methods.iter().chain(self.events.iter().flat_map(|event| event.accessor_methods))
    }

    /// The methods named `name` declared by this type.
    pub fn find_methods<'a>(&self, name: &'a str) -> impl Iterator<Item = &'static MarkupMethod> + 'a {
        self.declared_methods().filter(move |m| m.name == name)
    }

    /// The static field `name` declared by this type.
    pub fn find_field(&self, name: &str) -> Option<&'static MarkupField> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// The static property `name` declared by this type.
    pub fn find_static_property(&self, name: &str) -> Option<&'static MarkupProperty> {
        self.static_properties.iter().find(|p| p.name == name)
    }

    /// The event `name` declared by this type.
    pub fn find_event(&self, name: &str) -> Option<&'static MarkupEvent> {
        self.events.iter().find(|e| e.name == name)
    }

    /// The attribute `name` of the type.
    pub fn find_attribute(&self, name: &str) -> Option<&'static MarkupAttribute> {
        self.attributes.iter().find(|a| a.name == name)
    }

    /// The enumeration member `name`; `ignore_case` as the managed
    /// `Enum.Parse(.., ignoreCase)`.
    pub fn find_enum_member(&self, name: &str, ignore_case: bool) -> Option<&'static MarkupEnumMember> {
        self.enum_members
            .iter()
            .find(|m| if ignore_case { m.name.eq_ignore_ascii_case(name) } else { m.name == name })
    }

    /// The value of the members of the enumeration named in `text` as its
    /// default converter reads them (`EnumConverter`): a name in any case
    /// with space around it, the names of flags separated by commas; `None`
    /// when a name is of no member.
    #[inline(never)]
    pub fn find_enum_value(&self, text: &str) -> Option<i64> {
        text.split(',').try_fold(0, |value, name| Some(value | self.find_enum_member(name.trim(), true)?.value))
    }

    /// The first enumeration member that `value` (a value of the enumeration
    /// type) is: the member with its numeric value. `None` for a value of
    /// another type and for a combination of flags that is no member.
    pub fn find_enum_member_of(&self, value: &dyn crate::AnyValue) -> Option<&'static MarkupEnumMember> {
        let number = self.enum_to_value(value)?;
        self.enum_members.iter().find(|m| m.value == number)
    }

    /// Converts a numeric value to a value of the enumeration: the cast `(TEnum)value` of the
    /// managed original ([`enum_values`](Self::enum_values)). For a declared enumeration the
    /// number of a member converts to the member, and any other number to nothing; a declaration
    /// written by hand may accept numbers no member has, and a set of flags combinations of its
    /// members. `None` for a type that is no enumeration.
    pub fn enum_from_value(&self, value: i64) -> Option<BoxedValue> {
        match *self.enum_values? {
            MarkupEnumValues::Members(members) => crate::ferro_property::box_enum_member(members, members.index_of(value)?),
            MarkupEnumValues::Functions { from_value, .. } => from_value(value),
        }
    }

    /// The numeric value of a value of the enumeration: the cast `(int)value` of the managed
    /// original ([`enum_values`](Self::enum_values)). `None` for a value that is not of the
    /// enumeration type, and for a type that is no enumeration.
    pub fn enum_to_value(&self, value: &dyn crate::AnyValue) -> Option<i64> {
        match *self.enum_values? {
            MarkupEnumValues::Members(members) => members.number_of(value.as_any()),
            MarkupEnumValues::Functions { to_value, .. } => to_value(value),
        }
    }

    /// Adds a type to the process-wide table of types with markup metadata,
    /// making it discoverable with [`find`](Self::find) and
    /// [`find_by_handle`](Self::find_by_handle). Registering a type again
    /// does nothing.
    ///
    /// Always registers. An application registers its own types with this
    /// function; a crate of the framework registers its table of types from
    /// its `register_types()` function with
    /// [`register_table`](Self::register_table). The metadata of a class of
    /// the object model needs no registration to be reachable from its
    /// runtime type ([`TypeInfo::markup`]).
    pub fn register(type_: &'static MarkupType) {
        Self::register_all(&[type_]);
    }

    /// Registers several types; see [`register`](Self::register).
    ///
    /// Always registers. An application registers its own types with this
    /// function or [`register`](Self::register); a crate of the framework
    /// registers its table of types with [`register_table`](Self::register_table).
    #[inline(always)]
    pub fn register_all(types: &[&'static MarkupType]) {
        Self::register_all_tables(types);
    }

    /// Registers the table of types of a crate of the framework, at start-up
    /// from the crate's `register_types()` function; as
    /// [`register_all`](Self::register_all). Without the feature
    /// `full-reflection` the table is trimmed: this does nothing, and what only
    /// the table reaches is left out of the binary. An application registers
    /// its own types with [`register`](Self::register) or
    /// [`register_all`](Self::register_all), which always register.
    #[cfg(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test))]
    #[inline(always)]
    pub fn register_table(types: &[&'static MarkupType]) {
        Self::register_all_tables(types);
    }

    /// Trimmed (without `full-reflection`): the table is not kept.
    #[cfg(not(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test)))]
    #[inline(always)]
    pub fn register_table(types: &[&'static MarkupType]) {
        let _ = types;
    }

    fn register_all_tables(types: &[&'static MarkupType]) {
        let mut registry = registry().write().unwrap_or_else(|e| e.into_inner());
        for type_ in types {
            registry.insert(type_);
        }
    }

    /// Registers the metadata of a type that is used: the value type of a property, when the
    /// property is registered ([`ferro_property!`](crate::ferro_property)). What finds metadata
    /// by handle (the text of an enumeration member, the parsing of text) then knows the type
    /// with the tables of types trimmed. With `full-reflection` the tables already hold
    /// every type, and this does nothing.
    #[cfg(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), ferroui_no_reflection, test))]
    #[inline(always)]
    pub fn register_used(type_: &'static MarkupType) {
        let _ = type_;
    }

    /// Trimmed (without `full-reflection`): see the other definition.
    #[cfg(not(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), ferroui_no_reflection, test)))]
    pub fn register_used(type_: &'static MarkupType) {
        registry().write().unwrap_or_else(|e| e.into_inner()).insert(type_);
    }

    /// The metadata of `T` for [`Self::register_used`], which is asked of the crate that
    /// declares `T` ([`MarkupTyped::__markup`]). With the tables of types every type is
    /// registered already and nothing is asked.
    #[cfg(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), ferroui_no_reflection, test))]
    #[inline(always)]
    pub(crate) fn used<T: MarkupTyped + ?Sized>() -> Option<fn() -> &'static MarkupType> {
        None
    }

    /// Trimmed (without `full-reflection`): see the other definition.
    #[cfg(not(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), ferroui_no_reflection, test)))]
    #[inline(always)]
    pub(crate) fn used<T: MarkupTyped + ?Sized>() -> Option<fn() -> &'static MarkupType> {
        Some(T::__markup)
    }

    /// Registers the Rust type `H` as one more handle of the registered type `type_`: a
    /// type of another crate whose values are values of `type_` (a wrapper a property
    /// holds the value in), next to the [`handles`](Self::handles) the declaration lists.
    /// The crate that declares `H` also registers the casts between `H` and the handles
    /// of the type ([`ValueTypes::register_cast`]). A handle that is already known keeps
    /// its type.
    #[inline]
    pub fn register_handle<H: 'static>(type_: &'static MarkupType) {
        Self::register_handle_id(type_, TypeId::of::<H>());
    }

    // Synchronization and registry insertion do not depend on the Rust handle
    // representation. The public generic facade supplies only its identity.
    #[cfg(all(ferroui_no_reflection, not(test)))]
    #[inline(always)]
    fn register_handle_id(_type_: &'static MarkupType, _handle: TypeId) {}

    #[cfg(not(all(ferroui_no_reflection, not(test))))]
    #[inline(never)]
    fn register_handle_id(type_: &'static MarkupType, handle: TypeId) {
        let mut registry = registry().write().unwrap_or_else(|e| e.into_inner());
        registry.insert(type_);
        registry.by_handle.entry(handle).or_insert(type_);
    }

    /// Finds a registered type by namespace and name.
    pub fn find(namespace: &str, name: &str) -> Option<&'static MarkupType> {
        #[cfg(all(ferroui_no_reflection, not(test)))]
        {
            let _ = (namespace, name);
            return None;
        }
        #[cfg(not(all(ferroui_no_reflection, not(test))))]
        {
            let candidates: Vec<&'static MarkupType> = {
                let registry = try_registry()?.read().unwrap_or_else(|e| e.into_inner());
                registry.by_name.get(name)?.clone()
            };
            candidates.into_iter().find(|t| t.namespace() == namespace)
        }
    }

    /// Finds the registered type that values of the Rust type `handle` are
    /// values of (any of its [`handles`](Self::handles)).
    pub fn find_by_handle(handle: TypeId) -> Option<&'static MarkupType> {
        #[cfg(all(ferroui_no_reflection, not(test)))]
        {
            let _ = handle;
            return None;
        }
        #[cfg(not(all(ferroui_no_reflection, not(test))))]
        {
            let registry = try_registry()?.read().unwrap_or_else(|e| e.into_inner());
            registry.by_handle.get(&handle).copied()
        }
    }

    /// Finds the registered value type or enumeration whose nullable form
    /// ([`nullable`](Self::nullable)) is the Rust type `handle`.
    pub fn find_by_nullable_handle(handle: TypeId) -> Option<&'static MarkupType> {
        #[cfg(all(ferroui_no_reflection, not(test)))]
        {
            let _ = handle;
            return None;
        }
        #[cfg(not(all(ferroui_no_reflection, not(test))))]
        {
            let registry = try_registry()?.read().unwrap_or_else(|e| e.into_inner());
            registry.by_nullable_handle.get(&handle).copied()
        }
    }

    /// Finds the registered metadata that belongs to the runtime type
    /// `type_` ([`type_info`](Self::type_info)): the metadata of a static
    /// type declared with `ferro_markup_type!(static X { type_info: X, .. })`.
    /// (The metadata of a class is its [`TypeInfo::markup`].)
    pub fn find_by_type_info(type_: &'static TypeInfo) -> Option<&'static MarkupType> {
        if let Some(markup) = type_.markup() {
            return Some(markup);
        }
        #[cfg(all(ferroui_no_reflection, not(test)))]
        {
            return None;
        }
        #[cfg(not(all(ferroui_no_reflection, not(test))))]
        {
            let registry = try_registry()?.read().unwrap_or_else(|e| e.into_inner());
            registry.by_type_info.get(&(type_ as *const TypeInfo as usize)).copied()
        }
    }

    /// Every registered type, in registration order.
    pub fn registered_types() -> Vec<&'static MarkupType> {
        #[cfg(all(ferroui_no_reflection, not(test)))]
        {
            return Vec::new();
        }
        #[cfg(not(all(ferroui_no_reflection, not(test))))]
        {
            match try_registry() {
                Some(registry) => registry.read().unwrap_or_else(|e| e.into_inner()).types.clone(),
                None => Vec::new(),
            }
        }
    }
}

impl fmt::Debug for MarkupType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

/// A Rust type that declares markup metadata with
/// [`ferro_markup_type!`](crate::ferro_markup_type) or
/// [`ferro_markup_enum!`](crate::ferro_markup_enum).
pub trait MarkupTyped {
    /// The markup metadata of the type.
    const MARKUP: &'static MarkupType;

    /// The markup metadata of the type, asked of the crate that declares it.
    ///
    /// The macros that declare metadata implement it as a function of their own crate, out of
    /// line. Code of another crate that needs the metadata of a type it only names (the
    /// registration of a property whose value is of the type) calls it, so the crate that
    /// declares the type has the reference to its static. Naming the static from the other
    /// crate (`T::MARKUP`) left a program without the definition: link-time optimization
    /// across crates dropped the static of `Orientation`, which only the controls name, from
    /// a browser build that trims the tables of types.
    #[doc(hidden)]
    fn __markup() -> &'static MarkupType {
        Self::MARKUP
    }
}

/// The metadata of a type, if it has metadata ([`MarkupProperty::value_markup`]): chosen
/// where the type is named, by the method that a reference to a reference to the probe
/// resolves to. The implementations for a type with metadata (on `&Probe`) take that receiver
/// as it is and are found first; the one of every type (on `Probe`) after one dereference.
#[doc(hidden)]
pub struct __TypeMarkupProbe<T: ?Sized>(std::marker::PhantomData<fn() -> *const T>);

impl<T: ?Sized> __TypeMarkupProbe<T> {
    #[doc(hidden)]
    pub const NEW: Self = Self(std::marker::PhantomData);
}

#[doc(hidden)]
pub trait __TypeMarkup {
    fn __type_markup(&self) -> Option<&'static MarkupType>;
}

impl<T: MarkupTyped> __TypeMarkup for &__TypeMarkupProbe<T> {
    #[inline(always)]
    fn __type_markup(&self) -> Option<&'static MarkupType> {
        Some(T::__markup())
    }
}

impl<T: MarkupTyped> __TypeMarkup for &__TypeMarkupProbe<Option<T>> {
    #[inline(always)]
    fn __type_markup(&self) -> Option<&'static MarkupType> {
        Some(T::__markup())
    }
}

impl<T: ?Sized + MarkupTyped> __TypeMarkup for &__TypeMarkupProbe<std::rc::Rc<T>> {
    #[inline(always)]
    fn __type_markup(&self) -> Option<&'static MarkupType> {
        Some(T::__markup())
    }
}

impl<T: ?Sized + MarkupTyped> __TypeMarkup for &__TypeMarkupProbe<Option<std::rc::Rc<T>>> {
    #[inline(always)]
    fn __type_markup(&self) -> Option<&'static MarkupType> {
        Some(T::__markup())
    }
}

#[doc(hidden)]
pub trait __NoTypeMarkup {
    #[inline(always)]
    fn __type_markup(&self) -> Option<&'static MarkupType> {
        None
    }
}

impl<T: ?Sized> __NoTypeMarkup for __TypeMarkupProbe<T> {}

#[derive(Default)]
struct MarkupRegistry {
    types: Vec<&'static MarkupType>,
    by_name: HashMap<&'static str, Vec<&'static MarkupType>>,
    by_handle: HashMap<TypeId, &'static MarkupType>,
    by_nullable_handle: HashMap<TypeId, &'static MarkupType>,
    by_type_info: HashMap<usize, &'static MarkupType>,
}

impl MarkupRegistry {
    fn insert(&mut self, type_: &'static MarkupType) {
        let known = self.by_name.get(type_.name).is_some_and(|types| types.iter().any(|t| std::ptr::eq(*t, type_)));
        if known {
            return;
        }
        self.types.push(type_);
        self.by_name.entry(type_.name).or_default().push(type_);
        for handle in type_.handles {
            self.by_handle.entry(handle().id()).or_insert(type_);
        }
        if let Some(type_info) = type_.type_info {
            self.by_type_info.entry(type_info() as *const TypeInfo as usize).or_insert(type_);
        }
        if let Some(nullable) = type_.nullable {
            self.by_nullable_handle.entry(nullable().id()).or_insert(type_);
        }
        // The value type is known, so it is used: its registrations with the untyped value
        // conversions are made on every thread (#566).
        if let Some(value_types) = type_.value_types {
            value_types();
        }
        // Trimmed, the metadata of the value types of the properties is not in a table: it
        // is registered with the type, as a binding through a property finds it by handle.
        #[cfg(not(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test)))]
        for property in type_.properties.iter().chain(type_.static_properties) {
            if let Some(value) = (property.value_markup)() {
                self.insert(value);
            }
        }
    }
}

#[cfg(feature = "compiler-metadata")]
fn rust_paths() -> &'static RwLock<HashMap<usize, (&'static MarkupType, &'static str, bool)>> {
    static PATHS: OnceLock<RwLock<HashMap<usize, (&'static MarkupType, &'static str, bool)>>> = OnceLock::new();
    PATHS.get_or_init(Default::default)
}

static REGISTRY: OnceLock<RwLock<MarkupRegistry>> = OnceLock::new();

#[cfg(not(all(ferroui_no_reflection, not(test))))]
#[inline]
fn try_registry() -> Option<&'static RwLock<MarkupRegistry>> {
    REGISTRY.get()
}

fn registry() -> &'static RwLock<MarkupRegistry> {
    REGISTRY.get_or_init(Default::default)
}

/// The names of the attributes the framework understands, for
/// [`MarkupAttribute::name`]. Each is the name of the attribute class of the
/// managed original without its `Attribute` suffix; arguments are the ones
/// of that class.
pub mod attributes {
    /// On a property: its value is content built on demand
    /// (`TemplateResultType` names the type of the built object).
    pub const TEMPLATE_CONTENT: &str = "TemplateContent";
    /// On a property: must be assigned after the named property.
    pub const DEPENDS_ON: &str = "DependsOn";
    /// On a property: a binding assigned in markup is stored as the value
    /// instead of being applied.
    pub const ASSIGN_BINDING: &str = "AssignBinding";
    /// On a type: instances are attached to their parent before their own
    /// properties are set.
    pub const USABLE_DURING_INITIALIZATION: &str = "UsableDuringInitialization";
    /// On a collection type: whitespace between its items is significant.
    pub const WHITESPACE_SIGNIFICANT_COLLECTION: &str = "WhitespaceSignificantCollection";
    /// On a type: whitespace around an element of the type is trimmed.
    pub const TRIM_SURROUNDING_WHITESPACE: &str = "TrimSurroundingWhitespace";
    /// On a type or property: names the converter type used to convert
    /// text.
    pub const TYPE_CONVERTER: &str = "TypeConverter";
    /// On a type: it is the scope of a control template.
    pub const CONTROL_TEMPLATE_SCOPE: &str = "ControlTemplateScope";
    /// On a property: it states the data type of the bindings in scope.
    pub const DATA_TYPE: &str = "DataType";
    /// On a property: the data type of its bindings is inherited from
    /// another property.
    pub const INHERIT_DATA_TYPE_FROM: &str = "InheritDataTypeFrom";
    /// On a property: the data type of its bindings is the item type of a
    /// collection property.
    pub const INHERIT_DATA_TYPE_FROM_ITEMS: &str = "InheritDataTypeFromItems";
    /// On a property: text assigned in markup is a name to resolve in the
    /// name scope.
    pub const RESOLVE_BY_NAME: &str = "ResolveByName";
    /// On a property of an option markup extension: the option it holds.
    pub const MARKUP_EXTENSION_OPTION: &str = "MarkupExtensionOption";
    /// On a property of an option markup extension: the default option.
    pub const MARKUP_EXTENSION_DEFAULT_OPTION: &str = "MarkupExtensionDefaultOption";
    /// On a type or property: how a list is parsed from text (separators,
    /// split options).
    pub const FERRO_LIST: &str = "FerroList";
    /// On a control type: a named part its template must contain.
    pub const TEMPLATE_PART: &str = "TemplatePart";
    /// On a control type: the pseudo-classes it sets.
    pub const PSEUDO_CLASSES: &str = "PseudoClasses";
    /// On any member: it is obsolete (the argument is the message).
    pub const OBSOLETE: &str = "Obsolete";
    /// On any member: it is not stable API.
    pub const UNSTABLE: &str = "Unstable";
    /// On a type: it is private API.
    pub const PRIVATE_API: &str = "PrivateApi";
    /// On a type: implemented only by the framework.
    pub const NOT_CLIENT_IMPLEMENTABLE: &str = "NotClientImplementable";
    /// On a property: the content property (stated with `content:` in the
    /// declaration forms; listed for completeness).
    pub const CONTENT: &str = "Content";
    /// On a constructor parameter or property of a markup extension.
    pub const CONSTRUCTOR_ARGUMENT: &str = "ConstructorArgument";
    /// Data validation attribute: value must not be null or (by default) empty/whitespace.
    pub const REQUIRED: &str = "Required";
    /// Data validation attribute: numeric value must fall within `[minimum, maximum]`.
    pub const RANGE: &str = "Range";
    /// Data validation attribute: string or collection length must be at most `length`.
    pub const MAX_LENGTH: &str = "MaxLength";
    /// Data validation attribute: string or collection length must be at least `length`.
    pub const MIN_LENGTH: &str = "MinLength";
    /// Data validation attribute: string length must fall within `[MinimumLength, maximum_length]`.
    pub const STRING_LENGTH: &str = "StringLength";
    /// Data validation attribute: string must be a valid e-mail address.
    pub const EMAIL_ADDRESS: &str = "EmailAddress";
    /// Data validation attribute: string must be a valid phone number.
    pub const PHONE: &str = "Phone";
    /// Data validation attribute: string must be a valid http, https, or ftp URL.
    pub const URL: &str = "Url";
    /// Data validation attribute: string must be a valid credit card number (Luhn check).
    pub const CREDIT_CARD: &str = "CreditCard";
}
