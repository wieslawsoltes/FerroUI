//! XAML at run time for .NET. FerroUI parses a document, resolves it and builds its objects. What the types of .NET are it reads in
//! the memory the runtime has their metadata in ([`crate::markup_types`]); .NET gives a type or a member a number when it is to be
//! used, and calls the member of a number. That is one table of functions ([`MarkupCalls`]), given once.
//!
//! An object is a `GCHandle` with the number of its type, a text a slice of UTF-8, and a number a number: no value of FerroUI is an
//! object of .NET because it crosses the boundary.

use crate::markup_nodes::ManagedBackEnd;
use crate::markup_types::{ferro_markup, net_name, Field, ManagedType, ManagedTypes, STRING};
use crate::net_metadata::Image;
use crate::slots::ManagedDecimal;
use ferroui_base::metadata::{from_markup_value, IServiceProvider, MarkupInvokeError, MarkupValue};
use ferroui_base::utilities::Decimal;
use ferroui_base::BoxedValue;
use ferroui_capi::{FerroStatus, FERRO_ERROR, FERRO_INVALID_ARGUMENT, FERRO_NOT_FOUND, FERRO_OK};
use ferroui_markup_xaml::{RuntimeXamlDiagnostic, RuntimeXamlDiagnosticSeverity, RuntimeXamlLoaderConfiguration};
use ferroui_markup_xaml_loader::runtime::foreign::{ForeignBackEnd, ForeignDocument, ForeignGroup, ForeignTypes};
use ferroui_markup_xaml_loader::runtime::type_system::{RuntimeTypeSystem, RuntimeTypeValue};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, AtomicPtr, Ordering};
use std::sync::Mutex;
use xamlx::exceptions::{XamlError, XamlResult};
use xamlx::type_system::{IXamlField, IXamlType, IXamlTypeSystem, XamlPseudoType};

/// A value: `kind` is the `TypeCode` of .NET for a number, with the value in `bits`, and for a text, with its address in
/// `bits`; 1 is an object of the type `type_id`, 100 a type, 101 a member of the enumeration `type_id`, 102 a member of a type, and
/// 103 an array with items of the type `type_id`, with the address of the values in `bits`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ManagedItem {
    pub kind: i32,
    pub type_id: i32,
    pub bits: i64,
    pub length: i64,
}

/// What .NET answers while a document is loaded: the metadata of an assembly by its index; the number of a type or a member by its token;
/// where the type of a number is; the result of a member; and nothing, for a handle that is needed no more.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MarkupCalls {
    pub assembly: unsafe extern "C" fn(i32, *mut *const u8, *mut i32) -> i32,
    pub resolve: unsafe extern "C" fn(i32, i32) -> i32,
    pub place: unsafe extern "C" fn(i32, *mut i32) -> i32,
    pub invoke: unsafe extern "C" fn(i32, *const ManagedItem, i32, *mut ManagedItem) -> FerroStatus,
    pub release: unsafe extern "C" fn(*mut c_void),
}

// Where [`place`] says a type is that is no row of an assembly: one that was made while the program runs, an instance of a generic type,
// or an array.
pub(crate) const DYNAMIC_PLACE: i32 = -1;
pub(crate) const INSTANCE_PLACE: i32 = -2;
pub(crate) const ARRAY_PLACE: i32 = -3;

static HOST: AtomicPtr<MarkupCalls> = AtomicPtr::new(std::ptr::null_mut());

fn host() -> &'static MarkupCalls {
    // SAFETY: the table is leaked, and no document is loaded before it is there.
    unsafe { HOST.load(Ordering::Acquire).as_ref() }.expect("the functions of .NET are given before a document is loaded")
}

/// An object of .NET while a document is loaded, with the number of its type: a strong handle, which is freed with the value. What
/// outlives a load holds none of an object of the application, or that object would never be collected: only descriptions of types
/// and members are kept.
pub struct MarkupObject(Cell<*mut c_void>, i32);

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

/// A type or a member of one as an argument, by its number.
#[derive(PartialEq, Clone, Copy)]
pub struct ManagedMember(pub i32);

/// An array as an argument: the number of the type of its items, and the items. .NET makes one for each call it is given to.
pub struct ManagedList(pub i32, pub Vec<MarkupValue>);

