//! XAML at run time for .NET. FerroUI parses a document, resolves it and builds its objects; .NET answers what only it
//! knows: its types and their members, and the calls of them. What it answers with is one table of functions
//! ([`MarkupCalls`]), given once.
//!
//! A type or a member is a number .NET gave it, an object a `GCHandle`, a text a slice of UTF-8, and a number a number: no
//! value of FerroUI is an object of .NET because it crosses the boundary.

use crate::managed_object::{Form, ManagedObject};
use crate::markup_nodes::ManagedBackEnd;
use crate::markup_types::{ferro_markup, net_name, ManagedType, ManagedTypes};
use ferroui_base::metadata::{IServiceProvider, MarkupInvokeError, MarkupValue};
use ferroui_base::data::BindingOperations;
use ferroui_base::{BoxedValue, FerroProperty, UnsetValueType};
use ferroui_capi::{FerroStatus, FERRO_ERROR, FERRO_INVALID_ARGUMENT, FERRO_NOT_FOUND, FERRO_OK};
use ferroui_markup_xaml::{RuntimeXamlDiagnostic, RuntimeXamlDiagnosticSeverity, RuntimeXamlLoaderConfiguration};
use ferroui_markup_xaml_loader::runtime::foreign::{ForeignBackEnd, ForeignDocument, ForeignGroup, ForeignTypes};
use ferroui_markup_xaml_loader::runtime::type_system::{RuntimeTypeSystem, RuntimeTypeValue};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, AtomicPtr, AtomicUsize, Ordering};
use std::sync::Mutex;
use xamlx::exceptions::{XamlError, XamlResult};
use xamlx::type_system::{IXamlType, IXamlTypeSystem, XamlPseudoType};

/// A value: `kind` is the `TypeCode` of .NET for a number, with the value in `bits`, and for a text, with its address in
/// `bits`; 1 is an object, 100 a type, 101 a member of the enumeration `type_id`, 102 a member of a type. In a binding 103 is an object
/// by its place (`managed_object.rs`), 200 no value and 201 that nothing is to be done.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ManagedItem {
    pub kind: i32,
    pub type_id: i32,
    pub bits: i64,
    pub length: i64,
}

/// A document to load. Texts are UTF-8.
#[repr(C)]
pub struct MarkupDocument {
    pub text: *const u8,
    pub text_length: i64,
    pub name: *const u8,
    pub name_length: i64,
    pub base_uri: *const u8,
    pub base_uri_length: i64,
    pub root_type: i32,
}

/// What a load failed with, or a diagnostic of it. The texts live until the next load of the thread.
#[repr(C)]
pub struct MarkupProblem {
    pub text: *const u8,
    pub text_length: i64,
    pub id: *const u8,
    pub id_length: i64,
    pub document: *const u8,
    pub document_length: i64,
    pub severity: i32,
    pub line: i32,
    pub position: i32,
}

/// What .NET answers while a document is loaded.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MarkupCalls {
    pub find_type: unsafe extern "C" fn(*const u8, i32, i32) -> i32,
    pub describe: unsafe extern "C" fn(i32, i32, *mut i32) -> *const u8,
    pub instantiate: unsafe extern "C" fn(i32, i32, *const i32, i32) -> i32,
    pub type_of: unsafe extern "C" fn(*mut c_void) -> i32,
    pub is_assignable: unsafe extern "C" fn(i32, i32) -> i32,
    pub invoke: unsafe extern "C" fn(i32, *const ManagedItem, i32, *mut ManagedItem) -> FerroStatus,
    pub make: unsafe extern "C" fn(i32, *const ManagedItem, i32, *mut ManagedItem) -> FerroStatus,
    pub release: unsafe extern "C" fn(*mut c_void),
    pub diagnose: unsafe extern "C" fn(*mut c_void, *const MarkupProblem) -> i32,
}

// What `describe` tells of a number.
pub(crate) const SHELL: i32 = 0;
pub(crate) const MEMBERS: i32 = 1;
pub(crate) const METHOD: i32 = 2;
pub(crate) const ASSEMBLIES: i32 = 3;

// What `instantiate` makes of a number.
pub(crate) const GENERIC_TYPE: i32 = 0;
pub(crate) const GENERIC_METHOD: i32 = 1;
pub(crate) const ARRAY_TYPE: i32 = 2;

