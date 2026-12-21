//! The bindings of .NET. FerroUI runs the expression: the steps of the path, the mode, the fallback, the delay and the errors. .NET
//! reads and writes the members of its own objects, hears when they change, and calls converters ([`BindingCalls`]).
//!
//! A value is a [`ManagedItem`]: a number, or an object of .NET by its place in the expression of .NET (`managed_object.rs`), which keeps
//! it. FerroUI keeps no object of .NET alive, and nothing is made for a number that changes.

use crate::managed_markup::{item, text_of, value, ManagedItem};
use crate::managed_object::{Form, ManagedObject};
use crate::managed::managed_of;
use crate::slots::{kind_of, take, text_value};
use crate::store::{number_of, own_beside, priority_of};
use ferroui_base::language_binding::default_value;
use ferroui_base::data::converters::IValueConverter;
use ferroui_base::data::core::expression_nodes::{ExpressionNode, ISettableNode, NodeSource, NodeState, SourceNode};
use ferroui_base::data::core::parsers::{BindingExpressionGrammar, Node};
use ferroui_base::data::core::{BindingExpression, BindingExpressionOptions, ObservableSink, UntypedBindingExpression, ValueType};
use ferroui_base::data::{BindingChainError, BindingError, BindingErrorType, BindingBase, BindingExpressionBase, BindingMode, BindingNotification, BindingOperations, BindingPriority, UpdateSourceTrigger};
use ferroui_base::metadata::MarkupValue;
use ferroui_base::reactive::{Disposable, IDisposable, IObservable, IObserver, ObservableError, Subscription};
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::{CultureInfo, Decimal};
use ferroui_base::media::Color;
use ferroui_base::{AnyValue, BoxedValue, CornerRadius, FerroObject, FerroProperty, Point, Rect, Ref, Size, StyledProperty, StyledValue, Thickness, Vector, WeakRef};
use ferroui_capi::{call, object_of, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT};
use std::cell::{OnceCell, Cell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::Duration;

/// A failure of a binding: the exception of .NET by its place, or what FerroUI says. `kind` is 0 for none, 1 for an error of the
/// binding, 2 for one of the validation of data. Texts are UTF-8, and live through the call.
#[repr(C)]
pub struct BindingFailure {
    pub kind: i32,
    pub exception: u64,
    pub exception_serial: u64,
    pub text: *const u8,
    pub text_length: i64,
    pub expression: *const u8,
    pub expression_length: i64,
    pub point: *const u8,
    pub point_length: i64,
}

/// A step of a path: `kind` is 0 for a property, 1 for an attached one of `owner`, 2 for an item by its arguments, which are lines,
/// 3 for the opposite of a truth, 4 for what a stream gives last, 5 for the target, 6 for an element by its name, 7 for an ancestor of the type `owner` and
/// the level `level`, 8 for a value as the type `owner`, 9 for the value itself.
#[repr(C)]
pub struct BindingStepInfo {
    pub kind: i32,
    pub level: i32,
    pub accepts_null: i32,
    pub name: *const u8,
    pub name_length: i64,
    pub owner: *const u8,
    pub owner_length: i64,
}

/// What .NET does for a binding. The first argument is the weak handle of its expression.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BindingCalls {
    /// Reads a step from what is before it, and hears of its changes from now on.
    pub open: unsafe extern "C" fn(*mut c_void, i32, *const ManagedItem, *mut ManagedItem, *mut BindingFailure),
    /// Hears of a step no more.
    pub close: unsafe extern "C" fn(*mut c_void, i32),
    /// Writes the value of the target to a step: whether it could.
    pub write: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    /// Whether an object of .NET stands for a truth: 1 or 0, and -1 for none.
    pub truth: unsafe extern "C" fn(*mut c_void, *const ManagedItem) -> i32,
    /// Gives a target that has its values in .NET the one of the source, which .NET converts, or tells the error of one in the store.
    pub publish: unsafe extern "C" fn(*mut c_void, *const ManagedItem, *const BindingFailure),
    /// Writes a value as the property of the target has it in the store: 0 for none, 1 to leave it as it is, 2 for a value, 3 for the
    /// one made last for the source. The first number is
    /// 1 for a value of the source, which the converter gets, and 0 for one of the binding itself.
    pub shape: unsafe extern "C" fn(*mut c_void, i32, *const ManagedItem, *mut c_void, *mut BindingFailure) -> i32,
    /// Makes the expression of a binding, which is an object of .NET, for the property (by its number) of an object of .NET.
    pub instance: unsafe extern "C" fn(*const Form, *mut c_void, i32, *mut BindingInstance) -> u8,
    /// Has a converter of .NET convert a value, or convert it back, to the type with the number of .NET: 18 for a text, 15 for a decimal
    /// or none, 1 for an object. What it gives is a value or a text (18), which lives until the next call.
    pub convert: unsafe extern "C" fn(*const Form, i32, *const ManagedItem, i32, *mut ManagedItem, *mut BindingFailure),
}

/// An expression for the store: it, and the object of .NET it goes with, which the target keeps.
#[repr(C)]
pub struct BindingInstance {
    pub binding: *const Binding,
    pub keeper: Form,
}

/// The expression of .NET: null once it is released, as another gets its handle.
#[derive(Clone)]
struct Owner(Rc<Cell<*mut c_void>>);

impl Owner {
    fn get(&self) -> Option<*mut c_void> {
        Some(self.0.get()).filter(|expression| !expression.is_null())
    }
}

static CALLS: AtomicPtr<BindingCalls> = AtomicPtr::new(std::ptr::null_mut());

fn calls() -> &'static BindingCalls {
    // SAFETY: the table is leaked, and no binding is made before it is there.
    unsafe { CALLS.load(Ordering::Acquire).as_ref() }.expect("the functions of .NET are given before a binding is made")
}