impl PartialEq for ManagedList {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

/// Services of .NET.
pub struct ManagedServices(pub MarkupValue);

impl IServiceProvider for ManagedServices {
    fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        (service_type == TypeId::of::<ManagedServices>()).then(|| Rc::new(ManagedServices(self.0.clone())) as Rc<dyn Any>)
    }
}

pub(crate) fn boxed<T: PartialEq + 'static>(value: T) -> MarkupValue {
    Some(Rc::new(value))
}

/// The metadata of the assembly of an index, if there is one by now.
pub(crate) fn image_of(index: usize) -> Option<&'static Image> {
    static IMAGES: Mutex<Vec<&'static Image>> = Mutex::new(Vec::new());
    let mut images = IMAGES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(known) = images.get(index) {
        return Some(known);
    }
    let (mut data, mut length) = (std::ptr::null(), 0);
    // SAFETY: .NET keeps the assembly, so its metadata stays where it is; one without any has a length of 0.
    let data = unsafe {
        if (host().assembly)(index as i32, &mut data, &mut length) == 0 {
            return None;
        }
        if data.is_null() { &[][..] } else { std::slice::from_raw_parts(data, usize::try_from(length).unwrap_or_default()) }
    };
    images.push(Box::leak(Box::new(Image::read(data).unwrap_or_else(Image::none))));
    images.last().copied()
}

/// The number .NET has for the type of a token in the assembly of the index `of`, or for the method or the field of a token in the type
/// of the number `of`; 0 for what there is not.
pub(crate) fn resolve(of: i32, token: i32) -> i32 {
    // SAFETY: the function takes numbers only.
    unsafe { (host().resolve)(of, token) }
}

/// Where the type of a number is: the index of its assembly and its token there, or one of the kinds, with the dimensions of an array.
pub(crate) fn place(number: i32) -> (i32, i32) {
    let mut token = 0;
    // SAFETY: the token is written.
    let assembly = unsafe { (host().place)(number, &mut token) };
    (assembly, token)
}

/// Whether a type of .NET takes another one, by their numbers.
pub(crate) fn is_assignable(to: i32, from: i32) -> bool {
    let answer = ask("System.Type", "IsAssignableFrom", &["System.Type"], &[boxed(ManagedMember(to)), boxed(ManagedMember(from))]);
    answer.is_ok_and(|answer| from_markup_value::<bool>(&answer) == Some(true))
}

/// The number of the type of a name with its assembly, which .NET loads for it.
pub(crate) fn load_type(name: &str) -> Option<i32> {
    let found = ask("System.Type", "GetType", &["System.String"], &[boxed(name.to_string())]).ok()??;
    Some(ManagedType::number_of(&**found.downcast_ref::<RuntimeTypeValue>()?.type_()))
}

/// A value for .NET. The values of an array are in `lists`, which lives through the call.
fn item(value: &MarkupValue, lists: &mut Vec<Vec<ManagedItem>>) -> ManagedItem {
    let Some(value) = value else { return ManagedItem::default() };
    let number = |kind, bits| ManagedItem { kind, bits, ..Default::default() };
    macro_rules! numbers {
        ($($kind:literal $type_:ty)*) => {
            $(if let Some(value) = value.downcast_ref::<$type_>() { return number($kind, *value as i64); })*
        };
    }
    if let Some(object) = value.downcast_ref::<MarkupObject>() {
        return ManagedItem { kind: 1, type_id: object.1, bits: object.0.get() as i64, length: 0 };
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
        return ManagedItem { kind: 100, type_id: ManagedType::number_of(&**type_.type_()), ..Default::default() };
    }
    if let Some(ManagedList(type_id, items)) = value.downcast_ref::<ManagedList>() {
        let items: Vec<ManagedItem> = items.iter().map(|one| item(one, lists)).collect();
        let list = ManagedItem { kind: 103, type_id: *type_id, bits: items.as_ptr() as i64, length: items.len() as i64 };
        // The values stay where they are when the list of lists grows.
        lists.push(items);
        return list;
    }
    if let Some(value) = value.downcast_ref::<Decimal>() {
        let (bits, length) = ManagedDecimal::of(value).halves();
        return ManagedItem { kind: 15, type_id: 0, bits, length };
    }
    numbers!(3 bool 4 char 5 i8 6 u8 7 i16 8 u16 9 i32 10 u32 11 i64 12 u64);
    ManagedItem::default()
}

