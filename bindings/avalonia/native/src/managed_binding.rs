//! The bindings of .NET. FerroUI runs the expression: the steps of the path, the mode, the fallback, the delay and the errors. .NET
//! reads and writes the members of its own objects, hears when they change, and calls converters ([`BindingCalls`]).
//!
//! A value is a [`ManagedItem`]: a number, or an object of .NET by its place in the expression of .NET (`managed_object.rs`), which keeps
//! it. FerroUI keeps no object of .NET alive, and nothing is made for a number that changes.

use crate::managed_markup::{item, text_of, value, ManagedItem};
use crate::managed_object::{Form, ManagedObject};
use crate::store::priority_of;
use ferroui_base::data::converters::IValueConverter;
use ferroui_base::data::core::expression_nodes::{ExpressionNode, ISettableNode, NodeSource, NodeState, SourceNode};
use ferroui_base::data::core::parsers::{BindingExpressionGrammar, Node};
use ferroui_base::data::core::{BindingExpression, BindingExpressionOptions, ObservableSink, UntypedBindingExpression, ValueType};
use ferroui_base::data::{BindingChainError, BindingError, BindingErrorType, BindingMode, BindingNotification, BindingOperations, BindingPriority};
use ferroui_base::metadata::MarkupValue;
use ferroui_base::reactive::{IDisposable, IObservable, IObserver, Subscription};
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::CultureInfo;
use ferroui_base::media::Color;
use ferroui_base::{BoxedValue, CornerRadius, FerroObject, FerroObjectExtensions, FerroProperty, Point, Rect, Size, StyledValue, Thickness, Vector};
use ferroui_capi::{call, object_of, FerroHandle};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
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
    /// Writes a step: whether it could.
    pub write: unsafe extern "C" fn(*mut c_void, i32, *const ManagedItem) -> i32,
    /// Makes a value what the target takes, or (1) what the source takes.
    pub convert: unsafe extern "C" fn(*mut c_void, i32, *const ManagedItem, *mut ManagedItem, *mut BindingFailure),
    /// Gives the target a value.
    pub publish: unsafe extern "C" fn(*mut c_void, *const ManagedItem, *const BindingFailure),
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
}

const NOT: i32 = 3;
const FIRST_SOURCE: i32 = 5;
const LAST_SOURCE: i32 = 7;
const CAST: i32 = 8;
const ITSELF: i32 = 9;

impl Step {
    fn new(kind: i32, name: String) -> Self {
        Self { kind, level: 0, accepts_null: false, name, owner: String::new() }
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
    first: RefCell<MarkupValue>,
    is_data_context: bool,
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
        self.state.set_value(if is_start { self.first.borrow().clone() } else { source.cloned() }, error);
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
    expression: *mut c_void,
    step: i32,
    text: String,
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
        let (mut read, mut failure) = (ManagedItem::default(), BindingFailure::none());
        // SAFETY: the expression of .NET lives while it has this one.
        unsafe { (calls().open)(self.expression, self.step, &item(&source.cloned()), &mut read, &mut failure) };
        self.take(&read, &failure);
    }
    fn unsubscribe(&self, _: &BoxedValue) {
        // SAFETY: as above.
        unsafe { (calls().close)(self.expression, self.step) };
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
        // SAFETY: as above.
        Ok(unsafe { (calls().write)(self.expression, self.step, &item(&value.cloned())) } != 0)
    }
}

/// The opposite of a truth.
struct Opposite {
    state: NodeState,
    expression: *mut c_void,
}

