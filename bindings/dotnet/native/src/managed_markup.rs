//! XAML at run time for .NET. FerroUI parses a document, resolves it and builds its objects. What the types of .NET are it reads in
//! the memory the runtime has their metadata in ([`crate::markup_types`]); .NET gives a type or a member a number when it is to be
//! used, and calls the member of a number. That is one table of functions ([`MarkupCalls`]), given once.
//!
//! Values cross as those of resources do ([`ValueForm`]), with some forms of their own. The number of a type, a member or an assembly is the
//! `GCHandle` of its description, which .NET keeps, so nobody looks one up.

use crate::managed::for_call;
use crate::managed_assets::{document_at, documents_in};
use crate::managed_media::slice;
use crate::managed_resources::{value_of, ValueForm};
use crate::markup_nodes::ManagedBackEnd;
use crate::markup_types::{ferro_markup, net_name, Constructor, Field, ManagedType, ManagedTypes, STRING};
use crate::net_metadata::Image;
use crate::slots::ManagedDecimal;
use ferroui_base::metadata::{from_markup_value, IServiceProvider, MarkupInvokeError, MarkupValue};
use ferroui_base::utilities::Decimal;
use ferroui_base::BoxedValue;
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_ERROR, FERRO_NOT_FOUND, FERRO_OK};
use ferroui_capi_base::opaque;
use ferroui_markup_xaml::{RuntimeXamlDiagnostic, RuntimeXamlDiagnosticSeverity, RuntimeXamlLoaderConfiguration};
use ferroui_markup_xaml_loader::runtime::foreign::{ForeignBackEnd, ForeignDocument, ForeignGroup, ForeignTypes};
use ferroui_markup_xaml_loader::runtime::type_system::{RuntimeTypeSystem, RuntimeTypeValue};
use std::any::{Any, TypeId};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use url::Url;
use xamlx::ast::{XamlAstNodeExtensions, XamlAstObjectNode, XamlAstTextNode, XamlAstXmlDirective};
use xamlx::exceptions::{XamlError, XamlResult};
use xamlx::parsers::XDocumentXamlParser;
use xamlx::type_system::{IXamlConstructor, IXamlField, IXamlType, IXamlTypeSystem, XamlPseudoType};
use xamlx::XamlNamespaces;

// What a [`ValueForm`] is beside what it is for resources. `fourth` has the number of a type: that of the value, or of the items.
/// A text, as for resources.
const TEXT: i32 = 3;
/// An object of .NET, by a strong handle in `value`.
const OBJECT: i32 = 13;
/// A type, where `kind` is 1, or a member of one, by its number in `value`.
const MEMBER: i32 = 14;
/// A number or a member of an enumeration, whose memory begins at `value`.
const MEMORY: i32 = 15;
/// An array of `length` items, whose forms are at the address in `value`. Without a type its items are objects.
const LIST: i32 = 16;

/// What .NET answers while a document is loaded: the number of a type or a member by its token; where the type of a number is; the result of
/// a member; and nothing, for a handle that is needed no more.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MarkupCalls {
    pub resolve: unsafe extern "C" fn(isize, i32) -> isize,
    pub place: unsafe extern "C" fn(isize, *mut i32) -> isize,
    pub invoke: unsafe extern "C" fn(isize, *const ValueForm, i32, *mut ValueForm) -> FerroStatus,
    pub release: unsafe extern "C" fn(*mut c_void),
}

// Where [`place`] says a type is that is no row of an assembly FerroUI has: one that was made while the program runs, an instance of a
// generic type, or an array. Of the last two .NET says it.
pub(crate) const DYNAMIC_PLACE: i32 = -1;
pub(crate) const INSTANCE_PLACE: i32 = -2;
pub(crate) const ARRAY_PLACE: i32 = -3;

static HOST: AtomicPtr<MarkupCalls> = AtomicPtr::new(std::ptr::null_mut());

fn host() -> &'static MarkupCalls {
    // SAFETY: the table is leaked, and no document is loaded before it is there.
    unsafe { for_call(HOST.load(Ordering::Acquire)).as_ref() }.expect("the functions of .NET are given before a document is loaded")
}

/// An object of .NET while a document is loaded, with the number of its type: a strong handle, which is freed with the value. What
/// outlives a load holds none of an object of the application, or that object would never be collected: only descriptions of types
/// and members are kept.
pub struct MarkupObject(Cell<*mut c_void>, isize);