/// What `make` makes: the things the code of the markup compiler of .NET makes for itself.
#[derive(Clone, Copy)]
pub(crate) enum Make {
    /// The services of a place in a document: the ones around it, the root, the inner root, the target, its property, the base
    /// address, the namespaces, and the parents, the innermost last.
    Services,
    /// The namespaces of a document, from a line for each: the prefix, the namespace and the assembly, by tabs.
    Namespaces,
    /// The name scope of services.
    NameScope,
    /// The root object of services.
    Root,
    /// Content that is built later: the number of its builder, the services of its place, the type of its result.
    Deferred,
    /// A delegate: its type, the object, the method.
    Delegate,
    /// An array: the type of its items, the items.
    Array,
    /// The description of a property: its name, the getter, the setter, its type, and the arguments of an indexer.
    Property,
    /// The factory of the accessors of an item, by its number.
    ItemAccessors,
    /// A method as a step of a path: the path, the method, whether it takes null.
    PathMethod,
    /// A method as a command as a step of a path: the path, the name, the method, the one that tells whether it can run, the
    /// names of the properties that depends on, by lines.
    PathCommand,
    /// Whether a document can be loaded, by its address.
    CanLoad,
    /// The value a type has by itself.
    Default,
    /// The same object, with a handle of its own.
    Same,
}

static HOST: AtomicPtr<MarkupCalls> = AtomicPtr::new(std::ptr::null_mut());

fn host() -> &'static MarkupCalls {
    // SAFETY: the table is leaked, and no document is loaded before it is there.
    unsafe { HOST.load(Ordering::Acquire).as_ref() }.expect("the functions of .NET are given before a document is loaded")
}

/// An object of .NET while a document is loaded: a strong handle, which is freed with the value. What outlives a load holds none
/// of an object of the application, or that object would never be collected: only descriptions of types and members are kept.
pub struct MarkupObject(Cell<*mut c_void>);

impl PartialEq for MarkupObject {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Drop for MarkupObject {
    fn drop(&mut self) {
        if !self.0.get().is_null() {
            // SAFETY: the handle is this value's.
            unsafe { (host().release)(self.0.get()) };
        }
    }
}

/// A member of an enumeration of .NET.
#[derive(PartialEq, Clone, Copy)]
pub struct ManagedEnum {
    pub type_id: i32,
    pub value: i64,
}

/// A member of a type, as an argument of [`make`].
#[derive(PartialEq, Clone, Copy)]
pub struct ManagedMember(pub i32);

/// Services of .NET.
pub struct ManagedServices(pub MarkupValue);

impl IServiceProvider for ManagedServices {
    fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        (service_type == TypeId::of::<ManagedServices>()).then(|| Rc::new(ManagedServices(self.0.clone())) as Rc<dyn Any>)
    }
}

pub(crate) fn find_type(name: &str, assembly: i32) -> i32 {
    // SAFETY: the name lives through the call.
    unsafe { (host().find_type)(name.as_ptr(), name.len() as i32, assembly) }
}

pub(crate) fn describe(id: i32, part: i32) -> Vec<u8> {
    let mut length = 0;
    // SAFETY: .NET keeps the bytes until it is asked again.
    unsafe {
        let bytes = (host().describe)(id, part, &mut length);
        std::slice::from_raw_parts(bytes, usize::try_from(length).unwrap_or_default()).to_vec()
    }
}

pub(crate) fn instantiate(id: i32, kind: i32, arguments: &[i32]) -> i32 {
    // SAFETY: the numbers live through the call.
    unsafe { (host().instantiate)(id, kind, arguments.as_ptr(), arguments.len() as i32) }
}

pub(crate) fn is_assignable(to: i32, from: i32) -> bool {
    // SAFETY: numbers.
    unsafe { (host().is_assignable)(to, from) != 0 }
}