impl BindingFailure {
    fn none() -> Self {
        let none = std::ptr::null();
        Self { kind: 0, exception: 0, exception_serial: 0, text: none, text_length: 0, expression: none, expression_length: 0, point: none, point_length: 0 }
    }

    /// The error .NET told.
    fn error(&self) -> Option<BindingError> {
        // SAFETY: the text lives until .NET is called again.
        let text = unsafe { text_of(self.text, self.text_length) }.unwrap_or_default();
        (self.kind != 0).then(|| BindingError::new(ManagedError { exception: ManagedObject::new(Form { number: self.exception, serial: self.exception_serial }), text }))
    }
}

/// An exception of .NET.
#[derive(Debug)]
struct ManagedError {
    exception: ManagedObject,
    text: String,
}

impl std::fmt::Display for ManagedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for ManagedError {}

// ---- paths ----------------------------------------------------------------------------------------------------------

struct Step {
    kind: i32,
    level: i32,
    accepts_null: bool,
    name: String,
    owner: String,
    /// How the step is written, once somebody binds to the path.
    text: OnceCell<Rc<str>>,
}

const NOT: i32 = 3;
const FIRST_SOURCE: i32 = 5;
const LAST_SOURCE: i32 = 7;
const CAST: i32 = 8;
const ITSELF: i32 = 9;

/// The step that is closed when the store drops an expression.
const ENDED: i32 = -1;

impl Step {
    fn new(kind: i32, name: String) -> Self {
        Self { kind, level: 0, accepts_null: false, name, owner: String::new(), text: OnceCell::new() }
    }

    fn of(node: Node) -> Self {
        let owner = |namespace: String, name: String| if namespace.is_empty() { name } else { format!("{namespace}:{name}") };
        match node {
            Node::EmptyExpression => Self::new(ITSELF, String::new()),
            Node::PropertyName { accepts_null, property_name } => Self { accepts_null, ..Self::new(0, property_name) },
            Node::AttachedPropertyName { accepts_null, namespace, type_name, property_name } => {
                Self { accepts_null, owner: owner(namespace, type_name), ..Self::new(1, property_name) }
            }
            Node::Indexer { arguments } => Self::new(2, arguments.join("\n")),
            Node::Not => Self::new(NOT, String::new()),
            Node::Stream => Self::new(4, String::new()),
            Node::SelfNode => Self::new(FIRST_SOURCE, String::new()),
            Node::Name { name } => Self::new(6, name),
            Node::Ancestor { namespace, type_name, level } => {
                Self { level, owner: owner(namespace.unwrap_or_default(), type_name.unwrap_or_default()), ..Self::new(LAST_SOURCE, String::new()) }
            }
            Node::TypeCast { namespace, type_name } => Self { owner: owner(namespace, type_name), ..Self::new(CAST, String::new()) },
        }
    }

    /// Adds how the step is written to the text of a path.
    fn write(&self, text: &mut String) {
        let dot = if text.is_empty() || text.ends_with('!') { "" } else { "." };
        match self.kind {
            0 => *text += &format!("{dot}{}", self.name),
            1 => *text += &format!("{dot}({}.{})", self.owner, self.name),
            2 => *text += &format!("[{}]", self.name.replace('\n', ",")),
            4 => text.push('^'),
            5 => *text += "$self",
            6 => *text += &format!("#{}", self.name),
            7 => *text += &format!("$parent[{},{}]", self.owner, self.level),
            8 => *text = format!("({}){text}", self.owner),
            _ => {}
        }
    }
}

/// The path of a binding, which its expressions share.
pub struct BindingPath(RefCell<Vec<Step>>);

/// Gives FerroUI what .NET does for a binding. Once, before the first binding.
///
/// # Safety
/// `calls` is a table of functions that stay callable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_calls(calls: *const BindingCalls) {
    // SAFETY: the caller's.
    CALLS.store(Box::leak(Box::new(unsafe { *calls })), Ordering::Release);
}

thread_local! {
    static MESSAGE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Reads the path of a binding: a path, which lives as long as the program, or null with the column of the error and its text in `failure`.
///
/// # Safety
/// `text` has `length` bytes, and `failure` takes an error.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_path(text: *const u8, length: i64, failure: *mut BindingFailure) -> *const BindingPath {
    // SAFETY: the caller's.
    let text = unsafe { text_of(text, length) }.unwrap_or_default();
    match BindingExpressionGrammar::parse(&text) {
        Ok((nodes, _)) => Box::leak(Box::new(BindingPath(RefCell::new(nodes.into_iter().map(Step::of).collect())))),
        Err(error) => MESSAGE.with(|message| {
            *message.borrow_mut() = error.message().to_string();
            let message = message.borrow();
            // SAFETY: the caller's; the text lives until the next error of the thread.
            unsafe { *failure = BindingFailure { kind: error.column(), text: message.as_ptr(), text_length: message.len() as i64, ..BindingFailure::none() } };
            std::ptr::null()
        }),
    }
}

/// Frees a path of [`ferro_avalonia_binding_path_new`], which no binding is made from any more: a binding keeps none of it. Any thread.
///
/// # Safety
/// `path` is a path, which is not used again.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_path_free(path: *mut BindingPath) {
    // SAFETY: the caller's; the path came from a box.
    drop(unsafe { Box::from_raw(path) });
}

/// Makes a path without steps, for one a compiler built. [`ferro_avalonia_binding_path_free`] frees it.
#[no_mangle]
pub extern "C" fn ferro_avalonia_binding_path_new() -> *mut BindingPath {
    Box::into_raw(Box::new(BindingPath(RefCell::default())))
}

/// Adds a step to a path: its kind, how it is written, and whether it takes null for null.
///
/// # Safety
/// `path` is a path, and `name` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_path_add(path: *const BindingPath, kind: i32, name: *const u8, length: i64, accepts_null: bool) {
    // SAFETY: the caller's.
    let (path, name) = unsafe { (&*path, text_of(name, length).unwrap_or_default()) };
    path.0.borrow_mut().push(Step { accepts_null, ..Step::new(kind, name) });
}