/// A value of .NET. The handle of an object is this side's.
fn value(item: ManagedItem) -> MarkupValue {
    let value: BoxedValue = match item.kind {
        1 => Rc::new(MarkupObject(Cell::new(item.bits as *mut c_void), item.type_id)),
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
        15 => Rc::new(ManagedDecimal::of_halves(item.bits, item.length).value()),
        100 => markup().values.type_value(&(markup().types.numbered(item.type_id)? as Rc<dyn IXamlType>)),
        101 => Rc::new(ManagedEnum { type_id: item.type_id, value: item.bits }),
        102 => Rc::new(ManagedMember(item.type_id)),
        _ => return None,
    };
    Some(value)
}

/// Calls a member of .NET by its number: the instance, if it has one, and the arguments. A failure is an exception, which is kept and
/// is what the load fails with.
pub(crate) fn call(member: i32, arguments: &[MarkupValue]) -> Result<MarkupValue, MarkupInvokeError> {
    called(member, arguments).map(value)
}

/// What a member of .NET gives, as it comes: an object in it is this side's.
fn called(member: i32, arguments: &[MarkupValue]) -> Result<ManagedItem, MarkupInvokeError> {
    let mut lists = Vec::new();
    let mut few = [ManagedItem::default(); 8];
    let many: Vec<ManagedItem>;
    let items = if arguments.len() <= few.len() {
        for (slot, argument) in few.iter_mut().zip(arguments) {
            *slot = item(argument, &mut lists);
        }
        &few[..arguments.len()]
    } else {
        many = arguments.iter().map(|argument| item(argument, &mut lists)).collect();
        &many[..]
    };
    let mut result = ManagedItem::default();
    // SAFETY: the values, and the texts and the arrays in them, live through the call; an object in the result is this side's.
    let status = unsafe { (host().invoke)(member, items.as_ptr(), items.len() as i32, &mut result) };
    if status < 0 {
        // The one before it is dropped with nothing borrowed: that calls .NET.
        drop(markup().thrown.replace(value(result)));
        return Err(MarkupInvokeError::Failed("a member of .NET threw".to_string()));
    }
    Ok(result)
}

/// The number of a member of .NET by its name, with the names of the types of its parameters: an empty one is any.
pub(crate) fn member(type_: &'static str, name: &'static str, parameters: &[&str]) -> XamlResult<i32> {
    let key = (type_, name, parameters.len());
    let known = markup().members.borrow().get(&key).copied();
    if let Some(known) = known {
        return Ok(known);
    }
    let found = markup().types.member(type_, name, parameters).map(|member| member.number()).filter(|number| *number != 0);
    let found = found.ok_or_else(|| XamlError::type_system_exception(format!("{type_} has no member {name}")))?;
    markup().members.borrow_mut().insert(key, found);
    Ok(found)
}

/// Calls a member of .NET by its name.
pub(crate) fn ask(type_: &'static str, name: &'static str, parameters: &[&str], arguments: &[MarkupValue]) -> XamlResult<MarkupValue> {
    call(member(type_, name, parameters)?, arguments).map_err(thrown)
}

/// The number of the type or the member a member of .NET gives, 0 for none and where it throws: then there is none.
pub(crate) fn ask_number(type_: &'static str, name: &'static str, parameters: &[&str], arguments: &[MarkupValue]) -> i32 {
    let Ok(member) = member(type_, name, parameters) else { return 0 };
    let before = markup().thrown.take();
    let number = match called(member, arguments) {
        Ok(ManagedItem { kind: 100 | 102, type_id, .. }) => type_id,
        other => {
            drop(other.map(value));
            0
        }
    };
    drop(markup().thrown.replace(before));
    number
}

/// The numbers of the types in the array a member of the type of a number gives.
pub(crate) fn ask_numbers(name: &'static str, of: i32) -> Vec<i32> {
    let Ok(list) = ask("System.Type", name, &[], &[boxed(ManagedMember(of))]) else { return Vec::new() };
    let count = ask("System.Array", "get_Length", &[], std::slice::from_ref(&list)).ok().and_then(|count| from_markup_value::<i32>(&count));
    (0..count.unwrap_or_default()).map(|index| ask_number("System.Array", "GetValue", &["System.Int32"], &[list.clone(), boxed(index)])).collect()
}