impl PartialEq for MarkupObject {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Drop for MarkupObject {
    fn drop(&mut self) {
        if !self.0.get().is_null() && !crate::managed::is_process_exiting() {
            // SAFETY: the handle is this value's.
            unsafe { (host().release)(self.0.get()) };
        }
    }
}

/// A member of an enumeration of .NET.
#[derive(PartialEq, Clone, Copy)]
pub struct ManagedEnum {
    pub type_id: isize,
    pub value: i64,
}

/// A type or a member of one as an argument, by its number.
#[derive(PartialEq, Clone, Copy)]
pub struct ManagedMember(pub isize);

/// An array as an argument: the number of the type of its items, 0 for objects, and the items. .NET makes one for each call it is given to.
pub struct ManagedList(pub isize, pub Vec<MarkupValue>);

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

/// An array of objects as an argument.
pub(crate) fn objects(items: Vec<MarkupValue>) -> MarkupValue {
    boxed(ManagedList(0, items))
}

/// The assemblies .NET gave, in their order: the number of each, and its metadata.
static IMAGES: Mutex<Vec<(isize, &'static Image)>> = Mutex::new(Vec::new());

fn images() -> MutexGuard<'static, Vec<(isize, &'static Image)>> {
    IMAGES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The number and the metadata of the assembly at an index, if there is one by now.
pub(crate) fn image_of(index: usize) -> Option<(isize, &'static Image)> {
    images().get(index).copied()
}

/// Gives FerroUI the metadata of an assembly .NET has loaded, by its number, once or again. Any thread.
///
/// # Safety
/// `data` has `length` bytes, which stay where they are: .NET keeps the assembly.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_markup_assembly(number: isize, data: *const u8, length: i32) {
    let mut images = images();
    if images.iter().any(|(known, _)| *known == number) {
        return;
    }
    // SAFETY: the caller's.
    if let Some(image) = Image::read(unsafe { slice(data, i64::from(length)) }) {
        images.push((number, Box::leak(Box::new(image))));
    }
}

/// The number .NET has for the type of a token in the assembly of the number `of`, or for the method or the field of a token in the type
/// of the number `of`; 0 for what there is not.
pub(crate) fn resolve(of: isize, token: i32) -> isize {
    // SAFETY: the function takes numbers only.
    unsafe { (host().resolve)(of, token) }
}

/// Where the type of a number is: the index of its assembly and its token there, or one of the kinds, with the dimensions of an array.
pub(crate) fn place(number: isize) -> (i32, i32) {
    let mut token = 0;
    // SAFETY: the token is written.
    let assembly = unsafe { (host().place)(number, &mut token) };
    if let Ok(kind @ (INSTANCE_PLACE | ARRAY_PLACE)) = i32::try_from(assembly) {
        return (kind, token);
    }
    let index = images().iter().position(|(known, _)| *known == assembly);
    (index.map_or(DYNAMIC_PLACE, |index| index as i32), token)
}

/// Whether a type of .NET takes another one, by their numbers.
pub(crate) fn is_assignable(to: isize, from: isize) -> bool {
    let answer = ask("System.Type", "IsAssignableFrom", &["System.Type"], &[boxed(ManagedMember(to)), boxed(ManagedMember(from))]);
    answer.is_ok_and(|answer| from_markup_value::<bool>(&answer) == Some(true))
}

/// The number of the type of a name with its assembly, which .NET loads for it.
pub(crate) fn load_type(name: &str) -> Option<isize> {
    let found = ask("System.Type", "GetType", &["System.String"], &[boxed(name.to_string())]).ok()??;
    Some(ManagedType::number_of(&**found.downcast_ref::<RuntimeTypeValue>()?.type_()))
}

/// A value for .NET. The values of an array are in `lists`, which lives through the call.
fn item(value: &MarkupValue, lists: &mut Vec<Vec<ValueForm>>) -> ValueForm {
    let none = ValueForm::none();
    let Some(value) = value else { return none };
    if let Some(object) = value.downcast_ref::<MarkupObject>() {
        return ValueForm { what: OBJECT, value: object.0.get() as u64, fourth: object.1 as u64, ..none };
    }
    if let Some(text) = value.downcast_ref::<String>() {
        return ValueForm { what: TEXT, text: text.as_ptr(), length: text.len() as i64, ..none };
    }
    let memory = |type_id: isize, value, second| ValueForm { what: MEMORY, value, second, fourth: type_id as u64, ..none };
    if let Some(value) = value.downcast_ref::<ManagedEnum>() {
        return memory(value.type_id, value.value as u64, 0);
    }
    if let Some(member) = value.downcast_ref::<ManagedMember>() {
        return ValueForm { what: MEMBER, value: member.0 as u64, ..none };
    }
    if let Some(type_) = value.downcast_ref::<RuntimeTypeValue>() {
        return ValueForm { what: MEMBER, kind: 1, value: ManagedType::number_of(&**type_.type_()) as u64, ..none };
    }
    if let Some(ManagedList(type_id, items)) = value.downcast_ref::<ManagedList>() {
        let items: Vec<ValueForm> = items.iter().map(|one| item(one, lists)).collect();
        let list = ValueForm { what: LIST, value: items.as_ptr() as u64, length: items.len() as i64, fourth: *type_id as u64, ..none };
        // The values stay where they are when the list of lists grows.
        lists.push(items);
        return list;
    }
    if let Some(value) = value.downcast_ref::<Decimal>() {
        let (first, second) = ManagedDecimal::of(value).halves();
        return memory(type_named("System.Decimal"), first as u64, second as u64);
    }
    // By the codes of the types in signatures.
    let number = |code, value| memory(markup().types.primitive(code).number(), value, 0);
    macro_rules! numbers {
        ($($code:literal $type_:ty)*) => {
            $(if let Some(value) = value.downcast_ref::<$type_>() { return number($code, *value as u64); })*
        };
    }
    numbers!(2 bool 3 char 4 i8 5 u8 6 i16 7 u16 8 i32 9 u32 10 i64 11 u64);
    if let Some(value) = value.downcast_ref::<f64>() {
        return number(13, value.to_bits());
    }
    value.downcast_ref::<f32>().map_or(none, |value| number(12, u64::from(value.to_bits())))
}

/// A value of .NET. The handle of an object is this side's.
fn value(form: ValueForm) -> MarkupValue {
    match form.what {
        OBJECT => boxed(MarkupObject(Cell::new(form.value as *mut c_void), form.fourth as isize)),
        MEMBER if form.kind == 1 => Some(markup().values.type_value(&(markup().types.numbered(form.value as isize)? as Rc<dyn IXamlType>))),
        MEMBER => boxed(ManagedMember(form.value as isize)),
        // SAFETY: .NET wrote the form: nothing, a truth value or a number, which are in it.
        _ => unsafe { value_of(&form) },
    }
}

/// Calls a member of .NET by its number: the instance, if it has one, and the arguments. A failure is an exception, which is kept and
/// is what the load fails with.
pub(crate) fn call(member: isize, arguments: &[MarkupValue]) -> Result<MarkupValue, MarkupInvokeError> {
    called(member, arguments).map(value)
}

/// What a member of .NET gives, as it comes: an object in it is this side's.
fn called(member: isize, arguments: &[MarkupValue]) -> Result<ValueForm, MarkupInvokeError> {
    let mut lists = Vec::new();
    let mut few = [ValueForm::none(); 4];
    let many: Vec<ValueForm>;
    let items = if arguments.len() <= few.len() {
        for (slot, argument) in few.iter_mut().zip(arguments) {
            *slot = item(argument, &mut lists);
        }
        &few[..arguments.len()]
    } else {
        many = arguments.iter().map(|argument| item(argument, &mut lists)).collect();
        &many[..]
    };
    let mut result = ValueForm::none();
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
pub(crate) fn member(type_: &'static str, name: &'static str, parameters: &[&str]) -> XamlResult<isize> {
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
pub(crate) fn ask_number(type_: &'static str, name: &'static str, parameters: &[&str], arguments: &[MarkupValue]) -> isize {
    let Ok(member) = member(type_, name, parameters) else { return 0 };
    let before = markup().thrown.take();
    let number = match called(member, arguments) {
        Ok(ValueForm { what: MEMBER, value, .. }) => value as isize,
        other => {
            drop(other.map(value));
            0
        }
    };
    drop(markup().thrown.replace(before));
    number
}

/// The numbers of the types in the array a member of the type of a number gives.
pub(crate) fn ask_numbers(name: &'static str, of: isize) -> Vec<isize> {
    let Ok(list) = ask("System.Type", name, &[], &[boxed(ManagedMember(of))]) else { return Vec::new() };
    let count = ask("System.Array", "get_Length", &[], std::slice::from_ref(&list)).ok().and_then(|count| from_markup_value::<i32>(&count));
    (0..count.unwrap_or_default()).map(|index| ask_number("System.Array", "GetValue", &["System.Int32"], &[list.clone(), boxed(index)])).collect()
}

/// Types as the array a member of .NET takes.
pub(crate) fn types_of(numbers: Vec<isize>) -> MarkupValue {
    boxed(ManagedList(type_named("System.Type"), numbers.into_iter().map(|number| boxed(ManagedMember(number))).collect()))
}

/// The number of the type of a name in .NET.
pub(crate) fn type_named(name: &str) -> isize {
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
        match item.what {
            OBJECT | MEMORY => self.0.numbered(item.fourth as isize).map_or_else(XamlPseudoType::unknown, |type_| type_),
            TEXT => self.0.primitive(STRING),
            _ => {
                let name = if item.kind == 1 { "System.Type" } else { "System.Object" };
                IXamlTypeSystem::find_type(&*self.0, name).unwrap_or_else(XamlPseudoType::unknown)
            }
        }
    }
}

/// Builds the content of a place with the services it is given, or sets up an object from it.
pub(crate) type Build = Rc<dyn Fn(Option<Rc<dyn IServiceProvider>>, MarkupValue) -> XamlResult<MarkupValue>>;

/// Content that is built when .NET asks for it: a value of [`opaque`], which .NET holds.
struct Content(Build);

/// What a thread has of the types of .NET and of what it loaded. It is never freed: a thread that ends calls .NET no more.
struct Markup {
    types: Rc<ManagedTypes>,
    values: Rc<RuntimeTypeSystem>,
    back_end: Rc<dyn ForeignBackEnd>,
    /// The members this side calls by their names.
    members: RefCell<HashMap<(&'static str, &'static str, usize), isize>>,
    /// The last exception of .NET.
    thrown: RefCell<MarkupValue>,
    /// The documents of the classes objects asked for ([`documents_of`]), by the numbers of these.
    documents: RefCell<HashMap<isize, Rc<[Rc<Document>]>>>,
    /// The documents of the assemblies of these classes, by the numbers of the assemblies.
    listed: RefCell<HashMap<isize, Rc<[Listed]>>>,
    /// What an object of a class that is being made gets in place of the document of the class ([`of_class`]).
    instead: RefCell<Option<(isize, Build)>>,
}

/// Types of the assemblies the markup compiler looks for its types in.
const NEEDED: [&str; 6] = [
    "Avalonia.Controls.Control, Avalonia.Controls",
    "System.ComponentModel.TypeConverter, System.ComponentModel.TypeConverter",
    "System.ComponentModel.ISupportInitialize, System.ComponentModel.Primitives",
    "System.Windows.Input.ICommand, System.ObjectModel",
    "System.Xml.XmlException, System.Private.Xml",
    "System.Linq.Expressions.Expression, System.Linq.Expressions",
];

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
                members: RefCell::default(),
                thrown: RefCell::default(),
                documents: RefCell::default(),
                listed: RefCell::default(),
                instead: RefCell::default(),
            }));
            slot.set(Some(made));
            // Their assemblies may be used by nothing yet.
            for name in NEEDED {
                load_type(name);
            }
            made
        })
    })
}