/// Step `index` of a path, or false when it has no more. The texts live as long as the path.
///
/// # Safety
/// `path` is a path, and `info` takes the step.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_path_step(path: *const BindingPath, index: i32, info: *mut BindingStepInfo) -> bool {
    // SAFETY: the caller's.
    let steps = unsafe { &*path }.0.borrow();
    let Some(step) = usize::try_from(index).ok().and_then(|index| steps.get(index)) else { return false };
    let found = BindingStepInfo {
        kind: step.kind,
        level: step.level,
        accepts_null: i32::from(step.accepts_null),
        name: step.name.as_ptr(),
        name_length: step.name.len() as i64,
        owner: step.owner.as_ptr(),
        owner_length: step.owner.len() as i64,
    };
    // SAFETY: the caller's.
    unsafe { *info = found };
    true
}

// ---- nodes ----------------------------------------------------------------------------------------------------------

/// Where a path begins: .NET gives it the source, which can change.
struct Root {
    state: NodeState,
    /// `None` until .NET knows a source.
    first: RefCell<Option<MarkupValue>>,
    is_data_context: bool,
    owner: Owner,
    /// The expression of .NET, when the store has this one: both go together.
    keeper: RefCell<Option<ManagedObject>>,
}

impl Drop for Root {
    fn drop(&mut self) {
        if let (Some(_), Some(owner)) = (self.keeper.get_mut(), self.owner.get()) {
            // SAFETY: .NET gave the function, and the expression is not released.
            unsafe { (calls().close)(owner, ENDED) };
        }
    }
}

/// What an expression starts with; the root has the source itself.
#[derive(PartialEq)]
struct Started;

impl ExpressionNode for Root {
    fn state(&self) -> &NodeState {
        &self.state
    }
    fn on_source_changed(&self, source: Option<&BoxedValue>, error: Option<&BindingError>) {
        let is_start = source.is_some_and(|source| source.is::<Started>());
        let first = if is_start { self.first.borrow().clone() } else { Some(source.cloned()) };
        if let Some(value) = first {
            self.state.set_value(value, error);
        }
    }
    fn is_data_context_node(&self) -> bool {
        self.is_data_context
    }
    fn as_source_node(&self) -> Option<&dyn SourceNode> {
        Some(self)
    }
}

impl SourceNode for Root {}

/// A step .NET reads.
struct Member {
    state: NodeState,
    owner: Owner,
    step: i32,
    text: Rc<str>,
    accepts_null: bool,
    is_cast: bool,
}

impl Member {
    /// Takes what .NET read.
    fn take(&self, read: &ManagedItem, failure: &BindingFailure) {
        let read = value(*read);
        match (failure.kind, failure.error()) {
            (1, Some(error)) => self.state.set_error(&error.to_string()),
            (2, Some(error)) if !BindingOperations::is_unset(read.as_ref()) => self.state.set_value(read, Some(&error)),
            (2, Some(error)) => self.state.set_data_validation_error(error),
            _ => self.state.set_value(read, None),
        }
    }
}

impl ExpressionNode for Member {
    fn state(&self) -> &NodeState {
        &self.state
    }
    fn build_string(&self, builder: &mut String) {
        if !builder.is_empty() && !builder.ends_with('!') && !self.text.starts_with(['[', '^']) {
            builder.push('.');
        }
        builder.push_str(&self.text);
    }
    fn on_source_changed(&self, source: Option<&BoxedValue>, _: Option<&BindingError>) {
        if source.is_none() && self.is_cast {
            // Null is of every type.
            self.state.set_value(None, None);
            return;
        }
        if source.is_none() && self.accepts_null {
            self.state.short_circuit_null();
            return;
        }
        if !self.state.validate_non_null_source(source) {
            return;
        }
        let Some(owner) = self.owner.get() else { return };
        let (mut read, mut failure) = (ManagedItem::default(), BindingFailure::none());
        // SAFETY: .NET gave the function, and its expression is not released.
        unsafe { (calls().open)(owner, self.step, &item(&source.cloned()), &mut read, &mut failure) };
        self.take(&read, &failure);
    }
    fn unsubscribe(&self, _: &BoxedValue) {
        if let Some(owner) = self.owner.get() {
            // SAFETY: as above.
            unsafe { (calls().close)(owner, self.step) };
        }
    }
    fn as_settable(&self) -> Option<&dyn ISettableNode> {
        Some(self)
    }
}

impl ISettableNode for Member {
    fn value_type(&self) -> Option<ValueType> {
        self.state.source().map(|_| ValueType::object())
    }
    fn write_value_to_source(&self, value: Option<&BoxedValue>, _: &[Rc<dyn ExpressionNode>]) -> Result<bool, BindingError> {
        debug_assert!(value.is_some_and(|value| value.is::<OfTarget>()), "a step takes the value of the target");
        let Some(owner) = self.owner.get() else { return Ok(false) };
        // SAFETY: as above.
        Ok(unsafe { (calls().write)(owner, self.step) } != 0)
    }
}

/// The opposite of a truth.
struct Opposite {
    state: NodeState,
    owner: Owner,
}

impl Opposite {
    fn of(&self, value: Option<&BoxedValue>) -> Option<bool> {
        let given = item(&value.cloned());
        match given.kind {
            0 => Some(true),
            13 | 14 => Some(f64::from_bits(given.bits as u64) == 0.0),
            3..=12 => Some(given.bits == 0),
            _ => {
                // SAFETY: .NET gave the function, and its expression is not released.
                let truth = unsafe { (calls().truth)(self.owner.get()?, &given) };
                (truth >= 0).then_some(truth == 0)
            }
        }
    }
}