/// Types as the array a member of .NET takes.
pub(crate) fn types_of(numbers: Vec<i32>) -> MarkupValue {
    boxed(ManagedList(type_named("System.Type"), numbers.into_iter().map(|number| boxed(ManagedMember(number))).collect()))
}

/// The number of the type of a name in .NET.
pub(crate) fn type_named(name: &str) -> i32 {
    markup().types.named(name).map_or(0, |type_| type_.number())
}

/// The kind of an error that is an exception .NET threw.
pub(crate) const THROWN: &str = "TargetInvocationException";

pub(crate) fn thrown(error: MarkupInvokeError) -> XamlError {
    XamlError::load_exception(error.to_string(), None).with_derived_type_name(THROWN)
}

/// The services of a kind of a provider of .NET.
pub(crate) fn service(provider: MarkupValue, type_: &str) -> XamlResult<MarkupValue> {
    if provider.is_none() {
        return Ok(None);
    }
    ask("System.IServiceProvider", "GetService", &["System.Type"], &[provider, boxed(ManagedMember(type_named(type_)))])
}

/// A delegate of a type for a method of .NET, with the object it is called on.
pub(crate) fn delegate(type_: MarkupValue, target: MarkupValue, method: MarkupValue) -> XamlResult<MarkupValue> {
    ask("System.Delegate", "CreateDelegate", &["System.Type", "System.Object", "System.Reflection.MethodInfo"], &[type_, target, method])
}

/// The same object with a handle of its own; an array as one object.
pub(crate) fn same(object: MarkupValue) -> XamlResult<MarkupValue> {
    ask("System.Runtime.CompilerServices.RuntimeHelpers", "GetObjectValue", &["System.Object"], &[object])
}

// ---- the types ------------------------------------------------------------------------------------------------------

struct Types(Rc<ManagedTypes>);

impl ForeignTypes for Types {
    fn type_of(&self, value: &BoxedValue) -> Rc<dyn IXamlType> {
        let item = item(&Some(value.clone()), &mut Vec::new());
        match item.kind {
            1 | 101 => self.0.numbered(item.type_id).map_or_else(XamlPseudoType::unknown, |type_| type_),
            // The codes of signatures follow those of .NET by one.
            3..=14 => self.0.primitive(item.kind as u8 - 1),
            18 => self.0.primitive(STRING),
            kind => {
                let name = match kind {
                    100 => "System.Type",
                    15 => "System.Decimal",
                    _ => "System.Object",
                };
                IXamlTypeSystem::find_type(&*self.0, name).unwrap_or_else(XamlPseudoType::unknown)
            }
        }
    }
}

/// Builds the content of a place with the services it is given, or sets up an object from it.
pub(crate) type Build = Rc<dyn Fn(Option<Rc<dyn IServiceProvider>>, MarkupValue) -> XamlResult<MarkupValue>>;

enum Kept {
    /// Documents that are given one after the other.
    Documents(Box<Documents>),
    Content(Build),
}

struct Documents {
    configuration: RuntimeXamlLoaderConfiguration,
    local: Option<String>,
    all: Vec<ForeignDocument>,
    /// The services around each, and the object it sets up, if there is one.
    given: Vec<(MarkupValue, MarkupValue)>,
}

/// What a thread has of the types of .NET and of what it loaded. It is never freed: a thread that ends calls .NET no more.
struct Markup {
    types: Rc<ManagedTypes>,
    values: Rc<RuntimeTypeSystem>,
    back_end: Rc<dyn ForeignBackEnd>,
    kept: RefCell<HashMap<i64, Kept>>,
    /// The members this side calls by their names.
    members: RefCell<HashMap<(&'static str, &'static str, usize), i32>>,
    /// The last exception of .NET.
    thrown: RefCell<MarkupValue>,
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
                members: RefCell::default(),
                thrown: RefCell::default(),
            }));
            slot.set(Some(made));
            made
        })
    })
}

static NEXT: AtomicI64 = AtomicI64::new(1);

fn keep(kept: Kept) -> i64 {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    markup().kept.borrow_mut().insert(id, kept);
    id
}