pub(crate) fn item(value: &MarkupValue) -> ManagedItem {
    let Some(value) = value else { return ManagedItem::default() };
    let number = |kind, bits| ManagedItem { kind, bits, ..Default::default() };
    macro_rules! numbers {
        ($($kind:literal $type_:ty)*) => {
            $(if let Some(value) = value.downcast_ref::<$type_>() { return number($kind, *value as i64); })*
        };
    }
    if let Some(object) = value.downcast_ref::<MarkupObject>() {
        return number(1, object.0.get() as i64);
    }
    if let Some(object) = value.downcast_ref::<ManagedObject>() {
        let form = object.form();
        return ManagedItem { kind: 103, type_id: 0, bits: form.number as i64, length: form.serial as i64 };
    }
    if let Some(text) = value.downcast_ref::<String>() {
        return ManagedItem { kind: 18, type_id: 0, bits: text.as_ptr() as i64, length: text.len() as i64 };
    }
    if let Some(value) = value.downcast_ref::<f64>() {
        return number(14, value.to_bits() as i64);
    }
    if let Some(value) = value.downcast_ref::<f32>() {
        return number(13, f64::from(*value).to_bits() as i64);
    }
    if let Some(value) = value.downcast_ref::<ManagedEnum>() {
        return ManagedItem { kind: 101, type_id: value.type_id, bits: value.value, length: 0 };
    }
    if let Some(member) = value.downcast_ref::<ManagedMember>() {
        return ManagedItem { kind: 102, type_id: member.0, ..Default::default() };
    }
    if let Some(type_) = value.downcast_ref::<RuntimeTypeValue>() {
        return ManagedItem { kind: 100, type_id: ManagedType::of(&**type_.type_()).map_or(0, |type_| type_.id), ..Default::default() };
    }
    if value.is::<UnsetValueType>() {
        return number(200, 0);
    }
    if BindingOperations::is_do_nothing(Some(value)) {
        return number(201, 0);
    }
    numbers!(3 bool 4 char 5 i8 6 u8 7 i16 8 u16 9 i32 10 u32 11 i64 12 u64);
    ManagedItem::default()
}

pub(crate) fn value(item: ManagedItem) -> MarkupValue {
    let value: BoxedValue = match item.kind {
        1 => Rc::new(MarkupObject(Cell::new(item.bits as *mut c_void))),
        3 => Rc::new(item.bits != 0),
        4 => Rc::new(u32::try_from(item.bits).ok().and_then(char::from_u32).unwrap_or_default()),
        5 => Rc::new(item.bits as i8),
        6 => Rc::new(item.bits as u8),
        7 => Rc::new(item.bits as i16),
        8 => Rc::new(item.bits as u16),
        9 => Rc::new(item.bits as i32),
        10 => Rc::new(item.bits as u32),
        11 => Rc::new(item.bits),
        12 => Rc::new(item.bits as u64),
        13 => Rc::new(f64::from_bits(item.bits as u64) as f32),
        14 => Rc::new(f64::from_bits(item.bits as u64)),
        101 => Rc::new(ManagedEnum { type_id: item.type_id, value: item.bits }),
        103 => Rc::new(ManagedObject::new(Form { number: item.bits as u64, serial: item.length as u64 })),
        200 => FerroProperty::unset_value(),
        201 => BindingOperations::do_nothing(),
        _ => return None,
    };
    Some(value)
}

type Function = unsafe extern "C" fn(i32, *const ManagedItem, i32, *mut ManagedItem) -> FerroStatus;

/// Calls .NET with values. A failure is an exception, which .NET keeps and throws again when the load is over.
fn ask(function: Function, what: i32, arguments: &[MarkupValue]) -> Result<MarkupValue, MarkupInvokeError> {
    let mut few = [ManagedItem::default(); 8];
    let many: Vec<ManagedItem>;
    let items = if arguments.len() <= few.len() {
        for (slot, argument) in few.iter_mut().zip(arguments) {
            *slot = item(argument);
        }
        &few[..arguments.len()]
    } else {
        many = arguments.iter().map(item).collect();
        &many[..]
    };
    let mut result = ManagedItem::default();
    // SAFETY: the values, and the texts in them, live through the call; an object in the result is this side's.
    let status = unsafe { function(what, items.as_ptr(), items.len() as i32, &mut result) };
    if status < 0 {
        return Err(MarkupInvokeError::Failed("a member of .NET threw".to_string()));
    }
    Ok(value(result))
}

/// Calls a member of .NET: the instance, if it has one, and the arguments.
pub(crate) fn call(member: i32, arguments: &[MarkupValue]) -> Result<MarkupValue, MarkupInvokeError> {
    ask(host().invoke, member, arguments)
}

pub(crate) fn make(what: Make, arguments: &[MarkupValue]) -> XamlResult<MarkupValue> {
    ask(host().make, what as i32, arguments)
        .map_err(|error| XamlError::load_exception(error.to_string(), None).with_derived_type_name(THROWN))
}

/// The kind of an error that is an exception .NET keeps.
pub(crate) const THROWN: &str = "TargetInvocationException";