impl ExpressionNode for Opposite {
    fn state(&self) -> &NodeState {
        &self.state
    }
    fn build_string_with_nodes(&self, builder: &mut String, nodes: &[Rc<dyn ExpressionNode>]) {
        builder.push('!');
        if let Some(before) = self.state.index().checked_sub(1) {
            nodes[before].build_string_with_nodes(builder, nodes);
        }
    }
    fn on_source_changed(&self, source: Option<&BoxedValue>, error: Option<&BindingError>) {
        match self.of(source) {
            Some(opposite) => self.state.set_value(Some(Rc::new(opposite)), error),
            None => self.state.set_error("Unable to convert the value to bool."),
        }
    }
    fn as_settable(&self) -> Option<&dyn ISettableNode> {
        Some(self)
    }
}

impl ISettableNode for Opposite {
    fn value_type(&self) -> Option<ValueType> {
        Some(ValueType::object())
    }
    fn write_value_to_source(&self, value: Option<&BoxedValue>, nodes: &[Rc<dyn ExpressionNode>]) -> Result<bool, BindingError> {
        // .NET turns the value of the target for each of these.
        match self.state.index().checked_sub(1).and_then(|before| nodes[before].as_settable()) {
            Some(before) => before.write_value_to_source(value, nodes),
            None => Ok(false),
        }
    }
}

// ---- expressions ----------------------------------------------------------------------------------------------------

/// The value the target has, for a step that writes it.
#[derive(PartialEq)]
struct OfTarget;

/// A value with the error there was, if there was one.
fn given(value: MarkupValue, failure: &BindingFailure) -> Result<MarkupValue, BindingError> {
    Ok(match failure.error() {
        Some(error) => Some(Rc::new(BindingNotification::with_error_and_fallback(error, BindingErrorType::Error, value))),
        None => value,
    })
}

/// Makes a value what the property has in the store. .NET does it, but for a number that is one already.
struct Shape {
    owner: Owner,
    property: &'static FerroProperty,
    /// Whether nothing but the type of a value matters.
    is_plain: bool,
    /// What .NET made last: the same object of .NET is the same value, so that the store sees no change.
    last: RefCell<MarkupValue>,
}

impl Shape {
    /// A value FerroUI refuses for the property is its default, as one .NET refuses is.
    fn allowed(&self, value: BoxedValue) -> BoxedValue {
        let given: &dyn AnyValue = &*value;
        if self.property.is_valid_value(given.as_any()) { value } else { default_value(self.property, self.property.owner_type()) }
    }

    fn of(&self, from: Option<&BoxedValue>, is_of_source: bool) -> Result<MarkupValue, BindingError> {
        if let Some(value) = from.filter(|value| self.is_plain && (***value).type_id() == self.property.property_type() && !value.is::<ManagedObject>()) {
            return Ok(Some(self.allowed(value.clone())));
        }
        // A text .NET has made what the property takes already.
        if let Some(value) = from.filter(|value| is_of_source && value.downcast_ref::<ManagedObject>().is_some_and(|object| object.beside().is_some())) {
            let before = self.last.replace(Some(value.clone()));
            drop(before);
            return Ok(Some(value.clone()));
        }
        let Some(owner) = self.owner.get() else { return Ok(Some(BindingOperations::do_nothing())) };
        let (mut room, mut failure) = ([0u64; 4], BindingFailure::none());
        let at = room.as_mut_ptr().cast::<c_void>();
        // SAFETY: .NET gave the function, its expression is not released, and the room takes a value of every kind.
        let state = unsafe { (calls().shape)(owner, i32::from(is_of_source), &item(&from.cloned()), at, &mut failure) };
        let made = match state {
            // SAFETY: .NET wrote a value of the kind of the property.
            2 => Some(unsafe { take(self.property, kind_of(self.property), at) }.map_or_else(FerroProperty::unset_value, |value| self.allowed(value))),
            3 => self.last.borrow().clone(),
            1 => Some(BindingOperations::do_nothing()),
            _ => Some(FerroProperty::unset_value()),
        };
        if state == 2 && is_of_source {
            let before = self.last.replace(made.clone());
            drop(before);
        }
        given(made, &failure)
    }
}

impl IValueConverter for Shape {
    fn convert(&self, value: Option<&BoxedValue>, _: ValueType, _: Option<&BoxedValue>, _: &CultureInfo) -> Result<MarkupValue, BindingError> {
        self.of(value, true)
    }
    fn convert_back(&self, _: Option<&BoxedValue>, _: ValueType, _: Option<&BoxedValue>, _: &CultureInfo) -> Result<MarkupValue, BindingError> {
        Ok(Some(Rc::new(OfTarget)))
    }
}

/// A converter of .NET, which a control of FerroUI calls.
struct ManagedConverter(ManagedObject);

impl ManagedConverter {
    fn ask(&self, value: Option<&BoxedValue>, to: ValueType, is_back: bool) -> Result<MarkupValue, BindingError> {
        let (mut made, mut failure) = (ManagedItem::default(), BindingFailure::none());
        let to = if to == ValueType::of::<String>() {
            18
        } else if to == ValueType::of::<Option<Decimal>>() {
            15
        } else {
            1
        };
        // SAFETY: .NET gave the function; the value and its text live through the call.
        unsafe { (calls().convert)(&self.0.form(), i32::from(is_back), &item(&value.cloned()), to, &mut made, &mut failure) };
        if let Some(error) = failure.error() {
            return Err(error);
        }
        // SAFETY: the text lives until .NET is called again.
        Ok(if made.kind == 18 { unsafe { text_of(made.bits as *const u8, made.length) }.map(|text| Rc::new(text) as BoxedValue) } else { crate::managed_markup::value(made) })
    }
}

impl IValueConverter for ManagedConverter {
    fn convert(&self, value: Option<&BoxedValue>, to: ValueType, _: Option<&BoxedValue>, _: &CultureInfo) -> Result<MarkupValue, BindingError> {
        self.ask(value, to, false)
    }
    fn convert_back(&self, value: Option<&BoxedValue>, to: ValueType, _: Option<&BoxedValue>, _: &CultureInfo) -> Result<MarkupValue, BindingError> {
        self.ask(value, to, true)
    }
}