/// Keeps the builder of content until .NET releases its number, and gives .NET a delegate of a type that calls it: the method `name` of the
/// class for such content, with a parameter of the type `taken`.
pub(crate) fn content(build: Build, type_: &dyn IXamlType, name: &'static str, taken: &str) -> XamlResult<(i64, MarkupValue)> {
    const CONTENT: &str = "Avalonia.Markup.Xaml.XamlIl.Runtime.MarkupContent";
    let id = keep(Kept::Content(build));
    let made = ask(CONTENT, ".ctor", &["System.Int64"], &[boxed(id)])?;
    let method = boxed(ManagedMember(member(CONTENT, name, &[taken])?));
    Ok((id, delegate(boxed(ManagedMember(ManagedType::number_of(type_))), made, method)?))
}

/// What .NET throws for the errors a load ended with: the exception it threw itself, or one for each error, in its names.
fn exception(error: &XamlError) -> XamlResult<MarkupValue> {
    fn add<'a>(error: &'a XamlError, all: &mut Vec<&'a XamlError>) {
        match error {
            XamlError::Aggregate(errors) => errors.iter().for_each(|error| add(error, all)),
            _ => all.push(error),
        }
    }
    let mut errors = Vec::new();
    add(error, &mut errors);
    let kept = markup().thrown.take();
    if kept.is_some() && errors.iter().any(|error| error.is_derived_type(THROWN)) {
        return Ok(kept);
    }
    let made = errors.into_iter().map(|error| {
        let (line, position) = (error.line_number().unwrap_or_default(), error.line_position().unwrap_or_default());
        // The exception of .NET adds the place itself.
        let message = error.message();
        let message = message.strip_suffix(&format!(" Line {line}, position {position}.")).unwrap_or(&message);
        let arguments = [boxed(net_name(message)), None, boxed(line), boxed(position)];
        ask("System.Xml.XmlException", ".ctor", &["System.String", "System.Exception", "System.Int32", "System.Int32"], &arguments)
    });
    let mut made = made.collect::<XamlResult<Vec<_>>>()?;
    if made.len() == 1 {
        return Ok(made.remove(0));
    }
    let all = ManagedList(type_named("System.Exception"), made);
    ask("System.AggregateException", ".ctor", &["System.Exception[]"], &[boxed(all)])
}

/// Gives .NET what a load made, or the exception it throws.
///
/// # Safety
/// `result` takes a value.
unsafe fn give(built: XamlResult<MarkupValue>, result: *mut ManagedItem) -> FerroStatus {
    let (given, status) = match built {
        Ok(built) => (built, FERRO_OK),
        Err(error) => (exception(&error).unwrap_or_else(|_| markup().thrown.take()), FERRO_ERROR),
    };
    // An exception a load went on after belongs to the application.
    drop(markup().thrown.take());
    // SAFETY: the caller's; the handle of the object goes with it.
    unsafe { *result = lend(given) };
    status
}

/// A value for .NET to take: the handle of an object goes with it.
fn lend(built: MarkupValue) -> ManagedItem {
    let given = item(&built, &mut Vec::new());
    match built.as_ref().and_then(|value| value.downcast_ref::<MarkupObject>()) {
        Some(object) if built.as_ref().is_some_and(|value| Rc::strong_count(value) == 1) => {
            object.0.set(std::ptr::null_mut());
            given
        }
        // Somebody here has it too: .NET makes a handle for itself.
        Some(_) => same(built).map_or_else(|_| ManagedItem::default(), lend),
        None => given,
    }
}

/// # Safety
/// `text` has `length` bytes, or is null.
unsafe fn text_of(text: *const c_char, length: i64) -> Option<String> {
    let length = usize::try_from(length).ok()?;
    // SAFETY: the caller's.
    (!text.is_null()).then(|| String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text.cast(), length) }).into_owned())
}