impl Opposite {
    fn of(&self, value: Option<&BoxedValue>) -> Option<bool> {
        let given = item(&value.cloned());
        match given.kind {
            0 => Some(true),
            13 | 14 => Some(f64::from_bits(given.bits as u64) == 0.0),
            3..=12 => Some(given.bits == 0),
            _ => {
                let (mut truth, mut failure) = (ManagedItem::default(), BindingFailure::none());
                // SAFETY: the expression of .NET lives while it has this one.
                unsafe { (calls().convert)(self.expression, 2, &given, &mut truth, &mut failure) };
                (truth.kind == 3).then_some(truth.bits == 0)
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
        let before = self.state.index().checked_sub(1).and_then(|before| nodes[before].as_settable());
        match (before, self.of(value)) {
            (Some(before), Some(opposite)) => before.write_value_to_source(Some(&(Rc::new(opposite) as BoxedValue)), nodes),
            _ => Ok(false),
        }
    }
}

// ---- expressions ----------------------------------------------------------------------------------------------------

/// The converter of .NET, its format, and its value for null: in one call.
struct Conversion(*mut c_void);

impl Conversion {
    fn call(&self, back: i32, from: Option<&BoxedValue>) -> Result<MarkupValue, BindingError> {
        let (mut made, mut failure) = (ManagedItem::default(), BindingFailure::none());
        // SAFETY: the expression of .NET lives while it has this one.
        unsafe { (calls().convert)(self.0, back, &item(&from.cloned()), &mut made, &mut failure) };
        let value = value(made);
        match failure.error() {
            Some(error) => Ok(Some(Rc::new(BindingNotification::with_error_and_fallback(error, BindingErrorType::Error, value)))),
            None => Ok(value),
        }
    }
}

impl IValueConverter for Conversion {
    fn convert(&self, value: Option<&BoxedValue>, _: ValueType, _: Option<&BoxedValue>, _: &CultureInfo) -> Result<MarkupValue, BindingError> {
        self.call(0, value)
    }
    fn convert_back(&self, value: Option<&BoxedValue>, _: ValueType, _: Option<&BoxedValue>, _: &CultureInfo) -> Result<MarkupValue, BindingError> {
        self.call(1, value)
    }
}

/// Gives .NET the values of an expression.
struct Target(*mut c_void);

impl IObserver<MarkupValue> for Target {
    fn on_next(&self, published: MarkupValue) {
        let mut failure = BindingFailure::none();
        let (mut text, mut expression, mut point) = (String::new(), String::new(), String::new());
        let mut given = published.clone();
        if let Some(notification) = published.as_ref().and_then(|value| value.downcast_ref::<BindingNotification>()) {
            given = if notification.has_value() { notification.value() } else { Some(FerroProperty::unset_value()) };
            if let Some(error) = notification.error() {
                failure.kind = if notification.error_type() == BindingErrorType::DataValidationError { 2 } else { 1 };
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
        }
        (failure.text, failure.text_length) = (text.as_ptr(), text.len() as i64);
        (failure.expression, failure.expression_length) = (expression.as_ptr(), expression.len() as i64);
        (failure.point, failure.point_length) = (point.as_ptr(), point.len() as i64);
        // SAFETY: the expression of .NET lives while it has this one; the texts live through the call.
        unsafe { (calls().publish)(self.0, &item(&given), &failure) };
    }
}

/// An expression .NET has.
pub struct Binding {
    expression: Rc<BindingExpression>,
    members: Vec<Option<Rc<Member>>>,
    root: Rc<Root>,
    subject: Rc<ObservableSink>,
    target: *mut c_void,
    running: RefCell<Option<Rc<dyn IDisposable>>>,
    delay: Duration,
    timer: RefCell<Option<(Rc<DispatcherTimer>, Subscription)>>,
    awaiting: RefCell<MarkupValue>,
}

/// Makes an expression over a path, for the one of .NET with the weak handle `target`. `mode` is the `BindingMode`; `flags` are 1 for the
/// validation of data, 2 for values .NET converts, 4 for a source that is a data context; `fallback` is kept by .NET.
///
/// # Safety
/// `path` is a path, and `fallback` a value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_new(target: *mut c_void, path: *const BindingPath, mode: i32, flags: i32, delay: i32, fallback: *const ManagedItem) -> *const Binding {
    let root = Rc::new(Root { state: NodeState::new(), first: RefCell::new(None), is_data_context: flags & 4 != 0 });
    let mut nodes: Vec<Rc<dyn ExpressionNode>> = vec![root.clone()];
    let mut members = Vec::new();
    // SAFETY: the caller's.
    let steps = unsafe { &*path }.0.borrow();
    for (index, step) in steps.iter().enumerate() {
        // .NET finds the source, and a truth is turned after the path.
        let is_member = step.kind != NOT && step.kind != ITSELF && !(FIRST_SOURCE..=LAST_SOURCE).contains(&step.kind);
        members.push(is_member.then(|| {
            let mut text = String::new();
            step.write(&mut text);
            Rc::new(Member { state: NodeState::new(), expression: target, step: index as i32, text, accepts_null: step.accepts_null, is_cast: step.kind == CAST })
        }));
        nodes.extend(members[index].clone().map(|member| member as Rc<dyn ExpressionNode>));
    }
    nodes.extend(steps.iter().filter(|step| step.kind == NOT).map(|_| Rc::new(Opposite { state: NodeState::new(), expression: target }) as Rc<dyn ExpressionNode>));
    let expression = BindingExpression::new(
        Some(Rc::new(Started)),
        nodes,
        BindingExpressionOptions {
            // SAFETY: the caller's.
            fallback_value: value(unsafe { *fallback }),
            converter: (flags & 2 != 0).then(|| Rc::new(Conversion(target)) as Rc<dyn IValueConverter>),
            enable_data_validation: flags & 1 != 0,
            mode: match mode {
                2 => BindingMode::TwoWay,
                3 => BindingMode::OneTime,
                4 => BindingMode::OneWayToSource,
                _ => BindingMode::OneWay,
            },
            ..BindingExpressionOptions::default()
        },
    );
    let subject = expression.to_observable(None);
    Rc::into_raw(Rc::new(Binding {
        expression,
        members,
        root,
        subject,
        target,
        running: RefCell::new(None),
        delay: Duration::from_millis(u64::try_from(delay).unwrap_or_default()),
        timer: RefCell::new(None),
        awaiting: RefCell::default(),
    }))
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
    if binding.running.borrow().is_some() {
        let root: Rc<dyn ExpressionNode> = binding.root.clone();
        root.set_source(NodeSource::Value(source), None);
        return;
    }
    *binding.root.first.borrow_mut() = source;
    let running = binding.subject.subscribe(Rc::new(Target(binding.target)));
    *binding.running.borrow_mut() = Some(running);
}

/// Tells an expression that a step has another value, or failed.
///
/// # Safety
/// `binding` is an expression, `read` a value and `failure` an error or none.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_changed(binding: *const Binding, step: i32, read: *const ManagedItem, failure: *const BindingFailure) {
    // SAFETY: the caller's.
    let (binding, read, failure) = unsafe { (held(binding), &*read, &*failure) };
    if let Some(Some(member)) = usize::try_from(step).ok().and_then(|step| binding.members.get(step)) {
        member.take(read, failure);
    }
}

/// Writes the value of the target to the source, at once or after the delay of the binding. Whether it was written.
///
/// # Safety
/// `binding` is an expression, and `given` a value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_write(binding: *const Binding, given: *const ManagedItem, at_once: bool) -> bool {
    // SAFETY: the caller's.
    let (binding, given) = unsafe { (held(binding), value(*given)) };
    if at_once || binding.delay.is_zero() {
        if let Some((timer, _)) = &*binding.timer.borrow() {
            timer.stop();
        }
        return binding.expression.write_value_to_source(given);
    }
    *binding.awaiting.borrow_mut() = given;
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
            let awaiting = binding.awaiting.borrow_mut().take();
            binding.expression.write_value_to_source(awaiting);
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
    UntypedBindingExpression::update_target_core(&*binding.expression);
}