/// Gives a property of FerroUI a converter of .NET. UI thread only.
///
/// # Safety
/// `converter` is the place of an object of .NET, which is this side's from now on.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_converter(object: FerroHandle, property: i64, converter: *const Form) -> FerroStatus {
    // SAFETY: the caller's.
    let converter = Rc::new(ManagedConverter(ManagedObject::new(unsafe { converter.read() }))) as Rc<dyn IValueConverter>;
    crate::values::give(object, property, Some(converter))
}

/// Gives .NET the values of an expression.
struct Target(Owner);

impl IObserver<MarkupValue> for Target {
    fn on_next(&self, published: MarkupValue) {
        let Some(notification) = published.as_ref().and_then(|value| value.downcast_ref::<BindingNotification>()) else {
            publish(&self.0, &item(&published), None);
            return;
        };
        let given = if notification.has_value() { notification.value() } else { Some(FerroProperty::unset_value()) };
        publish(&self.0, &item(&given), notification.error().map(|error| (error, notification.error_type())).as_ref());
    }
}

/// Gives .NET a value, or with the kind 202 none, and the error there is.
fn publish(owner: &Owner, given: &ManagedItem, error: Option<&(BindingError, BindingErrorType)>) {
    let mut failure = BindingFailure::none();
    let (mut text, mut expression, mut point) = (String::new(), String::new(), String::new());
    // It keeps the exception of .NET through the call.
    if let Some((error, kind)) = error {
        failure.kind = if *kind == BindingErrorType::DataValidationError { 2 } else { 1 };
        text = error.to_string();
        if let Some(chain) = error.inner().downcast_ref::<BindingChainError>() {
            text = chain.reason().unwrap_or_default().to_string();
            expression = chain.expression().unwrap_or_default().to_string();
            point = chain.expression_error_point().unwrap_or_default().to_string();
        } else if let Some(thrown) = error.inner().downcast_ref::<ManagedError>() {
            let form = thrown.exception.form();
            (failure.exception, failure.exception_serial) = (form.number, form.serial);
        }
    }
    (failure.text, failure.text_length) = (text.as_ptr(), text.len() as i64);
    (failure.expression, failure.expression_length) = (expression.as_ptr(), expression.len() as i64);
    (failure.point, failure.point_length) = (point.as_ptr(), point.len() as i64);
    if let Some(owner) = owner.get() {
        // SAFETY: .NET gave the function, and its expression is not released; the texts live through the call.
        unsafe { (calls().publish)(owner, given, &failure) };
    }
}

/// An expression .NET has: one that publishes its values to .NET, or one the store has.
pub struct Binding {
    expression: Weak<BindingExpression>,
    /// The expression, while it publishes or until the store takes it.
    own: RefCell<Option<Rc<BindingExpression>>>,
    members: Vec<Option<Weak<Member>>>,
    root: Weak<Root>,
    /// What gives .NET the values; none for one in the store.
    subject: Option<Rc<ObservableSink>>,
    owner: Owner,
    /// Whether .NET wants to know after each change that there is no error: the validation of data says so.
    validates: bool,
    /// Whether .NET knows of an error.
    has_error: Cell<bool>,
    running: RefCell<Option<Rc<dyn IDisposable>>>,
    /// The element whose data is the source.
    data: RefCell<Option<Subscription>>,
    delay: Duration,
    timer: RefCell<Option<(Rc<DispatcherTimer>, Subscription)>>,
    /// The property of FerroUI beside that of the target.
    beside: Option<&'static FerroProperty>,
}

/// Makes an expression over a path, for the one of .NET with the weak handle `target`. `mode` is the `BindingMode`, `trigger` the
/// `UpdateSourceTrigger`; `flags` are 1 for the validation of data, 2 for values of the store only .NET makes, 4 for a source that is a data context.
/// With a property the expression is for the store, which gives the property its values; without, it publishes them to .NET.
///
/// # Safety
/// `path` is a path, `property` null or the address of a property, and `fallback` a value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_new(target: *mut c_void, path: *const BindingPath, mode: i32, trigger: i32, flags: i32, delay: i32, property: *const FerroProperty, fallback: *const ManagedItem) -> *const Binding {
    let owner = Owner(Rc::new(Cell::new(target)));
    let root = Rc::new(Root { state: NodeState::new(), first: RefCell::new(None), is_data_context: flags & 4 != 0, owner: owner.clone(), keeper: RefCell::new(None) });
    let mut nodes: Vec<Rc<dyn ExpressionNode>> = vec![root.clone()];
    let mut members = Vec::new();
    // SAFETY: the caller's; a property lives as long as the program.
    let (steps, property, fallback) = unsafe { ((*path).0.borrow(), property.as_ref(), value(*fallback)) };
    for (index, step) in steps.iter().enumerate() {
        // .NET finds the source, and a truth is turned after the path.
        let is_member = step.kind != NOT && step.kind != ITSELF && !(FIRST_SOURCE..=LAST_SOURCE).contains(&step.kind);
        let member = is_member.then(|| {
            let text = step.text.get_or_init(|| {
                let mut text = String::new();
                step.write(&mut text);
                text.into()
            });
            Rc::new(Member { state: NodeState::new(), owner: owner.clone(), step: index as i32, text: text.clone(), accepts_null: step.accepts_null, is_cast: step.kind == CAST })
        });
        members.push(member.as_ref().map(Rc::downgrade));
        nodes.extend(member.map(|member| member as Rc<dyn ExpressionNode>));
    }
    nodes.extend(steps.iter().filter(|step| step.kind == NOT).map(|_| Rc::new(Opposite { state: NodeState::new(), owner: owner.clone() }) as Rc<dyn ExpressionNode>));
    let shape = property.map(|property| Shape { owner: owner.clone(), property, is_plain: flags & 2 == 0, last: RefCell::default() });
    let fallback = match &shape {
        // In the store it has the form of the property, as each value.
        Some(shape) if !BindingOperations::is_unset(fallback.as_ref()) => shape.of(fallback.as_ref(), false).unwrap_or_else(|_| Some(FerroProperty::unset_value())),
        _ => fallback,
    };
    let converter = shape.map(|shape| Rc::new(shape) as Rc<dyn IValueConverter>);
    let expression = BindingExpression::new(
        Some(Rc::new(Started)),
        nodes,
        BindingExpressionOptions {
            fallback_value: fallback,
            converter,
            // .NET hears of what it publishes; the store has its own way to tell it.
            enable_data_validation: flags & 1 != 0 && property.is_none(),
            mode: match mode {
                2 => BindingMode::TwoWay,
                3 => BindingMode::OneTime,
                4 => BindingMode::OneWayToSource,
                _ => BindingMode::OneWay,
            },
            delay: if property.is_some() { delay } else { 0 },
            update_source_trigger: match trigger {
                2 if property.is_some() => UpdateSourceTrigger::LostFocus,
                3 if property.is_some() => UpdateSourceTrigger::Explicit,
                _ => UpdateSourceTrigger::PropertyChanged,
            },
            target_property: property,
            ..BindingExpressionOptions::default()
        },
    );
    let subject = property.is_none().then(|| expression.to_observable(None));
    Rc::into_raw(Rc::new(Binding {
        expression: Rc::downgrade(&expression),
        own: RefCell::new(Some(expression)),
        members,
        root: Rc::downgrade(&root),
        subject,
        owner,
        validates: flags & 1 != 0,
        has_error: Cell::new(false),
        running: RefCell::new(None),
        data: RefCell::new(None),
        delay: Duration::from_millis(u64::try_from(delay).unwrap_or_default()),
        timer: RefCell::new(None),
        beside: property.and_then(own_beside),
    }))
}