// ---- the types ------------------------------------------------------------------------------------------------------

struct Types(Rc<ManagedTypes>);

impl ForeignTypes for Types {
    fn type_of(&self, value: &BoxedValue) -> Rc<dyn IXamlType> {
        if let Some(object) = value.downcast_ref::<MarkupObject>() {
            // SAFETY: the handle lives as long as the value.
            return self.0.get(unsafe { (host().type_of)(object.0.get()) });
        }
        let item = item(&Some(value.clone()));
        let name = match item.kind {
            101 => return self.0.get(item.type_id),
            100 => "System.Type",
            3 => "System.Boolean",
            4 => "System.Char",
            5 => "System.SByte",
            6 => "System.Byte",
            7 => "System.Int16",
            8 => "System.UInt16",
            9 => "System.Int32",
            10 => "System.UInt32",
            11 => "System.Int64",
            12 => "System.UInt64",
            13 => "System.Single",
            14 => "System.Double",
            18 => "System.String",
            _ => "System.Object",
        };
        IXamlTypeSystem::find_type(&*self.0, name).unwrap_or_else(XamlPseudoType::unknown)
    }
}

/// Builds the content of a place: with the services it is given.
pub(crate) type Build = Rc<dyn Fn(Option<Rc<dyn IServiceProvider>>) -> XamlResult<MarkupValue>>;

enum Kept {
    Group(Rc<ForeignGroup>),
    Content(Build),
}

/// What a thread has of the types of .NET and of what it loaded. It is never freed: a thread that ends calls .NET no more.
struct Markup {
    types: Rc<ManagedTypes>,
    values: Rc<RuntimeTypeSystem>,
    back_end: Rc<dyn ForeignBackEnd>,
    kept: RefCell<HashMap<i64, Kept>>,
    problems: RefCell<Vec<Problem>>,
}

#[derive(Default)]
struct Problem {
    text: String,
    id: String,
    document: String,
    severity: i32,
    line: i32,
    position: i32,
}

impl Problem {
    fn view(&self) -> MarkupProblem {
        MarkupProblem {
            text: self.text.as_ptr(),
            text_length: self.text.len() as i64,
            id: self.id.as_ptr(),
            id_length: self.id.len() as i64,
            document: self.document.as_ptr(),
            document_length: self.document.len() as i64,
            severity: self.severity,
            line: self.line,
            position: self.position,
        }
    }
}

thread_local! {
    static MARKUP: Cell<Option<&'static Markup>> = const { Cell::new(None) };
}

fn markup() -> &'static Markup {
    MARKUP.with(|slot| {
        slot.get().unwrap_or_else(|| {
            let types = ManagedTypes::new();
            let made: &'static Markup = Box::leak(Box::new(Markup {
                values: RuntimeTypeSystem::of_foreign(Rc::new(Types(types.clone()))),
                types,
                back_end: Rc::new(ManagedBackEnd),
                kept: RefCell::default(),
                problems: RefCell::default(),
            }));
            slot.set(Some(made));
            made
        })
    })
}

static NEXT: AtomicI64 = AtomicI64::new(1);
static FREED_COUNT: AtomicUsize = AtomicUsize::new(0);
static FREED: Mutex<Vec<i64>> = Mutex::new(Vec::new());

fn keep(kept: Kept) -> i64 {
    let markup = markup();
    // What the collector of .NET found unused meanwhile, on a thread of its own.
    if FREED_COUNT.load(Ordering::Relaxed) > 0 {
        let mut dropped = Vec::new();
        if let Ok(mut freed) = FREED.lock() {
            let mut known = markup.kept.borrow_mut();
            freed.retain(|id| known.remove(id).map(|kept| dropped.push(kept)).is_none());
            FREED_COUNT.store(freed.len(), Ordering::Relaxed);
        }
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    markup.kept.borrow_mut().insert(id, kept);
    id
}

/// Keeps the builder of content until .NET releases its number.
pub(crate) fn keep_content(build: Build) -> i64 {
    keep(Kept::Content(build))
}

/// The errors a load ended with, in the names of .NET. An exception of .NET has no text.
fn fail(error: &XamlError) -> FerroStatus {
    fn add(error: &XamlError, problems: &mut Vec<Problem>) {
        if let XamlError::Aggregate(errors) = error {
            errors.iter().for_each(|error| add(error, problems));
            return;
        }
        let is_thrown = error.is_derived_type(THROWN);
        // The exception of .NET adds the place itself.
        let (line, position) = (error.line_number().unwrap_or_default(), error.line_position().unwrap_or_default());
        let message = error.message();
        let message = message.strip_suffix(&format!(" Line {line}, position {position}.")).unwrap_or(&message);
        problems.push(Problem {
            text: if is_thrown { String::new() } else { net_name(message) },
            id: error.derived_type_name().unwrap_or(error.type_name()).to_string(),
            document: error.document().unwrap_or_default().to_string(),
            severity: 2,
            line: error.line_number().unwrap_or_default(),
            position: error.line_position().unwrap_or_default(),
        });
    }
    let mut problems = markup().problems.borrow_mut();
    problems.clear();
    add(error, &mut problems);
    FERRO_ERROR
}

/// # Safety
/// `text` has `length` bytes, or is null.
pub(crate) unsafe fn text_of(text: *const u8, length: i64) -> Option<String> {
    let length = usize::try_from(length).ok()?;
    // SAFETY: the caller's.
    (!text.is_null()).then(|| String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text, length) }).into_owned())
}