fn provider(services: MarkupValue) -> Option<Rc<dyn IServiceProvider>> {
    services.is_some().then(|| Rc::new(ManagedServices(services)) as Rc<dyn IServiceProvider>)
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

/// Starts a group of documents, which may include each other, and returns its number. `local` is the assembly of names without one;
/// `flags` are 1 for compiled bindings by default, 2 for the design mode, 4 for the places of the objects in their documents;
/// `diagnostics` is the delegate that is told what is found in the documents, or nothing. Its handle is this side's.
///
/// # Safety
/// `local` has `local_length` bytes, or is null; `diagnostics` has a value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_markup_group(local: *const c_char, local_length: i64, flags: i32, diagnostics: *const ManagedItem) -> i64 {
    // SAFETY: the caller's.
    let (local, handler) = unsafe { (text_of(local, local_length), value(*diagnostics)) };
    let mut configuration = RuntimeXamlLoaderConfiguration::new();
    configuration.use_compiled_bindings_by_default = flags & 1 != 0;
    configuration.design_mode = flags & 2 != 0;
    configuration.set_create_source_info(flags & 4 != 0);
    if handler.is_some() {
        // A handler that throws ends the load.
        let tell = move |diagnostic: &RuntimeXamlDiagnostic| diagnose(&handler, diagnostic).unwrap_or(RuntimeXamlDiagnosticSeverity::Fatal);
        configuration.diagnostic_handler = Some(Rc::new(tell));
    }
    keep(Kept::Documents(Box::new(Documents { configuration, local, all: Vec::new(), given: Vec::new() })))
}

fn diagnose(handler: &MarkupValue, diagnostic: &RuntimeXamlDiagnostic) -> XamlResult<RuntimeXamlDiagnosticSeverity> {
    use RuntimeXamlDiagnosticSeverity::{Error, Fatal, Info, Warning};
    const DIAGNOSTIC: &str = "Avalonia.Markup.Xaml.RuntimeXamlDiagnostic";
    let severity = match diagnostic.severity {
        Info => 1,
        Warning => 2,
        Error => 3,
        Fatal => 4,
    };
    let severity = ManagedEnum { type_id: type_named("Avalonia.Markup.Xaml.RuntimeXamlDiagnosticSeverity"), value: severity };
    let (line, position) = (diagnostic.line_number.unwrap_or_default(), diagnostic.line_position.unwrap_or_default());
    let arguments = [boxed(diagnostic.id.replacen("FRN", "AVLN", 1)), boxed(severity), boxed(net_name(&diagnostic.title)), boxed(line), boxed(position)];
    let told = ask(DIAGNOSTIC, ".ctor", &[""; 5], &arguments)?;
    ask(DIAGNOSTIC, "set_Document", &[""], &[told.clone(), diagnostic.document.clone().and_then(boxed)])?;
    let answer = ask("Avalonia.Markup.Xaml.RuntimeXamlLoaderConfiguration+XamlDiagnosticFunc", "Invoke", &[""], &[handler.clone(), told])?;
    Ok(match from_markup_value::<ManagedEnum>(&answer).map(|answer| answer.value) {
        Some(1) => Info,
        Some(2) => Warning,
        Some(3) => Error,
        _ => Fatal,
    })
}

/// Adds a document to a group: its text, its name in diagnostics and its address, each UTF-8. `given` are the services around it, and
/// the object it sets up, or nothing for a document that makes its own; their handles are this side's.
///
/// # Safety
/// The texts have their lengths, or are null; `given` has two values.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_markup_document(
    group: i64,
    text: *const c_char,
    text_length: i64,
    name: *const c_char,
    name_length: i64,
    base_uri: *const c_char,
    base_uri_length: i64,
    given: *const ManagedItem,
) -> FerroStatus {
    // SAFETY: the caller's.
    let (text, name, base_uri, services, root) = unsafe {
        (text_of(text, text_length), text_of(name, name_length), text_of(base_uri, base_uri_length), value(*given), value(*given.add(1)))
    };
    let root_type = root.as_ref().map(|root| Types(markup().types.clone()).type_of(root));
    let mut kept = markup().kept.borrow_mut();
    let Some(Kept::Documents(documents)) = kept.get_mut(&group) else { return FERRO_NOT_FOUND };
    documents.all.push(ForeignDocument { xaml: ferro_markup(text.unwrap_or_default()), root_type, name, base_uri });
    documents.given.push((services, root));
    FERRO_OK
}