/// Stops an expression and releases it. UI thread only.
///
/// # Safety
/// `binding` is an expression, which is not used again.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_release(binding: *const Binding) {
    // SAFETY: the caller's; the pointer came from `Rc::into_raw`.
    let binding = unsafe { Rc::from_raw(binding) };
    if let Some((timer, _)) = binding.timer.borrow_mut().take() {
        timer.stop();
    }
    let running = binding.running.borrow_mut().take();
    if let Some(running) = running {
        running.dispose();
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

/// The values of the source, and whether the target is being given one.
struct Given<T> {
    values: Rc<dyn IObservable<T>>,
    is_busy: Rc<Cell<bool>>,
}

struct Giving<T> {
    to: Rc<dyn IObserver<T>>,
    is_busy: Rc<Cell<bool>>,
}

impl<T: 'static> IObservable<T> for Given<T> {
    fn subscribe(&self, observer: Rc<dyn IObserver<T>>) -> Rc<dyn IDisposable> {
        self.values.subscribe(Rc::new(Giving { to: observer, is_busy: self.is_busy.clone() }))
    }
}

impl<T: 'static> IObserver<T> for Giving<T> {
    fn on_next(&self, value: T) {
        let outer = self.is_busy.replace(true);
        self.to.on_next(value);
        self.is_busy.set(outer);
    }
    fn on_completed(&self) {
        self.to.on_completed();
    }
    fn on_error(&self, error: Rc<dyn std::error::Error>) {
        self.to.on_error(error);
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
    let lease = target.bind(styled, Rc::new(Given { values: source.get_observable(from), is_busy: is_busy.clone() }), priority);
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
    call(|| made = first!(f64, bool, i32, Thickness, CornerRadius, Rect, Point, Size, Vector, Color));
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