/// Gives FerroUI what .NET answers while a document is loaded. Once, before the first load; any thread.
///
/// # Safety
/// `host` is a table of functions that stay callable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_markup_host(host: *const MarkupCalls) {
    // SAFETY: the caller's.
    HOST.store(Box::leak(Box::new(unsafe { *host })), Ordering::Release);
}

/// Parses and resolves the documents of a group, which may include each other, and returns a number for the group, or a status:
/// then [`ferro_avalonia_markup_problem`] tells the errors. `local` is the number of the assembly of names without one, or -1;
/// `flags` are 1 for compiled bindings by default, 2 for the design mode, 4 for the places of the objects in their documents;
/// `diagnostics` is the object `diagnose` gets, or null.
///
/// # Safety
/// `documents` has `count` documents, and their texts have their lengths.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_markup_group(documents: *const MarkupDocument, count: i32, local: *const u8, local_length: i64, flags: i32, diagnostics: *mut c_void) -> i64 {
    let markup = markup();
    let Ok(count) = usize::try_from(count) else { return i64::from(FERRO_INVALID_ARGUMENT) };
    // SAFETY: the caller's.
    let (documents, local) = unsafe {
        let read = |document: &MarkupDocument| ForeignDocument {
            xaml: ferro_markup(text_of(document.text, document.text_length).unwrap_or_default()),
            root_type: (document.root_type != 0).then(|| markup.types.get(document.root_type)),
            name: text_of(document.name, document.name_length),
            base_uri: text_of(document.base_uri, document.base_uri_length),
        };
        (std::slice::from_raw_parts(documents, count).iter().map(read).collect(), text_of(local, local_length))
    };
    let mut configuration = RuntimeXamlLoaderConfiguration::new();
    configuration.use_compiled_bindings_by_default = flags & 1 != 0;
    configuration.design_mode = flags & 2 != 0;
    configuration.set_create_source_info(flags & 4 != 0);
    if !diagnostics.is_null() {
        configuration.diagnostic_handler = Some(Rc::new(move |diagnostic: &RuntimeXamlDiagnostic| diagnose(diagnostics, diagnostic)));
    }
    let types: Rc<dyn IXamlTypeSystem> = markup.types.clone();
    match ForeignGroup::new(&types, &markup.values, markup.back_end.clone(), documents, &configuration, local.as_deref()) {
        Ok(group) => keep(Kept::Group(Rc::new(group))),
        Err(error) => i64::from(fail(&error)),
    }
}

fn diagnose(handler: *mut c_void, diagnostic: &RuntimeXamlDiagnostic) -> RuntimeXamlDiagnosticSeverity {
    let problem = Problem {
        text: net_name(&diagnostic.title),
        id: diagnostic.id.replacen("FRN", "AVLN", 1),
        document: diagnostic.document.clone().unwrap_or_default(),
        severity: match diagnostic.severity {
            RuntimeXamlDiagnosticSeverity::Info => 0,
            RuntimeXamlDiagnosticSeverity::Warning => 1,
            RuntimeXamlDiagnosticSeverity::Error => 2,
            RuntimeXamlDiagnosticSeverity::Fatal => 3,
        },
        line: diagnostic.line_number.unwrap_or_default(),
        position: diagnostic.line_position.unwrap_or_default(),
    };
    // SAFETY: the texts live through the call.
    match unsafe { (host().diagnose)(handler, &problem.view()) } {
        0 => RuntimeXamlDiagnosticSeverity::Info,
        1 => RuntimeXamlDiagnosticSeverity::Warning,
        2 => RuntimeXamlDiagnosticSeverity::Error,
        _ => RuntimeXamlDiagnosticSeverity::Fatal,
    }
}