const CONTENT: &str = "Avalonia.Markup.Xaml.XamlIl.Runtime.MarkupContent";

/// Keeps the builder of content until .NET releases its handle, and gives .NET a delegate of a type that calls it: the method `name` of the object
/// that has the handle.
pub(crate) fn content(build: Build, type_: &dyn IXamlType, name: &'static str) -> XamlResult<(FerroHandle, MarkupValue)> {
    let kept = opaque::insert(Content(build));
    let made = ask(CONTENT, ".ctor", &["System.Int64"], &[boxed(kept as i64)])?;
    Ok((kept, calling(type_, CONTENT, made, name, 1)?))
}

/// A delegate of a type that calls a method of an object, by the names of its class and its own and how many values it takes.
pub(crate) fn calling(type_: &dyn IXamlType, class: &'static str, made: MarkupValue, name: &'static str, count: usize) -> XamlResult<MarkupValue> {
    let method = boxed(ManagedMember(member(class, name, &[""; 2][..count])?));
    delegate(boxed(ManagedMember(ManagedType::number_of(type_))), made, method)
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
unsafe fn give(built: XamlResult<MarkupValue>, result: *mut ValueForm) -> FerroStatus {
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
fn lend(built: MarkupValue) -> ValueForm {
    let given = item(&built, &mut Vec::new());
    match built.as_ref().and_then(|value| value.downcast_ref::<MarkupObject>()) {
        Some(object) if built.as_ref().is_some_and(|value| Rc::strong_count(value) == 1) => {
            object.0.set(std::ptr::null_mut());
            given
        }
        // Somebody here has it too: .NET makes a handle for itself.
        Some(_) => same(built).map_or_else(|_| ValueForm::none(), lend),
        None => given,
    }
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
    let answer = ask("System.Convert", "ToInt32", &["System.Object"], &[answer])?;
    Ok(match from_markup_value::<i32>(&answer) {
        Some(1) => Info,
        Some(2) => Warning,
        Some(3) => Error,
        _ => Fatal,
    })
}

/// Loads documents, which may include each other: parses and resolves all, and builds the object of each, or sets up the one it is given. The
/// result is an array of the objects in their order.
///
/// `texts` are the name of the assembly of names without one, and for each document itself, its name in diagnostics and its address, none of
/// which has the U+001F between them. `given` are the delegate that is told what is found in the documents, whether bindings are compiled by
/// default, the design mode, whether the objects have their places in their documents, and for each document the services around it and the
/// object it sets up, or nothing for one that makes its own.
fn load(texts: &str, given: Vec<MarkupValue>) -> XamlResult<MarkupValue> {
    let mut texts = texts.split('\u{1f}');
    let mut text = || texts.next().filter(|text| !text.is_empty()).map(String::from);
    let mut given = given.into_iter();
    let handler = given.next().flatten();
    let mut is_set = || given.next().and_then(|value| from_markup_value::<bool>(&value)) == Some(true);
    let mut configuration = RuntimeXamlLoaderConfiguration::new();
    configuration.use_compiled_bindings_by_default = is_set();
    configuration.design_mode = is_set();
    configuration.set_create_source_info(is_set());
    if handler.is_some() {
        // A handler that throws ends the load.
        let tell = move |diagnostic: &RuntimeXamlDiagnostic| diagnose(&handler, diagnostic).unwrap_or(RuntimeXamlDiagnosticSeverity::Fatal);
        configuration.diagnostic_handler = Some(Rc::new(tell));
    }
    let (markup, local) = (markup(), text());
    let (mut documents, mut places) = (Vec::new(), Vec::new());
    while let Some(services) = given.next() {
        let root = given.next().flatten();
        let root_type = root.as_ref().map(|root| Types(markup.types.clone()).type_of(root));
        documents.push(ForeignDocument { xaml: ferro_markup(text().unwrap_or_default()), root_type, name: text(), base_uri: text() });
        places.push((services, root));
    }
    if texts.next().is_some() {
        return Err(XamlError::xml_exception("A document has the character U+001F, which no document can have.", 1, 1));
    }
    let group = group_of(documents, &configuration, local.as_deref())?;
    let mut built = Vec::new();
    for (index, (services, root)) in places.into_iter().enumerate() {
        built.push(match root {
            Some(root) => {
                let root = Some(root);
                group.populate(index, provider(services), &root)?;
                root
            }
            None => {
                let type_ = group.root_type(index)?;
                let populate = populating(&group, index, &services);
                match own_markup(&type_) {
                    Some(field) => replaced(populate, &*type_, &*field)?,
                    None => match of_class(populate, &*type_, services.clone())? {
                        None => group.build(index, provider(services))?,
                        made => made,
                    },
                }
            }
        });
    }
    same(objects(built))
}

/// Parses and resolves documents, where names without an assembly are of that of a name.
fn group_of(documents: Vec<ForeignDocument>, configuration: &RuntimeXamlLoaderConfiguration, local: Option<&str>) -> XamlResult<Rc<ForeignGroup>> {
    let markup = markup();
    markup.types.complete()?;
    let types: Rc<dyn IXamlTypeSystem> = markup.types.clone();
    Ok(Rc::new(ForeignGroup::new(&types, &markup.values, markup.back_end.clone(), documents, configuration, local)?))
}

/// The field of a class with markup of its own that takes another document in place of it.
fn own_markup(type_: &Rc<dyn IXamlType>) -> Option<Rc<dyn IXamlField>> {
    type_.fields().into_iter().find(|field| field.is_static() && field.name() == "!XamlIlPopulateOverride")
}

/// What sets up an object from a document of a group, with the services around that.
fn populating(group: &Rc<ForeignGroup>, index: usize, services: &MarkupValue) -> Build {
    let (group, services) = (group.clone(), services.clone());
    Rc::new(move |_, target| group.populate(index, provider(services.clone()), &target).map(|()| None))
}

/// Makes the object of a class that asks for the document of its name when it is made (`AvaloniaXamlLoader.Load(this)`), and gets another one
/// in place of it then ([`set_up`]), or afterwards where it did not ask. Nothing for a class without a document.
fn of_class(populate: Build, type_: &dyn IXamlType, services: MarkupValue) -> XamlResult<MarkupValue> {
    let Some(class) = markup().types.numbered(ManagedType::number_of(type_)) else { return Ok(None) };
    if documents_of(&class).len() == class.base().map_or(0, |base| documents_of(base).len()) {
        return Ok(None);
    }
    let before = markup().instead.replace(Some((class.number(), populate.clone())));
    let made = match type_.find_constructor(None) {
        Some(constructor) => new_object(&*constructor, &[]),
        None => new_object(&*type_.get_constructor(Some(&[markup().types.find_type("System.IServiceProvider").unwrap_or_else(XamlPseudoType::unknown)]))?, &[services]),
    };
    let is_left = markup().instead.replace(before).is_some();
    let made = made?;
    if is_left {
        populate(None, made.clone())?;
    }
    Ok(made)
}

fn new_object(constructor: &dyn IXamlConstructor, arguments: &[MarkupValue]) -> XamlResult<MarkupValue> {
    constructor.as_any().downcast_ref::<Constructor>().map_or(Ok(None), |constructor| constructor.invoke(arguments).map_err(thrown))
}

/// Makes the object of a class with markup of its own, compiled into it, which takes a document in place of that.
fn replaced(populate: Build, type_: &dyn IXamlType, field: &dyn IXamlField) -> XamlResult<MarkupValue> {
    let place = field.as_any().downcast_ref::<Field>().map_or(0, Field::number);
    let set = |action: MarkupValue| {
        ask("System.Reflection.FieldInfo", "SetValue", &["System.Object", "System.Object"], &[boxed(ManagedMember(place)), None, action])
    };
    let (kept, action) = content(populate, &*field.field_type(), "Populate")?;
    let made = set(action).and_then(|_| {
        let made = ask("System.Activator", "CreateInstance", &["System.Type"], &[boxed(ManagedMember(ManagedType::number_of(type_)))]);
        // The document is not for the next object of the class.
        set(None).and(made)
    });
    // The document goes now, not when .NET collects what called it.
    drop(opaque::take::<Content>(kept));
    made
}

// ---- the documents of classes ---------------------------------------------------------------------------------------

/// A document among the assets of an assembly, and the class it names, which is read when a class is looked for that no file before it is of.
struct Listed {
    address: Url,
    class: OnceCell<XamlResult<Option<String>>>,
}

impl Listed {
    /// Those of an assembly, which are listed once.
    fn of(number: isize, assembly: &str) -> Rc<[Self]> {
        let known = markup().listed.borrow().get(&number).cloned();
        known.unwrap_or_else(|| {
            let all: Rc<[Self]> = documents_in(assembly).into_iter().map(|address| Self { address, class: OnceCell::new() }).collect();
            markup().listed.borrow_mut().insert(number, all.clone());
            all
        })
    }

    /// Whether its file has the name of a class.
    fn is_named(&self, class: &str) -> bool {
        let path = self.address.path();
        let file = &path[path.rfind('/').map_or(0, |at| at + 1)..];
        file.rsplit_once('.').is_some_and(|(name, _)| name == class.rsplit('.').next().unwrap_or_default())
    }

    /// Whether it is that of a class. One that cannot be read is where its file has the name of the class, and says so when it is loaded.
    fn is_of(&self, class: &str) -> bool {
        match self.class.get_or_init(|| class_in(&document_at(&self.address).unwrap_or_default())) {
            Ok(named) => named.as_deref() == Some(class),
            Err(_) => self.is_named(class),
        }
    }
}

/// The document of a class (`x:Class`). It is read when an object of the class asks for it first, and what is kept of it sets up every one.
struct Document {
    class: Rc<ManagedType>,
    address: Url,
    content: OnceCell<Build>,
}

impl Document {
    /// That of a class, among the assets of its assembly.
    fn of(class: &Rc<ManagedType>) -> Option<Self> {
        let (number, assembly, name) = class.in_net()?;
        let all = Listed::of(number, assembly);
        // Most are in a file with the name of the class: the others are read only where none is.
        let found = all.iter().filter(|one| one.is_named(&name)).chain(all.iter()).find(|one| one.is_of(&name))?;
        Some(Self { class: class.clone(), address: found.address.clone(), content: OnceCell::new() })
    }

    /// What sets up an object of the class.
    fn content(&self) -> XamlResult<Build> {
        if let Some(known) = self.content.get() {
            return Ok(known.clone());
        }
        const CONFIGURATION: &str = "Avalonia.Markup.Xaml.RuntimeXamlLoaderConfiguration";
        let (number, assembly, _) = self.class.in_net().unwrap_or_default();
        // The assembly says whether its objects have their places in their documents.
        let of_net = ask(CONFIGURATION, ".ctor", &[], &[])?;
        ask(CONFIGURATION, "set_LocalAssembly", &[""], &[of_net.clone(), boxed(ManagedMember(number))])?;
        let has_places = ask(CONFIGURATION, "get_CreateSourceInfo", &[], &[of_net])?;
        let mut configuration = RuntimeXamlLoaderConfiguration::new();
        configuration.set_create_source_info(from_markup_value::<bool>(&has_places) == Some(true));
        let xaml = ferro_markup(document_at(&self.address).unwrap_or_default());
        let document = ForeignDocument { xaml, root_type: Some(self.class.clone()), name: None, base_uri: Some(self.address.to_string()) };
        let group = group_of(vec![document], &configuration, Some(assembly))?;
        let build: Build = Rc::new(move |services, target| group.populate(0, services, &target).map(|()| None));
        Ok(self.content.get_or_init(|| build).clone())
    }
}

/// The first tag of a document, as an element without content. `None` for a document with something before it that is neither a comment nor for a program.
fn first_tag(text: &str) -> Option<String> {
    let mut rest = text.trim_start();
    while let Some(end) = [("<?", "?>"), ("<!--", "-->")].into_iter().find_map(|(begin, end)| rest.starts_with(begin).then_some(end)) {
        rest = rest[rest.find(end)? + end.len()..].trim_start();
    }
    if rest.starts_with("<!") {
        return None;
    }
    let mut quote = None;
    let end = rest.find(|one: char| {
        match quote {
            Some(open) if open == one => quote = None,
            None if matches!(one, '"' | '\'') => quote = Some(one),
            _ => return quote.is_none() && one == '>',
        }
        false
    })?;
    Some(format!("{}/>", rest[..end].trim_end_matches('/')))
}

/// The class the root of a document names, for which nothing behind its tag is read.
fn class_in(text: &str) -> XamlResult<Option<String>> {
    let tag = first_tag(text);
    let root = XDocumentXamlParser::parse(tag.as_deref().unwrap_or(text), None)?.root()?;
    let Some(root) = root.cast::<XamlAstObjectNode>() else { return Ok(None) };
    let children = root.children.borrow();
    let is_class = |one: &Rc<XamlAstXmlDirective>| one.namespace.borrow().as_deref() == Some(XamlNamespaces::XAML2006) && *one.name.borrow() == "Class";
    let Some(class) = children.iter().filter_map(|child| child.cast::<XamlAstXmlDirective>()).find(is_class) else { return Ok(None) };
    let text = class.values.borrow().first().and_then(|value| value.cast::<XamlAstTextNode>());
    Ok(text.map(|text| text.text().trim().to_owned()))
}

/// The documents of the classes a class derives from, and its own behind them.
fn documents_of(class: &Rc<ManagedType>) -> Rc<[Rc<Document>]> {
    let known = markup().documents.borrow().get(&class.number()).cloned();
    known.unwrap_or_else(|| {
        let above = class.base().map_or_else(Rc::default, documents_of);
        let all = Document::of(class).map_or(above.clone(), |own| above.iter().cloned().chain([Rc::new(own)]).collect());
        markup().documents.borrow_mut().insert(class.number(), all.clone());
        all
    })
}

/// Sets up an object from the document of its class, for which its constructor asks. Where a class it derives from has one as well, the constructor
/// of that asked first. The result is whether there is one.
fn set_up(services: MarkupValue, root: MarkupValue) -> XamlResult<MarkupValue> {
    let markup = markup();
    let number = root.as_ref().and_then(|root| root.downcast_ref::<MarkupObject>()).map_or(0, |root| root.1);
    let all = markup.types.numbered(number).map_or_else(Rc::default, |class| documents_of(&class));
    let Some(last) = all.len().checked_sub(1) else { return Ok(boxed(false)) };
    let mut at = 0;
    if last > 0 {
        let asked = ask("Avalonia.Markup.Xaml.OwnMarkup", "Asked", &[""], std::slice::from_ref(&root))?;
        at = from_markup_value::<i32>(&asked).map_or(0, |asked| last.min(asked as usize));
    }
    let instead = if at == last { markup.instead.borrow_mut().take_if(|(class, _)| *class == number) } else { None };
    let populate = instead.map_or_else(|| all[at].content(), |(_, populate)| Ok(populate))?;
    populate(provider(services), root)?;
    Ok(boxed(true))
}

/// Builds content that was left for later, by its handle, or, with 0 for one, loads the documents `texts` has ([`load`]), or, without a text,
/// sets up an object from the document of its class ([`set_up`]). For content and for a class, `given` are the services and the object that is
/// set up, or nothing; the handles of all are this side's. The result is an object of .NET or a number, or the exception to throw when it fails.
/// On the thread the handle is from.
///
/// # Safety
/// `texts` has `length` bytes, or is null; `given` has `count` values, and `result` takes one.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_markup_build(
    content: FerroHandle, texts: *const c_char, length: i64, given: *const ValueForm, count: i32, result: *mut ValueForm,
) -> FerroStatus {
    // SAFETY: the caller's.
    let (text, given) = unsafe { (slice(texts.cast::<u8>(), length), slice(given, i64::from(count))) };
    let mut given: Vec<MarkupValue> = given.iter().map(|form| value(*form)).collect();
    let built = if content == 0 && !texts.is_null() {
        load(&String::from_utf8_lossy(text), given)
    } else {
        let (target, services) = (given.pop().flatten(), given.pop().flatten());
        if content == 0 {
            set_up(services, target)
        } else {
            let Ok(build) = opaque::with::<Content, Build>(content, |content| Ok(content.0.clone())) else { return FERRO_NOT_FOUND };
            build(provider(services), target)
        }
    };
    // SAFETY: the caller's.
    unsafe { give(built, result) }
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

    #[test]
    fn a_document_names_its_class_in_its_first_tag() {
        const NAMES: &str = "xmlns='https://github.com/avaloniaui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'";
        for (before, tag, class) in [
            ("", format!("<UserControl {NAMES} x:Class='Own.Card'>"), Some("Own.Card")),
            ("<?xml version='1.0'?>\n<!-- <Card x:Class='No'> -->\n", format!("<UserControl {NAMES}\n  Tag='a > b' x:Class=\" Own.Card \" >"), Some("Own.Card")),
            ("", format!("<UserControl {NAMES} Tag='x:Class'>"), None),
        ] {
            // What is behind the tag is not read, so nothing in it can be wrong.
            assert_eq!(class_in(&format!("{before}{tag}<TextBlock x:Class='No'></UserControl>")).ok().flatten().as_deref(), class);
        }
        assert_eq!(class_in(&format!("<UserControl {NAMES} x:Class='Own.Card' />")).ok().flatten().as_deref(), Some("Own.Card"));
        assert!(class_in("").is_err() && class_in("no document").is_err());
    }
}