impl Binding {
    /// Starts with a source, or goes on with another one.
    fn give(&self, source: MarkupValue) {
        let (Some(root), Some(expression)) = (self.root.upgrade(), self.expression.upgrade()) else { return };
        *root.first.borrow_mut() = Some(source.clone());
        if UntypedBindingExpression::base(&*expression).is_running() {
            let root: Rc<dyn ExpressionNode> = root;
            root.set_source(NodeSource::Value(source), None);
            self.tell_error();
        } else if let Some(subject) = &self.subject {
            let running = subject.subscribe(Rc::new(Target(self.owner.clone())));
            *self.running.borrow_mut() = Some(running);
        }
    }

    /// Tells .NET the error of an expression in the store after it changed, or that there is none.
    fn tell_error(&self) {
        let Some(expression) = self.expression.upgrade().filter(|_| self.subject.is_none()) else { return };
        let base = UntypedBindingExpression::base(&*expression);
        if !base.is_running() {
            return;
        }
        // Without data there is nothing to miss yet.
        if !self.validates && self.root.upgrade().is_some_and(|root| root.is_data_context && matches!(&*root.first.borrow(), Some(None))) {
            return;
        }
        let error = base.error().map(|error| (error.exception, error.error_type));
        if self.has_error.replace(error.is_some()) || error.is_some() || self.validates {
            publish(&self.owner, &ManagedItem { kind: 202, ..Default::default() }, error.as_ref());
        }
    }

    fn write(&self) -> bool {
        self.expression.upgrade().is_some_and(|expression| expression.write_value_to_source(Some(Rc::new(OfTarget))))
    }
}

/// The expression behind a pointer, kept for the time of a call: what it calls may release it.
///
/// # Safety
/// `binding` is an expression that is not released.
unsafe fn held(binding: *const Binding) -> Rc<Binding> {
    // SAFETY: the caller's; the pointer came from `Rc::into_raw`.
    unsafe {
        Rc::increment_strong_count(binding);
        Rc::from_raw(binding)
    }
}

/// Starts an expression with its source, or gives a running one another source.
///
/// # Safety
/// `binding` is an expression, and `source` a value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_source(binding: *const Binding, source: *const ManagedItem) {
    // SAFETY: the caller's.
    let (binding, source) = unsafe { (held(binding), value(*source)) };
    binding.data.borrow_mut().take();
    binding.give(source);
}

/// Makes the data of an object the source of an expression: the value of `property`, whenever it changes. With `of_parent` it is the data
/// the object would have without its own.
///
/// # Safety
/// `binding` is an expression, and `property` the address of a property.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_data(binding: *const Binding, object: FerroHandle, property: *const FerroProperty, of_parent: bool) {
    // SAFETY: the caller's; a property lives as long as the program.
    let (binding, property) = unsafe { (held(binding), &*property) };
    let object = object_of(object);
    let object = if of_parent { object.and_then(|object| object.inheritance_parent()) } else { object };
    let read = move |object: &FerroObject| Some(object.get_value_untyped(property)).filter(|data| data.downcast_ref::<ManagedObject>().is_none_or(|data| data.form().number != 0));
    let weak = Rc::downgrade(&binding);
    let hears = object.as_ref().map(|object| {
        object.property_changed_for(property.id(), move |change| {
            if let Some(binding) = weak.upgrade() {
                binding.give(read(change.sender()));
            }
        })
    });
    *binding.data.borrow_mut() = hears;
    binding.give(object.and_then(|object| read(&object)));
}

/// Tells an expression that a step has another value, or failed.
///
/// # Safety
/// `binding` is an expression, `read` a value and `failure` an error or none.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_changed(binding: *const Binding, step: i32, read: *const ManagedItem, failure: *const BindingFailure) {
    // SAFETY: the caller's.
    let (binding, read, failure) = unsafe { (held(binding), &*read, &*failure) };
    if let Some(member) = usize::try_from(step).ok().and_then(|step| binding.members.get(step)?.as_ref()?.upgrade()) {
        member.take(read, failure);
        binding.tell_error();
    }
}