/// Loads the documents of a group, which is gone then: parses and resolves all, and builds the object of each, or sets up the one it
/// was given. The results are the objects in their order, or, when it fails, the first is the exception to throw.
///
/// # Safety
/// `results` takes `count` values, one for each document, and at least one.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_markup_load(group: i64, results: *mut ManagedItem, count: i32) -> FerroStatus {
    let kept = markup().kept.borrow_mut().remove(&group);
    let Some(Kept::Documents(documents)) = kept else { return FERRO_NOT_FOUND };
    if usize::try_from(count).ok() != Some(documents.given.len()) || count == 0 {
        return FERRO_INVALID_ARGUMENT;
    }
    let mut built = Vec::new();
    if let Err(error) = load(*documents, &mut built) {
        // What was built is .NET's again before the exception is.
        drop(built);
        // SAFETY: the caller's.
        return unsafe { give(Err(error), results) };
    }
    for (index, object) in built.into_iter().enumerate() {
        // SAFETY: the caller's.
        unsafe { give(Ok(object), results.add(index)) };
    }
    FERRO_OK
}

fn load(documents: Documents, built: &mut Vec<MarkupValue>) -> XamlResult<()> {
    let (markup, Documents { configuration, local, all, given }) = (markup(), documents);
    let types: Rc<dyn IXamlTypeSystem> = markup.types.clone();
    let group = Rc::new(ForeignGroup::new(&types, &markup.values, markup.back_end.clone(), all, &configuration, local.as_deref())?);
    for (index, (services, root)) in given.into_iter().enumerate() {
        built.push(match root {
            Some(root) => {
                let root = Some(root);
                group.populate(index, provider(services), &root)?;
                root
            }
            None => {
                let type_ = group.root_type(index)?;
                match own_markup(&type_) {
                    Some(field) => replaced(&group, index, services, &*type_, &*field)?,
                    None => group.build(index, provider(services))?,
                }
            }
        });
    }
    Ok(())
}

/// The field of a class with markup of its own that takes another document in place of it.
fn own_markup(type_: &Rc<dyn IXamlType>) -> Option<Rc<dyn IXamlField>> {
    type_.fields().into_iter().find(|field| field.is_static() && field.name() == "!XamlIlPopulateOverride")
}

/// Makes the object of a class with markup of its own, which takes a document of a group in place of it.
fn replaced(group: &Rc<ForeignGroup>, index: usize, services: MarkupValue, type_: &dyn IXamlType, field: &dyn IXamlField) -> XamlResult<MarkupValue> {
    let place = field.as_any().downcast_ref::<Field>().map_or(0, Field::number);
    let set = |action: MarkupValue| {
        ask("System.Reflection.FieldInfo", "SetValue", &["System.Object", "System.Object"], &[boxed(ManagedMember(place)), None, action])
    };
    let group = group.clone();
    let populate: Build = Rc::new(move |_, target| group.populate(index, provider(services.clone()), &target).map(|()| None));
    let (id, action) = content(populate, &*field.field_type(), "Populate", "System.Object")?;
    let made = set(action).and_then(|_| {
        let made = ask("System.Activator", "CreateInstance", &["System.Type"], &[boxed(ManagedMember(ManagedType::number_of(type_)))]);
        // The document is not for the next object of the class.
        set(None).and(made)
    });
    ferro_avalonia_markup_free(id);
    made
}

/// Builds content that was left for later, by its number. `given` are the services it is built with and the object it sets up, or
/// nothing; their handles are this side's. The result is an object of .NET or a number, or the exception to throw when it fails. On the
/// thread the number is from.
///
/// # Safety
/// `given` has two values; `result` takes one.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_markup_build(id: i64, given: *const ManagedItem, result: *mut ManagedItem) -> FerroStatus {
    // SAFETY: the caller's.
    let (services, target) = unsafe { (value(*given), value(*given.add(1))) };
    let build = match markup().kept.borrow().get(&id) {
        Some(Kept::Content(build)) => build.clone(),
        _ => return FERRO_NOT_FOUND,
    };
    // SAFETY: the caller's.
    unsafe { give(build(provider(services), target), result) }
}

/// Releases content that was left for later, or a group that is not to be loaded, by its number. On the thread the number is from.
#[no_mangle]
pub extern "C" fn ferro_avalonia_markup_free(id: i64) {
    let freed = markup().kept.borrow_mut().remove(&id);
    // It may call .NET, which may load more: nothing is borrowed any more.
    drop(freed);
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