/// The number of the type of the root of a document of a group, or 0.
#[no_mangle]
pub extern "C" fn ferro_avalonia_markup_root_type(group: i64, index: i32) -> i32 {
    let Some(group) = group_of(group) else { return 0 };
    usize::try_from(index).ok().and_then(|index| group.root_type(index).ok()).and_then(|type_| ManagedType::of(&*type_).map(|type_| type_.id)).unwrap_or_default()
}

fn group_of(id: i64) -> Option<Rc<ForeignGroup>> {
    match markup().kept.borrow().get(&id) {
        Some(Kept::Group(group)) => Some(group.clone()),
        _ => None,
    }
}

/// Builds the object of document `index` of a group, or sets up `target` from it; or builds content that was left for later, by
/// its number. `services` are the services around it. The result is an object of .NET or a number; a failure has its errors in
/// [`ferro_avalonia_markup_problem`]. On the thread the number is from.
///
/// # Safety
/// `services` and `target` are handles of objects this call takes over, or null; `result` takes a value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_markup_build(id: i64, index: i32, services: *mut c_void, target: *mut c_void, result: *mut ManagedItem) -> FerroStatus {
    let object = |handle: *mut c_void| (!handle.is_null()).then(|| Rc::new(MarkupObject(Cell::new(handle))) as BoxedValue);
    let (services, target) = (object(services), object(target));
    let services = services.map(|services| Rc::new(ManagedServices(Some(services))) as Rc<dyn IServiceProvider>);
    let index = usize::try_from(index).unwrap_or_default();
    let content = match markup().kept.borrow().get(&id) {
        Some(Kept::Content(build)) => Some(build.clone()),
        _ => None,
    };
    let built = match (content, group_of(id)) {
        (Some(build), _) => build(services),
        (None, Some(group)) if target.is_some() => group.populate(index, services, &target).map(|()| None),
        (None, Some(group)) => group.build(index, services),
        _ => return FERRO_NOT_FOUND,
    };
    match built {
        Ok(built) => {
            // SAFETY: the caller's; the handle of the object goes with it.
            unsafe { *result = lend(built) };
            FERRO_OK
        }
        Err(error) => fail(&error),
    }
}

/// A value for .NET to take: the handle of an object goes with it.
fn lend(built: MarkupValue) -> ManagedItem {
    let given = item(&built);
    match built.as_ref().and_then(|value| value.downcast_ref::<MarkupObject>()) {
        Some(object) if built.as_ref().is_some_and(|value| Rc::strong_count(value) == 1) => {
            object.0.set(std::ptr::null_mut());
            given
        }
        // Somebody here has it too: .NET makes a handle for itself.
        Some(_) => make(Make::Same, &[built]).map_or(given, |same| lend(same)),
        None => given,
    }
}

/// Error `index` of the last load of this thread that failed, or false when there are no more.
///
/// # Safety
/// `problem` takes the error.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_markup_problem(index: i32, problem: *mut MarkupProblem) -> bool {
    let problems = markup().problems.borrow();
    let Some(found) = usize::try_from(index).ok().and_then(|index| problems.get(index)) else { return false };
    // SAFETY: the caller's.
    unsafe { *problem = found.view() };
    true
}

/// Releases a group, or content that was left for later, by its number. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_markup_free(id: i64) {
    if let Ok(mut freed) = FREED.lock() {
        freed.push(id);
        FREED_COUNT.store(freed.len(), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup_types::ferro_name;

    #[test]
    fn names_are_exchanged() {
        for (net, ferro) in [
            ("Avalonia", "FerroUI"),
            ("Avalonia.Controls", "FerroUI.Controls"),
            ("Avalonia.AvaloniaObject", "FerroUI.FerroObject"),
            ("IAvaloniaXamlIlParentStackProvider", "IFerroXamlIlParentStackProvider"),
            ("System.String", "System.String"),
        ] {
            assert_eq!(ferro_name(net), ferro);
            assert_eq!(net_name(ferro), net);
        }
    }
}