/// Tells an expression that its last step has a text, which the target takes as it is: `form` is the string as the object .NET keeps for the
/// target, and the units are what the property of FerroUI beside the one of the target gets of it.
///
/// # Safety
/// `binding` is an expression of the store, and `text` the address of `units` units of UTF-16.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_text(binding: *const Binding, step: i32, form: *const Form, text: *const u16, units: i32) {
    // SAFETY: the caller's.
    let (binding, object) = unsafe { (held(binding), ManagedObject::new(form.read())) };
    // SAFETY: as above.
    let units = if units > 0 { unsafe { std::slice::from_raw_parts(text, units as usize) } } else { &[] };
    if let Some(native) = binding.beside.and_then(|own| text_value(own, units)) {
        object.set_beside(native);
    }
    if let Some(member) = usize::try_from(step).ok().and_then(|step| binding.members.get(step)?.as_ref()?.upgrade()) {
        member.state.set_value(Some(Rc::new(object)), None);
        binding.tell_error();
    }
}

/// Writes the value of the target to the source, at once or after the delay of the binding. Whether it was written.
///
/// # Safety
/// `binding` is an expression.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_write(binding: *const Binding, at_once: bool) -> bool {
    // SAFETY: the caller's.
    let binding = unsafe { held(binding) };
    if at_once || binding.delay.is_zero() {
        if let Some((timer, _)) = &*binding.timer.borrow() {
            timer.stop();
        }
        return binding.write();
    }
    if let Some((timer, _)) = &*binding.timer.borrow() {
        timer.stop();
        timer.start();
        return false;
    }
    let timer = DispatcherTimer::with_interval(binding.delay, DispatcherPriority::DEFAULT, &Dispatcher::current_dispatcher());
    let weak = Rc::downgrade(&binding);
    let tick = timer.tick(move |_| {
        if let Some(binding) = weak.upgrade() {
            if let Some((timer, _)) = &*binding.timer.borrow() {
                timer.stop();
            }
            binding.write();
        }
    });
    timer.start();
    *binding.timer.borrow_mut() = Some((timer, tick));
    false
}

/// Reads the source again and gives the target its value.
///
/// # Safety
/// `binding` is an expression.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_update(binding: *const Binding) {
    // SAFETY: the caller's.
    let binding = unsafe { held(binding) };
    if let Some(expression) = binding.expression.upgrade() {
        UntypedBindingExpression::update_target_core(&*expression);
        binding.tell_error();
    }
}

/// Stops an expression and releases it. UI thread only.
///
/// # Safety
/// `binding` is an expression, which is not used again.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_release(binding: *const Binding) {
    // SAFETY: the caller's; the pointer came from `Rc::into_raw`.
    let binding = unsafe { Rc::from_raw(binding) };
    binding.data.borrow_mut().take();
    if let Some((timer, _)) = binding.timer.borrow_mut().take() {
        timer.stop();
    }
    let running = binding.running.borrow_mut().take();
    if let Some(running) = running {
        running.dispose();
    }
    // The store may have the expression still: it ends there, and asks nobody from now on.
    binding.owner.0.set(std::ptr::null_mut());
    if let Some(expression) = binding.expression.upgrade().filter(|_| binding.subject.is_none()) {
        call(|| expression.dispose());
    }
}

// ---- bindings for the store ------------------------------------------------------------------------------------------

/// An expression that is made already, as a binding.
struct Made(RefCell<Option<Rc<BindingExpression>>>);

impl BindingBase for Made {
    fn create_instance(&self, _: &FerroObject, _: Option<&'static FerroProperty>, _: Option<&Ref<FerroObject>>) -> Rc<dyn BindingExpressionBase> {
        self.0.borrow_mut().take().expect("an expression is attached once")
    }
}

/// Gives the store of an object an expression made for one of its properties. `keeper` is the expression of .NET, which goes with it.
///
/// # Safety
/// `binding` is an expression made with a property, and `keeper` a form.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_attach(binding: *const Binding, target: FerroHandle, priority: i32, keeper: *const Form) -> FerroStatus {
    // SAFETY: the caller's.
    let (binding, keeper) = unsafe { (held(binding), ManagedObject::new(*keeper)) };
    let (Some(target), Some(priority)) = (object_of(target), priority_of(priority)) else { return FERRO_INVALID_ARGUMENT };
    let (own, root) = (binding.own.borrow_mut().take(), binding.root.upgrade());
    let (Some(expression), Some(root)) = (own, root) else { return FERRO_INVALID_ARGUMENT };
    let Some(property) = UntypedBindingExpression::base(&*expression).target_property() else { return FERRO_INVALID_ARGUMENT };
    *root.keeper.borrow_mut() = Some(keeper);
    call(|| {
        target.bind_binding_with_priority(property, &Made(RefCell::new(Some(expression))), priority, None);
        binding.tell_error();
    })
}

/// A binding of .NET as one of FerroUI: for the setters of styles, and wherever FerroUI makes an expression for each of its objects.
/// The holder of the object of .NET (a setter) keeps it.
pub struct ManagedBinding(pub ManagedObject);

/// The expression .NET makes of a binding for a property of an object; `None` for an object or a property it does not know.
fn expression_of(binding: &ManagedObject, target: &FerroObject, property: Option<&'static FerroProperty>) -> Option<Rc<BindingExpression>> {
    let mut made = BindingInstance { binding: std::ptr::null(), keeper: Form::default() };
    let number = property.map_or(0, number_of);
    // SAFETY: .NET gave the function and the object, and the rest lives through the call.
    let is_made = number != 0 && managed_of(target).is_some_and(|(data, _)| unsafe { (calls().instance)(&binding.form(), data, number, &mut made) } != 0);
    if !is_made {
        return None;
    }
    // SAFETY: .NET gave back what `ferro_avalonia_binding_new` made.
    let binding = unsafe { held(made.binding) };
    let (expression, root) = (binding.own.borrow_mut().take()?, binding.root.upgrade()?);
    *root.keeper.borrow_mut() = Some(ManagedObject::new(made.keeper));
    Some(expression)
}

/// The values a binding of .NET gives a property of an object, as a key frame takes them.
pub(crate) struct BoundValues {
    pub(crate) binding: ManagedObject,
    pub(crate) target: WeakRef<FerroObject>,
    pub(crate) property: &'static FerroProperty,
}

/// Gives on what is a value.
struct OnlyValues(Rc<dyn IObserver<BoxedValue>>);

impl IObserver<Option<BoxedValue>> for OnlyValues {
    fn on_next(&self, value: Option<BoxedValue>) {
        if let Some(value) = value.filter(|value| !BindingOperations::is_unset(Some(value)) && !BindingOperations::is_do_nothing(Some(value))) {
            self.0.on_next(value);
        }
    }

    fn on_error(&self, error: ObservableError) {
        self.0.on_error(error);
    }

    fn on_completed(&self) {
        self.0.on_completed();
    }
}

impl IObservable<BoxedValue> for BoundValues {
    fn subscribe(&self, observer: Rc<dyn IObserver<BoxedValue>>) -> Rc<dyn IDisposable> {
        let expression = self.target.upgrade().and_then(|target| expression_of(&self.binding, &target, Some(self.property)));
        expression.map_or_else(Disposable::empty, |expression| expression.to_observable(None).subscribe(Rc::new(OnlyValues(observer))))
    }
}

impl BindingBase for ManagedBinding {
    fn create_instance(&self, target: &FerroObject, property: Option<&'static FerroProperty>, _: Option<&Ref<FerroObject>>) -> Rc<dyn BindingExpressionBase> {
        if let Some(expression) = expression_of(&self.0, target, property) {
            return expression;
        }
        // For an object or a property .NET does not know there is nothing to give.
        let owner = Owner(Rc::new(Cell::new(std::ptr::null_mut())));
        let root = Root { state: NodeState::new(), first: RefCell::new(None), is_data_context: false, owner, keeper: RefCell::new(None) };
        BindingExpression::new(Some(Rc::new(Started)), vec![Rc::new(root)], BindingExpressionOptions { target_property: property, ..Default::default() })
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

// ---- from one object of FerroUI to another --------------------------------------------------------------------------

/// The binding of a property to one of another object. Both values are in the store: no update enters .NET for it, and
/// nothing is made for one.
pub struct Link {
    lease: Rc<dyn IDisposable>,
    /// The way back of a binding in both directions.
    _back: Option<Subscription>,
}

/// The values of the source, and whether the target is being given one. Only this property of the source is heard, so that .NET
/// goes on writing the others without a call.
struct Given<T: StyledValue> {
    source: WeakRef<FerroObject>,
    from: &'static StyledProperty<T>,
    is_busy: Rc<Cell<bool>>,
}

impl<T: StyledValue> IObservable<T> for Given<T> {
    fn subscribe(&self, observer: Rc<dyn IObserver<T>>) -> Rc<dyn IDisposable> {
        let Some(source) = self.source.upgrade() else { return Disposable::empty() };
        let (from, is_busy) = (self.from, self.is_busy.clone());
        let give = move |source: &FerroObject| {
            let outer = is_busy.replace(true);
            observer.on_next(source.get_value(from));
            is_busy.set(outer);
        };
        give(&source);
        source.property_changed_for(from.as_property().id(), move |change| give(change.sender())).detach()
    }
}

/// Links two properties with values of `T`: `None` when one has others.
fn link<T: StyledValue>(
    source: &FerroObject,
    from: &'static FerroProperty,
    target: &FerroObject,
    to: &'static FerroProperty,
    priority: BindingPriority,
    is_two_way: bool,
) -> Option<Link> {
    let (from, styled) = (from.as_styled::<T>()?, to.as_styled::<T>()?);
    let is_busy = Rc::new(Cell::new(false));
    let lease = target.bind(styled, Rc::new(Given { source: source.to_weak(), from, is_busy: is_busy.clone() }), priority);
    let source = source.to_weak();
    let back = is_two_way.then(|| {
        target.property_changed_for(to.id(), move |change| {
            // What the source gave is not given back to it.
            if is_busy.get() || !change.is_effective_value_change() {
                return;
            }
            if let Some(source) = source.upgrade() {
                source.set_current_value(from, change.sender().get_value(styled));
            }
        })
    });
    Some(Link { lease, _back: back })
}

/// Binds the property `to` of `target` to `from` of `source`, when both have numbers, truths or plain structs of the same type; null
/// otherwise. UI thread only.
///
/// # Safety
/// The handles are those of objects, and the addresses those of properties.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_link(source: FerroHandle, from: *const FerroProperty, target: FerroHandle, to: *const FerroProperty, priority: i32, is_two_way: bool) -> *const Link {
    let (Some(source), Some(target), Some(priority)) = (object_of(source), object_of(target), priority_of(priority)) else {
        return std::ptr::null();
    };
    // SAFETY: the caller's; a property lives as long as the program.
    let (from, to): (&'static FerroProperty, &'static FerroProperty) = unsafe { (&*from, &*to) };
    macro_rules! first {
        ($($type:ty),*) => { None$(.or_else(|| link::<$type>(&source, from, &target, to, priority, is_two_way)))* };
    }
    let mut made = None;
    call(|| made = first!(f64, bool, i32, Thickness, CornerRadius, Rect, Point, Size, Vector, Color, Decimal, Option<Decimal>));
    made.map_or(std::ptr::null(), |link| Box::into_raw(Box::new(link)).cast_const())
}

/// Ends a link. UI thread only.
///
/// # Safety
/// `link` is a link, which is not used again.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_unlink(link: *mut Link) {
    // SAFETY: the caller's; the pointer came from a box.
    let link = unsafe { Box::from_raw(link) };
    call(|| link.lease.dispose());
}
