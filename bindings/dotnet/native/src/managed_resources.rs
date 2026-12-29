//! The resources and theme variants of .NET. FerroUI has the dictionaries, finds what they have, knows their owners and tells who uses
//! them when they change; .NET has the objects an application sees, and answers for the providers an application wrote ([`ResourceCalls`]).
//!
//! An object of .NET in a dictionary is a [`ManagedResource`]: .NET gets the object back, and FerroUI sees what it is there, for which
//! .NET is asked once, when FerroUI first uses the resource.

use crate::managed::{for_call, leaf, managed_of, Addresses, ManagedItem};
use crate::managed_binding::{FollowedForm, Reference};
use crate::managed_object::{Form, ManagedObject, ObjectData};
use crate::managed_styles::are_equal;
use crate::slots::{kind_of, kind_of_value, take, write_value};
use crate::store::{number_of as number_of_property, own_beside, taking};
use ferroui_base::controls::{
    element_answers_changed, element_answers_version, note_shared_answer, resource_answers_version, Classes, IDeferredContent, IResourceHost, IResourceNode, IResourceProvider, IThemeVariantProvider, ResourceDictionary, ResourceHostRef, ResourceKey, ResourceProvider, ResourceProviderImpl,
    ResourceValue, ResourcesChangedEventArgs,
};
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::data::{BindingBase, BindingPriority};
use ferroui_base::input::IInputManager;
use ferroui_base::language_binding::ClassesChange;
use ferroui_base::media::{IBrush, ITransform, MediaObjectExt};
use ferroui_base::metadata::{from_markup_value, IServiceProvider};
use ferroui_base::reactive::{IDisposable, Subscription, Disposable};
use ferroui_base::styling::{ControlTheme, Setter, SetterValue, StyleBase, StyleHostRef, Styles, ThemeVariant};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{AnyValue, BoxedValue, FerroLocator, FerroObject, FerroObjectImpl, FerroProperty, LocatorExtensions, Ref, StyledElement, TypeInfo, Upcast, WeakRef};
use ferroui_capi::{call, handle_of, shim, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_OK};
use ferroui_controls::{Application, IGlobalDataTemplates, IToolTipService, ToolTipService, TopLevel};
use ferroui_markup_xaml::converters::ColorToBrushConverter;
use ferroui_markup_xaml::data::ResourceAdapter;
use ferroui_markup_xaml::markup_extensions::DynamicResourceExtension;
use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::hash::{Hash, Hasher};
use std::rc::{Rc, Weak};

/// The key of a resource: a type, a text (UTF-8), or any other object of .NET with its hash code.
#[repr(C)]
pub struct KeyForm {
    pub class: *const TypeInfo,
    pub text: *const u8,
    pub length: i64,
    pub object: Form,
    pub hash: i32,
}

/// A resource. `what` is 0 for null, 1 for a value of the type of `kind` at `value`, 2 for an object only .NET knows, 3 for a text, 4 for a
/// handle of an object of FerroUI, 5 for the content of .NET that makes it (`kind` is 1 where all get the same), and 6 for a brush of one
/// color that does not change, with the color and the opacity; 7 for an element or the application by its weak handle, and 8 for an item of a
/// control, by the weak handle of that (`value`) and the place of the item (`second`). What .NET gave has its `object`, which .NET gets back.
/// Of the other numbers, 9 and 10 are answers of converters, 11 and 12 values of properties of FerroUI, and 13 to 16 the forms of markup.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ValueForm {
    pub object: Form,
    pub what: i32,
    pub kind: i32,
    pub value: u64,
    pub second: u64,
    pub third: u64,
    pub fourth: u64,
    pub text: *const u8,
    pub length: i64,
}

/// What .NET does for resources. An [`ObjectData`] is the object it is about.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ResourceCalls {
    /// Whether a provider of an application has resources.
    pub has: unsafe extern "C" fn(ObjectData) -> bool,
    /// Finds a resource of a provider of an application, for the number of a variant: whether it has one.
    pub find: unsafe extern "C" fn(ObjectData, *const KeyForm, i32, *mut ValueForm) -> bool,
    /// A provider of an application got an owner, or lost it.
    pub owned: unsafe extern "C" fn(ObjectData, *const ValueForm, bool),
    /// Makes a resource from its content: whether it could.
    pub build: unsafe extern "C" fn(*const Form, *mut ValueForm) -> bool,
    /// What a resource of .NET is for FerroUI: an object, a text, or null for nothing it knows. A theme of controls comes with the object .NET
    /// keeps for as long as FerroUI has a copy of it.
    pub native: unsafe extern "C" fn(*const Form, *mut ValueForm),
    /// Makes a resource a value of a property of .NET, by its number: 0 when it is none, 1 when it is one as it is, and 2 for the object
    /// written in its place.
    pub adapt: unsafe extern "C" fn(i32, *mut ValueForm) -> i32,
    /// Tells an object what it watches: the resources changed (1, with the number of the change), the variant (2), or the owner (4).
    pub told: unsafe extern "C" fn(ObjectData, i32, i32),
    /// Tells an owner that is no object of FerroUI that its resources changed.
    pub owner_told: unsafe extern "C" fn(*const Form, i32),
    /// Gives each object of a list a place, with the holder of the list: how many there are, and none of them where there is no room for all.
    pub each: unsafe extern "C" fn(*const Form, *mut Form, i32) -> i32,
}

const RESOURCES: i32 = 1;
const VARIANT: i32 = 2;
const OWNER: i32 = 4;

ferroui_base::ferro_thread_local! {
    static CALLS: Cell<Option<ResourceCalls>> = const { Cell::new(None) };
    /// What is watched for an object, by its address, with the kinds of it.
    static WATCHED: RefCell<Addresses<(i32, Vec<Subscription>)>> = RefCell::new(Addresses::default());
    /// The themes of .NET that FerroUI uses from a dictionary, with what .NET keeps for them.
    static USED: RefCell<Vec<(WeakRef<ControlTheme>, ManagedObject)>> = const { RefCell::new(Vec::new()) };
    /// The owners that are no objects of FerroUI, by the address of what they own.
    static OWNERS: RefCell<Addresses<Rc<ManagedOwner>>> = RefCell::new(Addresses::default());
    /// The application of .NET: its object, its resources and its styles, and what it watches.
    static OWN: RefCell<Own> = RefCell::new(Own::default());
    /// The variants .NET has numbers for, from 1 on.
    static VARIANTS: RefCell<Vec<ThemeVariant>> = RefCell::new(vec![ThemeVariant::default(), ThemeVariant::light(), ThemeVariant::dark()]);
    /// Keeps what .NET reads after a call until the next one.
    static LAST: RefCell<ResourceValue> = const { RefCell::new(None) };
    /// The keys .NET asks for, at the places it has with its strings and types, and what was answered for them.
    static KEYS: RefCell<Vec<Option<KnownKey>>> = const { RefCell::new(Vec::new()) };
    /// Counts the changes of the application and of its resources, which no element may hear of.
    static APPLICATIONS: Cell<u64> = const { Cell::new(0) };
    /// Counts the resources providers of applications gave.
    static GIVEN: Cell<u32> = const { Cell::new(0) };
    /// The answers .NET reads itself, once it asked for them.
    static SHARED_ANSWERS: OnceCell<&'static ResourceAnswers> = const { OnceCell::new() };
}

/// Sets what .NET does for resources. Once, before the first provider. UI thread only.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_resource_calls(calls: *const ResourceCalls) {
    // SAFETY: the caller's.
    CALLS.with(|slot| slot.set(Some(unsafe { *calls })));
}

fn data_of(object: &FerroObject) -> Option<(*mut c_void, ResourceCalls)> {
    Some((managed_of(object)?.0, for_call(CALLS.with(Cell::get))?))
}

// ---- keys and values --------------------------------------------------------------------------------------------------

/// A key that is an object of .NET: equal to another one when .NET says so.
struct ManagedKey {
    object: ManagedObject,
    hash: i32,
}

impl PartialEq for ManagedKey {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash && are_equal(&self.object, &other.object)
    }
}

impl Eq for ManagedKey {}

impl Hash for ManagedKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

/// # Safety
/// `text` has `length` bytes.
unsafe fn text_at<'a>(text: *const u8, length: i64) -> std::borrow::Cow<'a, str> {
    // SAFETY: the caller's.
    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text, length as usize) })
}

/// # Safety
/// `key` is a key, whose text and type live through the call.
unsafe fn key_of(key: *const KeyForm) -> ResourceKey {
    // SAFETY: the caller's; a type lives as long as the process.
    unsafe {
        let key = &*key;
        match key.class.as_ref::<'static>() {
            Some(class) => ResourceKey::Type(class),
            None if !key.text.is_null() => ResourceKey::from(&*text_at(key.text, key.length)),
            None => ResourceKey::object(ManagedKey { object: ManagedObject::new(key.object), hash: key.hash }),
        }
    }
}

/// A key .NET has the number of, and what the hosts of resources answered for it: as long as no resource changes, the question is one
/// look at them.
struct KnownKey {
    key: ResourceKey,
    /// The change of the resources the answers are from.
    version: u64,
    answers: Vec<Answer>,
    /// Whether .NET may know the place of an answer ([`ResourceAnswers`]).
    is_shared: bool,
    /// What follows the resource for a property and a variant: every element and every setter with that takes the same.
    followed: Vec<((*const FerroProperty, i32), Reference)>,
}

/// What a host has for a key and the number of a variant.
struct Answer {
    host: usize,
    variant: i32,
    found: Found,
    /// Whether it holds until a resource changes: not for one a provider of an application gave, which it may take back.
    is_kept: bool,
}

enum Found {
    Nothing,
    /// The resource is there, and is null.
    Null,
    /// The resource, which who has it keeps, and its form where every answer has the same: a handle is one for each.
    Value(Weak<dyn AnyValue>, Option<Box<ValueForm>>),
    /// A number, which nobody has to keep.
    Number(Box<ValueForm>),
}

impl Found {
    /// Gives .NET what was found: whether that is known still.
    fn give(&self, out: &mut ValueForm) -> i32 {
        match self {
            Found::Nothing => NOTHING,
            Found::Null => {
                *out = ValueForm::none();
                FOUND
            }
            Found::Value(value, Some(form)) if value.strong_count() > 0 => {
                *out = **form;
                FOUND
            }
            Found::Number(form) => {
                *out = **form;
                FOUND
            }
            Found::Value(value, _) => value.upgrade().map_or(UNKNOWN, |value| {
                *out = ValueForm::none();
                i32::from(write(&Some(value), out))
            }),
        }
    }

    /// The form both sides may read as long as the answer holds. A text is not among them: it is in the resource itself.
    fn form(&self) -> Option<&ValueForm> {
        match self {
            Found::Value(_, form) => form.as_deref().filter(|form| form.text.is_null()),
            Found::Number(form) => Some(form),
            Found::Nothing | Found::Null => None,
        }
    }
}

/// How many answers there is room for in the memory both sides read, a power of two.
const SHARED: usize = 4096;
const _: () = assert!(SHARED == 1 << (64 - 52), "`shared::resources::place_of` gives one of them");

/// What an element answered: it holds while `version` is that of [`ResourceAnswers`]. The question is `what` in the highest two bits, the number of
/// the key in the next thirty and that of the variant in the others.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ResourceAnswer {
    pub version: u64,
    pub object: u64,
    pub question: u64,
    /// The address of the [`ValueForm`] of the resource, or for [`THEIR_VARIANT`] the number of the variant and one.
    pub answer: u64,
}

/// What elements answered last, where .NET reads it without a call: the answer to a question is at one place only, which
/// `(object + question * 0x9E3779B97F4A7C15) * 0xD6E8FEB86659FD93` has in its highest twelve bits.
#[repr(C)]
pub struct ResourceAnswers {
    pub version: *const u64,
    pub answers: *mut ResourceAnswer,
}

/// The question for the variant of the theme an element has.
const THEIR_VARIANT: u64 = 1 << 62;

/// The answers of the elements of this thread. It has them as long as it is there. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_resource_answers() -> *const ResourceAnswers {
    let answers: &'static ResourceAnswers = SHARED_ANSWERS.with(|answers| {
        *answers.get_or_init(|| {
            // Without a write: memory nobody has used takes none.
            let layout = std::alloc::Layout::array::<ResourceAnswer>(SHARED).expect("the room for the answers");
            // SAFETY: the layout has a size, and an answer of zeros is one of no version.
            let answers: *mut ResourceAnswer = unsafe { std::alloc::alloc_zeroed(layout) }.cast();
            if answers.is_null() {
                std::alloc::handle_alloc_error(layout);
            }
            &*Box::leak(Box::new(ResourceAnswers { version: element_answers_version(), answers }))
        })
    });
    answers
}

/// Writes where .NET finds what an element answered.
fn share(object: *const FerroObject, question: u64, answer: u64) {
    let Some(shared) = SHARED_ANSWERS.with(|answers| answers.get().copied()) else { return };
    if let Some(element) = unsafe { object.as_ref() } {
        note_shared_answer(element);
    }
    let object = object as usize as u64;
    // SAFETY: both live as long as the program, the place is in the room, and only this thread uses them.
    unsafe { shared.answers.add(crate::shared::resources::place_of(object, question) as usize).write(ResourceAnswer { version: shared.version.read(), object, question, answer }) };
}

/// The host that is the application of .NET.
const APPLICATION: usize = 0;
/// How many answers there are for a key: more are those of hosts that come and go.
const ANSWERS: usize = 32;
/// How many a key has that follow it: more are those of a program that asks for another variant each time.
const FOLLOWED: usize = 8;
/// What a question is answered with: there is none, there is one, or it is not known without looking.
const NOTHING: i32 = 0;
const FOUND: i32 = 1;
const UNKNOWN: i32 = -1;
/// Where a question looks: in a dictionary without those in it, or in an element and what is around it.
const ITSELF: i32 = 0;
const AROUND: i32 = 3;

/// Gives a key the number `place`, which another one had before. .NET keeps the number with its string or its type. UI thread only.
///
/// # Safety
/// `key` is a key.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_resource_key(place: i32, key: *const KeyForm) {
    // SAFETY: the caller's.
    let key = unsafe { key_of(key) };
    // The same text, or an object that is equal: what was answered for it holds.
    if key_at(place).is_some_and(|known| known == key) {
        return;
    }
    let before = KEYS.with(|keys| {
        let (mut keys, place) = (keys.borrow_mut(), place as usize);
        if keys.len() <= place {
            keys.resize_with(place + 1, || None);
        }
        keys[place].replace(KnownKey { key, version: 0, answers: Vec::new(), is_shared: false, followed: Vec::new() })
    });
    if before.as_ref().is_some_and(|known| known.is_shared) {
        element_answers_changed();
    }
    // An object of .NET may be in it, and is told outside.
    drop(before);
}

/// The key with a number.
pub(crate) fn key_at(place: i32) -> Option<ResourceKey> {
    KEYS.with(|keys| Some(keys.borrow().get(place as usize)?.as_ref()?.key.clone()))
}

/// What of the classes of an element is another one in those with these numbers of texts.
pub(crate) fn change_of_classes(classes: &Classes, names: &[i32]) -> ClassesChange {
    KEYS.with(|keys| {
        let keys = keys.borrow();
        let text = |number: &i32| match &keys.get(*number as usize)?.as_ref()?.key {
            ResourceKey::String(text) => Some(&**text),
            _ => None,
        };
        // One that is no text is no class.
        classes.change_to(names.iter().map(|number| text(number).unwrap_or_default()))
    })
}

/// The number of the last change of a resource, or of what the application has. None where nothing is noted.
fn version() -> Option<u64> {
    resource_answers_version().map(|changes| changes.wrapping_add(APPLICATIONS.get() << 32))
}

/// The application answers in another way from now on.
fn forget_answers() {
    APPLICATIONS.set(APPLICATIONS.get().wrapping_add(1));
    element_answers_changed();
}

/// Whether two keys are one, without .NET: an object is only itself.
fn is_one_key(one: &ResourceKey, other: &ResourceKey) -> bool {
    match (one, other) {
        (ResourceKey::Object(one), ResourceKey::Object(other)) => Rc::ptr_eq(one, other),
        (one, other) => one == other,
    }
}

/// Notes what a host answered, unless a resource changed since `before`.
fn note(place: i32, key: &ResourceKey, before: Option<u64>, answer: Answer) {
    // While .NET was asked, the place may have got another key. To compare two objects runs what the application has written for that, which may look for a
    // resource itself: the list is free meanwhile, and what changed by it is seen below.
    let Some(there) = key_at(place).filter(|there| there == key) else { return };
    let Some(version) = version().filter(|version| before == Some(*version)) else { return };
    let before = KEYS.with(|keys| {
        let mut keys = keys.borrow_mut();
        let known = keys.get_mut(place as usize).and_then(Option::as_mut).filter(|known| is_one_key(&known.key, &there))?;
        let before = (known.version != version || known.answers.len() == ANSWERS).then(|| std::mem::take(&mut known.answers));
        if before.is_some() && std::mem::take(&mut known.is_shared) {
            element_answers_changed();
        }
        known.version = version;
        known.answers.push(answer);
        before
    });
    drop(before);
}

/// The form of a key, whose text lives as long as the key.
fn key_form(key: &ResourceKey) -> Option<KeyForm> {
    let none = KeyForm { class: std::ptr::null(), text: std::ptr::null(), length: 0, object: Form::default(), hash: 0 };
    Some(match key {
        ResourceKey::String(text) => KeyForm { text: text.as_ptr(), length: text.len() as i64, ..none },
        ResourceKey::Type(class) => KeyForm { class: *class, ..none },
        ResourceKey::Object(object) => {
            let known = (**object).as_any().downcast_ref::<ManagedKey>()?;
            KeyForm { object: known.object.form(), hash: known.hash, ..none }
        }
    })
}

/// An object of .NET as a resource.
struct ManagedResource {
    object: ManagedObject,
    /// What it is for FerroUI: none for something only .NET knows.
    native: OnceCell<Option<BoxedValue>>,
}

impl AnyValue for ManagedResource {
    fn any_value_held(&self) -> Option<&dyn Any> {
        let native = self.native.get_or_init(|| {
            let mut given = ValueForm::none();
            // SAFETY: .NET gave the function; both forms live through the call, and the text until the next one.
            let native = unsafe {
                (for_call(CALLS.with(Cell::get))?.native)(&self.object.form(), &mut given);
                value_of(&given)
            };
            if let Some(theme) = native.as_ref().filter(|_| given.object.number != 0).and_then(|native| native.downcast_ref::<Ref<ControlTheme>>()) {
                keep_used(theme, ManagedObject::new(given.object));
            }
            native
        });
        Some(native.as_ref().map_or(&self.object, |native| native.as_any()))
    }

    fn any_value_eq(&self, other: &dyn AnyValue) -> bool {
        if let Some(asked) = other.downcast_ref::<Asked>().filter(|asked| !asked.for_list) {
            asked.object.replace(self.object.clone());
            return true;
        }
        managed_object(other).is_some_and(|other| other == self.object)
    }

    fn any_value_type_name(&self) -> &'static str {
        "ManagedResource"
    }
}

/// Has .NET keep a theme as long as somebody beside it has the theme: an element, a frame, or a dictionary.
fn keep_used(theme: &Ref<ControlTheme>, object: ManagedObject) {
    let before = USED.with(|used| {
        let mut used = used.borrow_mut();
        // Those nobody uses any more go before the list takes more room. One handle is that of .NET, and one is the one asked here.
        let before = if used.len() == used.capacity() { std::mem::take(&mut *used) } else { Vec::new() };
        let (kept, before): (Vec<_>, Vec<_>) = before.into_iter().partition(|(theme, _)| theme.upgrade().is_some_and(|theme| theme.has_more_handles_than(2)));
        used.extend(kept);
        used.push((theme.downgrade(), object));
        before
    });
    drop(before);
}

/// Asks a value for its object of .NET, or for the list it is in, by being compared with it: every value says no, and a [`ManagedResource`] and a
/// [`ManagedEntry`] give it.
#[derive(Default)]
struct Asked {
    object: RefCell<ManagedObject>,
    for_list: bool,
}

impl PartialEq for Asked {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

impl Asked {
    fn of(value: &dyn AnyValue, for_list: bool) -> Option<ManagedObject> {
        let asked = Self { for_list, ..Self::default() };
        value.value_eq(&asked).then(|| asked.object.take())
    }
}

/// The object of .NET a value is.
pub(crate) fn managed_object(value: &dyn AnyValue) -> Option<ManagedObject> {
    Asked::of(value, false).or_else(|| value.downcast_ref::<ManagedObject>().cloned())
}

/// An object in a list of .NET. It is that object for FerroUI, and knows the list, which .NET gets back for all of them ([`write()`]).
struct ManagedEntry {
    object: ManagedObject,
    list: ManagedObject,
}

impl AnyValue for ManagedEntry {
    fn any_value_held(&self) -> Option<&dyn Any> {
        Some(&self.object)
    }

    fn any_value_eq(&self, other: &dyn AnyValue) -> bool {
        if let Some(asked) = other.downcast_ref::<Asked>() {
            asked.object.replace(if asked.for_list { self.list.clone() } else { self.object.clone() });
            return true;
        }
        managed_object(other).is_some_and(|other| other == self.object)
    }

    fn any_value_type_name(&self) -> &'static str {
        "ManagedEntry"
    }
}

/// Reads a list into as much room as it needs: `read` answers how many there are, and gives them where there is room for all. A list may have more of them each
/// time it is read.
fn read_all(mut read: impl FnMut(&mut [Form]) -> usize) -> Vec<Form> {
    let mut forms = vec![Form::default(); 4];
    loop {
        let count = read(&mut forms);
        if count <= forms.len() {
            forms.truncate(count);
            return forms;
        }
        forms.resize(count.max(forms.len() * 2), Form::default());
    }
}

/// A list of .NET as the values in it, where FerroUI has such a list.
pub(crate) fn entries_of(list: ManagedObject) -> BoxedValue {
    let forms = for_call(CALLS.with(Cell::get)).map_or_else(Vec::new, |calls| {
        // SAFETY: .NET gave the function, and there is room for as many as it is told.
        read_all(|forms| unsafe { (calls.each)(&list.form(), forms.as_mut_ptr(), forms.len() as i32) } as usize)
    });
    let entries = forms.into_iter().filter(|form| form.number != 0);
    Rc::new(Some(entries.map(|form| Rc::new(ManagedEntry { object: ManagedObject::new(form), list: list.clone() }) as BoxedValue).collect::<Vec<_>>()))
}

impl ValueForm {
    pub(crate) fn none() -> Self {
        Self { object: Form::default(), what: 0, kind: 0, value: 0, second: 0, third: 0, fourth: 0, text: std::ptr::null(), length: 0 }
    }
}

/// The value of a form; none for null.
///
/// # Safety
/// The form is one `what` says, and its text lives through the call.
pub(crate) unsafe fn value_of(form: &ValueForm) -> ResourceValue {
    let place: *const c_void = std::ptr::addr_of!(form.value).cast();
    match form.what {
        // SAFETY: the caller's; the property matters for an enumeration only, which is none of them.
        1 => {
            let plain = unsafe { take(StyledElement::data_context_property().as_property(), form.kind as u32, place) };
            if form.object.number == 0 {
                return plain;
            }
            Some(Rc::new(ManagedResource { object: ManagedObject::new(form.object), native: OnceCell::from(plain) }))
        }
        2 => Some(Rc::new(ManagedResource { object: ManagedObject::new(form.object), native: OnceCell::new() })),
        // SAFETY: the caller's.
        3 => Some(Rc::new(unsafe { text_at(form.text, form.length) }.into_owned())),
        4 => {
            let object = object_of(form.value)?;
            Some(match object.cast::<ControlTheme>() {
                Some(theme) => Rc::new(theme),
                None => Rc::new(object),
            })
        }
        _ => None,
    }
}

/// [`write()`] for a value nothing else keeps: its text lies there until the next one is written.
pub(crate) fn write_kept(value: ResourceValue, out: &mut ValueForm) -> bool {
    let is_written = write(&value, out);
    let before = LAST.with(|last| last.replace(value));
    drop(before);
    is_written
}

/// Writes a transform for .NET: its object, or for one that has none the text of its matrix, which .NET reads one from.
pub(crate) fn write_transform(transform: Option<&dyn ITransform>, out: &mut ValueForm) -> bool {
    let Some(transform) = transform else { return true };
    if let Some(handle) = transform.as_object().and_then(|object| handle_of(object.to_ref())) {
        (out.what, out.value) = (4, handle);
        return true;
    }
    let m = transform.value();
    write_kept(Some(Rc::new(format!("matrix({},{},{},{},{},{})", m.m11, m.m12, m.m21, m.m22, m.m31, m.m32))), out)
}

/// Writes a resource for .NET: whether it has a form there.
pub(crate) fn write(value: &ResourceValue, out: &mut ValueForm) -> bool {
    let Some(value) = value else { return true };
    let place: *mut c_void = std::ptr::addr_of_mut!(out.value).cast();
    if let Some(object) = managed_object(&**value) {
        (out.what, out.object) = (2, object.form());
        return true;
    }
    if let Some(item) = value.downcast_ref::<ManagedItem>() {
        let Some(place) = item.place_now() else { return false };
        (out.what, out.value, out.second) = (8, item.owner_data() as u64, i64::from(place) as u64);
        return true;
    }
    let kind = kind_of_value(&**value);
    if kind != 0 {
        (out.what, out.kind) = (1, kind as i32);
        // SAFETY: four numbers have room for a value of every kind.
        return unsafe { write_value(kind, value.as_any(), place) };
    }
    if let Some(text) = value.downcast_ref::<String>() {
        (out.what, out.text, out.length) = (3, text.as_ptr(), text.len() as i64);
        return true;
    }
    let brush = value.downcast_ref::<Rc<dyn IBrush>>().cloned().or_else(|| value.downcast_ref::<Option<Rc<dyn IBrush>>>().cloned().flatten());
    let object = brush.as_ref().and_then(|brush| brush.as_object().map(|object| object.to_ref())).or_else(|| ValueTypes::as_object(&**value));
    if let Some(handle) = object.and_then(handle_of) {
        (out.what, out.value) = (4, handle);
        return true;
    }
    if let Some(solid) = brush.as_ref().and_then(|brush| brush.as_solid_color_brush().map(|solid| (solid.color(), brush.opacity()))) {
        (out.what, out.value, out.second) = (6, u64::from(solid.0.to_uint32()), solid.1.to_bits());
        return true;
    }
    let entries = value.downcast_ref::<Vec<BoxedValue>>().or_else(|| value.downcast_ref::<Option<Vec<BoxedValue>>>()?.as_ref());
    if let Some(list) = entries.and_then(|entries| Asked::of(&**entries.first()?, true)) {
        (out.what, out.object) = (2, list.form());
        return true;
    }
    false
}

/// The content of .NET that makes a resource.
struct ManagedContent(ManagedObject);

impl IDeferredContent for ManagedContent {
    fn build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
        let mut made = ValueForm::none();
        // SAFETY: .NET gave the function; both forms live through the call, and the text until the next one.
        unsafe {
            (for_call(CALLS.with(Cell::get))?.build)(&self.0.form(), &mut made);
            value_of(&made)
        }
    }
}

// ---- variants of the theme --------------------------------------------------------------------------------------------

fn variant_at(number: i32) -> Option<ThemeVariant> {
    let at = usize::try_from(number).ok()?.checked_sub(1)?;
    VARIANTS.with(|variants| variants.borrow().get(at).cloned())
}

/// Whether two variants find the same resources ([`ThemeVariant::finds_the_same`]), without .NET: not known where both have an object as their key, as
/// .NET says whether two of its objects are equal.
fn are_the_same(one: &ThemeVariant, other: &ThemeVariant) -> Option<bool> {
    let is_one_key = match (one.key(), other.key()) {
        (ResourceKey::Object(_), ResourceKey::Object(_)) => return None,
        (ResourceKey::Object(_), _) | (_, ResourceKey::Object(_)) => false,
        (one, other) => one == other,
    };
    match (one.inherit_variant(), other.inherit_variant()) {
        _ if !is_one_key => Some(false),
        (Some(one), Some(other)) => are_the_same(&one, &other),
        (one, other) => Some(one.is_none() && other.is_none()),
    }
}

/// The number a variant has already, as far as that is known without .NET. An element has the very variant that got a number, as a rule, so that one is
/// looked for first, by its address.
fn number_known(variant: &ThemeVariant) -> Option<i32> {
    VARIANTS.with(|variants| {
        let variants = variants.borrow();
        if let Some(at) = variants.iter().position(|known| std::ptr::eq(known.key(), variant.key())) {
            return Some(at as i32 + 1);
        }
        for (at, known) in variants.iter().enumerate() {
            match are_the_same(known, variant) {
                Some(false) => {}
                answer => return answer.map(|_| at as i32 + 1),
            }
        }
        None
    })
}

/// The number of a variant, a new one where no other finds the same. .NET may be asked for that.
pub(crate) fn number_of(variant: Option<&ThemeVariant>) -> i32 {
    let Some(variant) = variant else { return 0 };
    if let Some(number) = number_known(variant) {
        return number;
    }
    // One after the other, and the list is free meanwhile: what .NET runs to compare two objects may make a variant.
    let mut number = 1;
    while let Some(known) = variant_at(number) {
        if known.finds_the_same(variant) {
            return number;
        }
        number += 1;
    }
    VARIANTS.with(|variants| variants.borrow_mut().push(variant.clone()));
    number
}

/// The number of the variant of the theme with the number of a key, made from the one with the number `inherited` (0 for none) when it is
/// new. The default one is 1, the light one 2, and the dark one 3. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_variant(inherited: i32, key: i32) -> i32 {
    let Some(key) = key_at(key) else { return 0 };
    let mut number = 0;
    call(|| number = number_of(Some(&ThemeVariant::new(key, variant_at(inherited)))));
    number
}

/// The key of a variant, and the number of the one it inherits from. UI thread only.
///
/// # Safety
/// `key` takes the key, whose text lives as long as the program.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_variant_key(number: i32, key: *mut KeyForm) -> i32 {
    let Some(variant) = variant_at(number) else { return 0 };
    if let Some(form) = key_form(variant.key()) {
        // SAFETY: the caller's.
        unsafe { key.write(form) };
    }
    number_of(variant.inherit_variant().as_ref())
}

/// The variant an element or the application has now, 0 for none, and -1 where [`ferro_avalonia_variant_find`] has to look. It calls nothing of .NET.
/// UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_variant_of(object: *const FerroObject) -> i32 {
    let _leaf = leaf();
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    let own = application_of(object);
    let known = own.as_ref().map_or(object, |application| (**application).upcast()).with_value(ThemeVariant::actual_theme_variant_property(), |variant| variant.as_ref().map_or(Some(0), number_known));
    let Some(number) = known else { return UNKNOWN };
    if own.is_none() {
        share(object, THEIR_VARIANT, number as u64 + 1);
    }
    number
}

/// The same where the variant has no number yet, or .NET has to say whether it is equal to one that has. The leaf knows it from then on, where it is a new
/// one. UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_variant_find(object: *const FerroObject) -> i32 {
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    let mut number = 0;
    call(|| {
        let own = application_of(object);
        number = number_of(own.as_ref().map_or(object, |application| (**application).upcast()).get_value(ThemeVariant::actual_theme_variant_property()).as_ref());
    });
    number
}

fn variant_in(application: &Application) -> Option<ThemeVariant> {
    if application.actual_theme_variant().is_none() {
        ThemeVariant::update_actual_theme_variant(application.upcast());
    }
    application.actual_theme_variant()
}

/// Asks for a variant for an element and what is in it, or for the application; 0 for the one around it. UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_variant_request(object: *const FerroObject, number: i32) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    let wanted = variant_at(number).unwrap_or_default();
    call(|| match application_of(object) {
        Some(application) => application.set_requested_theme_variant(Some(wanted)),
        None => {
            let place = ThemeVariant::requested_theme_variant_property();
            taking(object, place.as_property(), || object.set_value(place, Some(wanted)));
        }
    })
}

// ---- the application --------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Own {
    object: Option<WeakRef<FerroObject>>,
    resources: Option<Ref<ResourceDictionary>>,
    styles: Option<Ref<Styles>>,
    watched: i32,
    subscriptions: Vec<Subscription>,
}

/// The application of FerroUI that stands for one of .NET: the one that runs for the one .NET has now, and else its own.
pub(crate) fn application_of(object: &FerroObject) -> Option<Ref<Application>> {
    let own = object.downcast_ref::<Application>()?;
    Some(Application::current().filter(|_| is_own(object)).unwrap_or_else(|| own.to_ref()))
}

fn own_application() -> Option<Ref<Application>> {
    let object = OWN.with(|own| own.borrow().object.as_ref().and_then(WeakRef::upgrade))?;
    application_of(&object)
}

/// The application of FerroUI that runs has the data templates of the one of .NET, whose own are what .NET says. Without one that runs its
/// services would not say where the templates are.
pub(crate) fn share_templates(object: &FerroObject) {
    let Some(own) = object.downcast_ref::<Application>().filter(|own| own.is_data_templates_initialized()) else { return };
    match Application::current() {
        Some(application) if is_own(object) && !std::ptr::eq(&*application, own) => {
            application.data_templates().clear();
            application.data_templates().add_range(own.data_templates().snapshot().iter().cloned());
        }
        Some(_) => {}
        None => {
            FerroLocator::current_mutable().bind::<dyn IGlobalDataTemplates>().to_constant(own.as_global_data_templates());
        }
    }
}

fn is_own(object: &FerroObject) -> bool {
    OWN.with(|own| own.borrow().object.as_ref().and_then(WeakRef::upgrade).is_some_and(|known| std::ptr::eq(&*known, object)))
}

/// The name an application of .NET has until somebody gives it another one.
const NAME: &str = "Avalonia Application";

/// The tool tips of an application begin with it: its first one comes after its delay, however lately the application before closed one.
fn begin_tool_tips() {
    if let Some(before) = FerroLocator::current().get_service::<dyn IToolTipService>() {
        if let Some(service) = before.as_tool_tip_service() {
            service.dispose();
        }
    }
    if let Some(input) = FerroLocator::current().get_service::<dyn IInputManager>() {
        FerroLocator::current_mutable().bind::<dyn IToolTipService>().to_constant(ToolTipService::new(&input));
    }
}

/// Takes an object .NET made as the application; what the one before it had goes. It has a variant and a name from then on.
pub(crate) fn begin(object: &FerroObject) {
    forget_answers();
    let before = OWN.with(|own| own.replace(Own { object: Some(object.to_weak()), ..Own::default() }));
    let own = object.downcast_ref::<Application>();
    if let Some(own) = own {
        own.set_name(Some(NAME.to_string()));
    }
    let Some(application) = Application::current() else {
        // The templates of the application before go with it, where its host stands for all of them.
        if let Some(own) = own {
            FerroLocator::current_mutable().bind::<dyn IGlobalDataTemplates>().to_constant(own.as_global_data_templates());
            variant_in(own);
        }
        return;
    };
    application.data_templates().clear();
    if before.resources.is_some() {
        application.set_resources(ResourceDictionary::new());
    }
    if let Some(styles) = before.styles {
        application.styles().remove(styles);
    }
    application.set_requested_theme_variant(Some(ThemeVariant::default()));
    application.set_name(Some(NAME.to_string()));
    begin_tool_tips();
    drop(before.subscriptions);
    variant_in(&application);
    if let Some(application) = application_of(object) {
        watch_application(object, &application, 0);
    }
}

/// Makes the styles of an application of .NET, which come after those of a theme FerroUI is configured with. Once for each application.
pub(crate) fn make_styles(object: &FerroObject, application: &Application) -> Ref<Styles> {
    let styles = Styles::new();
    if is_own(object) {
        OWN.with(|own| own.borrow_mut().styles = Some(styles.clone()));
    }
    application.styles().add(styles.clone());
    styles
}

/// Gives the application of FerroUI that runs now what the one of .NET has: it began after that, or its styles were cleared for another
/// theme.
pub(crate) fn adopt() {
    forget_answers();
    let Some(application) = Application::current() else { return };
    let (object, resources, styles, watched) = OWN.with(|own| {
        let own = own.borrow();
        (own.object.as_ref().and_then(WeakRef::upgrade), own.resources.clone(), own.styles.clone(), own.watched)
    });
    if let Some(resources) = resources.filter(|resources| !resources.ptr_eq(&application.resources())) {
        if let Some(owner) = resources.owner() {
            resources.remove_owner(&owner);
        }
        application.set_resources(resources);
    }
    if let Some(own) = &object {
        share_templates(own);
    }
    if let Some(styles) = styles {
        let owner = styles.owner();
        if owner != Some(ResourceHostRef::Other(application.as_resource_host())) {
            if let Some(own) = object.as_ref().and_then(|object| object.cast::<Application>()) {
                own.styles().remove(styles.clone());
            }
            application.styles().add(styles);
        }
    }
    if let Some(own) = object.as_ref().and_then(|object| object.cast::<Application>()).filter(|own| !own.ptr_eq(&application)) {
        application.set_name(own.name());
    }
    if let Some(wanted) = object.as_ref().and_then(|object| object.cast::<Application>()).and_then(|own| own.requested_theme_variant()).filter(|wanted| *wanted != ThemeVariant::default()) {
        application.set_requested_theme_variant(Some(wanted));
    }
    if let Some(object) = object {
        watch_application(&object, &application, watched);
    }
}

/// Gives an element, a style, a list of styles or the application its dictionary. UI thread only.
///
/// # Safety
/// `owner` is the address of one of them.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_resources_set(owner: *const FerroObject, dictionary: FerroHandle) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let owner = unsafe { &*owner };
    let Some(dictionary) = object_of(dictionary).and_then(|object| object.cast::<ResourceDictionary>()) else { return FERRO_BAD_HANDLE };
    call(|| {
        if let Some(element) = owner.downcast_ref::<StyledElement>() {
            element.set_resources(dictionary);
        } else if let Some(styles) = owner.downcast_ref::<Styles>() {
            // What a theme of FerroUI has itself stays in it, and is asked after what a program gives it.
            let of_theme = (!std::ptr::eq(owner.get_type(), Styles::TYPE)).then(|| styles.resources()).filter(|known| managed_of((**known).upcast()).is_none());
            styles.set_resources(dictionary);
            if let Some(of_theme) = of_theme {
                let own = Styles::new();
                own.set_resources(of_theme);
                styles.insert(0, own);
            }
        } else if let Some(style) = owner.downcast_ref::<StyleBase>() {
            style.set_resources(dictionary);
        } else if owner.is::<Application>() {
            // Of several the one that is given something last is the one that runs.
            if !is_own(owner) {
                begin(owner);
            }
            OWN.with(|own| own.borrow_mut().resources = Some(dictionary.clone()));
            if let Some(application) = application_of(owner) {
                application.set_resources(dictionary);
            }
        }
    })
}

// ---- owners -----------------------------------------------------------------------------------------------------------

/// An owner of resources that is no object of FerroUI.
struct ManagedOwner {
    object: ManagedObject,
    changed: HandlerList<dyn Fn(&ResourcesChangedEventArgs)>,
}

impl IResourceNode for ManagedOwner {
    fn has_resources(&self) -> bool {
        false
    }

    fn try_get_resource(&self, _: &ResourceKey, _: Option<&ThemeVariant>) -> Option<ResourceValue> {
        None
    }
}

impl IResourceHost for ManagedOwner {
    fn resources_changed(&self, handler: Rc<dyn Fn(&ResourcesChangedEventArgs)>) -> Rc<dyn IDisposable> {
        self.changed.add(handler);
        Disposable::empty()
    }

    fn notify_hosted_resources_changed(&self, e: ResourcesChangedEventArgs) {
        if let Some(calls) = for_call(CALLS.with(Cell::get)) {
            // SAFETY: .NET gave the function; the form lives through the call.
            unsafe { (calls.owner_told)(&self.object.form(), e.sequence_number) };
        }
        for (_, handler) in self.changed.snapshot().iter() {
            handler(&e);
        }
    }
}

/// An owner as .NET knows it: an element or the application, or an object of .NET.
fn owner_form(owner: Option<&ResourceHostRef>) -> ValueForm {
    let object = match owner {
        None => return ValueForm::none(),
        Some(ResourceHostRef::Element(element)) => Some(element.clone().upcast()),
        Some(ResourceHostRef::Other(host)) => {
            let address = Rc::as_ptr(host).cast::<()>();
            let known = OWNERS.with(|owners| owners.borrow().values().find(|known| Rc::as_ptr(known).cast::<()>() == address).map(|known| known.object.form()));
            if let Some(object) = known {
                return ValueForm { what: 2, object, ..ValueForm::none() };
            }
            // The application of FerroUI stands for the one of .NET.
            OWN.with(|own| own.borrow().object.as_ref().and_then(WeakRef::upgrade))
        }
    };
    let data = object.and_then(|object| managed_of(&object));
    data.map_or(ValueForm::none(), |(data, _)| ValueForm { what: 7, value: data as usize as u64, ..ValueForm::none() })
}

pub(crate) fn provider_of(object: &FerroObject) -> Option<Rc<dyn IResourceProvider>> {
    let object = object.to_ref();
    if let Some(provider) = object.cast::<ResourceProvider>() {
        return Some(provider.into());
    }
    if std::ptr::eq(object.get_type(), Styles::TYPE) {
        return object.cast::<Styles>().map(Into::into);
    }
    match object.cast::<StyleBase>() {
        Some(style) => Some(style.into()),
        // A theme has more than the resources of its list.
        None => from_markup_value(&Some(Rc::new(object))),
    }
}

/// The owner of a provider, a style or a list of styles. One that includes a document is asked by what the document has, which is loaded for
/// that. UI thread only.
///
/// # Safety
/// `provider` is the address of one of them, and `owner` takes the owner.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_provider_owner(provider: *const FerroObject, owner: *mut ValueForm) {
    // SAFETY: the caller's.
    let known = provider_of(unsafe { &*provider }).and_then(|provider| provider.owner());
    // SAFETY: the caller's.
    unsafe { owner.write(owner_form(known.as_ref())) };
}

/// Gives a provider, a style or a list of styles an owner, or takes the one it has. The owner is an object of FerroUI by its address, or
/// another one of .NET. UI thread only.
///
/// # Safety
/// The addresses are those of objects; `host` is null for an owner that is none, and `owner` is the object .NET keeps then.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_provider_own(provider: *const FerroObject, host: *const FerroObject, owner: *const Form, is_added: bool) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let (object, host, owner) = unsafe { (&*provider, host.as_ref(), *owner) };
    let address = std::ptr::from_ref(object) as usize;
    let Some(provider) = provider_of(object) else { return FERRO_BAD_HANDLE };
    call(|| {
        let now = provider.owner();
        if !is_added {
            if let Some(now) = now {
                provider.remove_owner(&now);
            }
            let before = OWNERS.with(|owners| owners.borrow_mut().remove(&address));
            drop(before);
            return;
        }
        let wanted = match host {
            Some(host) => match host.downcast_ref::<StyledElement>() {
                Some(element) => ResourceHostRef::Element(element.to_ref()),
                None => match application_of(host) {
                    Some(application) => ResourceHostRef::Other(application.as_resource_host()),
                    None => return,
                },
            },
            None => {
                let made = Rc::new(ManagedOwner { object: ManagedObject::new(owner), changed: HandlerList::new() });
                // FerroUI knows an owner weakly: what it owns keeps it, once there is no other.
                if now.is_none() {
                    crate::records::hold(object);
                    OWNERS.with(|owners| owners.borrow_mut().insert(address, made.clone()));
                }
                ResourceHostRef::Other(made)
            }
        };
        if now.as_ref() != Some(&wanted) {
            provider.add_owner(&wanted);
        }
    })
}

// ---- providers of applications ----------------------------------------------------------------------------------------

/// A provider an application wrote.
#[repr(C)]
pub struct ManagedProvider {
    base: ResourceProvider,
}

ferroui_base::ferro_class!(ManagedProvider: ResourceProvider);
ferroui_base::ferro_class_info!(ManagedProvider { new: ManagedProvider::new });

impl FerroObjectImpl for ManagedProvider {}

impl ManagedProvider {
    fn new() -> Ref<Self> {
        ferroui_base::instantiate(Self { base: ResourceProvider::construct() })
    }

    fn own(&self, owner: &ResourceHostRef, is_owned: bool) {
        if let Some((data, calls)) = data_of(self.upcast()) {
            // SAFETY: .NET gave the function and the data; the form lives through the call.
            unsafe { (calls.owned)(data, &owner_form(Some(owner)), is_owned) };
        }
        if self.has_resources() {
            owner.notify_hosted_resources_changed(ResourcesChangedEventArgs::create());
        }
    }
}

impl ResourceProviderImpl for ManagedProvider {
    fn has_resources(this: &Self) -> bool {
        // SAFETY: .NET gave the function and the data.
        data_of(this.upcast()).is_some_and(|(data, calls)| unsafe { (calls.has)(data) })
    }

    fn try_get_resource(this: &Self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        let ((data, calls), key) = (data_of(this.upcast())?, key_form(key)?);
        let mut found = ValueForm::none();
        // SAFETY: .NET gave the function and the data; both forms live through the call, and the text until the next one.
        let given = unsafe { (calls.find)(data, &key, number_of(theme), &mut found).then(|| value_of(&found)) };
        GIVEN.set(GIVEN.get().wrapping_add(u32::from(given.is_some())));
        given
    }

    fn on_add_owner(this: &Self, owner: &ResourceHostRef) {
        this.own(owner, true);
    }

    fn on_remove_owner(this: &Self, owner: &ResourceHostRef) {
        this.own(owner, false);
    }
}

// ---- dictionaries -----------------------------------------------------------------------------------------------------

/// Puts a resource into a dictionary for the number of a key, in the place of the one there unless `is_new`, for which a key that is there
/// already is no valid argument. UI thread only.
///
/// # Safety
/// `dictionary` is the address of one, and the form is what it says.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_dictionary_put(dictionary: *const FerroObject, key: i32, value: *const ValueForm, is_new: bool) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let Some(dictionary) = (unsafe { &*dictionary }).downcast_ref::<ResourceDictionary>() else { return FERRO_BAD_HANDLE };
    shim::run(|| {
        // SAFETY: the caller's.
        let (Some(key), form) = (key_at(key), unsafe { &*value }) else { return Ok(()) };
        if is_new && dictionary.contains_key(&key) {
            let name = match &key {
                ResourceKey::String(name) => &**name,
                ResourceKey::Type(class) => class.name(),
                ResourceKey::Object(_) => "(an object)",
            };
            return Err(shim::failed_as(FERRO_INVALID_ARGUMENT, &format!("An item with the same key has already been added. Key: {name}")));
        }
        // SAFETY: the caller's.
        let value = unsafe { value_of(form) };
        if form.what != 5 {
            if is_new {
                dictionary.add(key, value);
            } else {
                dictionary.set(key, value);
            }
            return Ok(());
        }
        let content = Rc::new(ManagedContent(ManagedObject::new(form.object)));
        if !is_new {
            dictionary.remove(&key);
        }
        if form.kind != 0 {
            dictionary.add_deferred(key, content);
        } else {
            dictionary.add_not_shared_deferred(key, content);
        }
        Ok(())
    })
}

/// Whether a dictionary has a key of its own, by the number of the key, whose resource it no longer has after that when `is_removed`. UI
/// thread only.
///
/// # Safety
/// `dictionary` is the address of one.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_dictionary_ask(dictionary: *const FerroObject, is_removed: bool, key: i32) -> bool {
    // SAFETY: the caller's.
    let Some(dictionary) = (unsafe { &*dictionary }).downcast_ref::<ResourceDictionary>() else { return false };
    let mut has = false;
    call(|| has = key_at(key).is_some_and(|key| if is_removed { dictionary.remove(&key) } else { dictionary.contains_key(&key) }));
    has
}

/// Writes the keys of a dictionary, where there is room for them, and says how many there are. Their texts live until it changes. UI thread
/// only.
///
/// # Safety
/// `dictionary` is the address of one, and `keys` has room for `room` of them.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_dictionary_keys(dictionary: *const FerroObject, keys: *mut KeyForm, room: i32) -> i32 {
    // SAFETY: the caller's.
    let Some(dictionary) = (unsafe { &*dictionary }).downcast_ref::<ResourceDictionary>() else { return 0 };
    let known: Vec<KeyForm> = dictionary.keys().iter().filter_map(key_form).collect();
    let count = known.len();
    if count <= room as usize {
        for (at, key) in known.into_iter().enumerate() {
            // SAFETY: the caller's.
            unsafe { keys.add(at).write(key) };
        }
    }
    count as i32
}

/// A provider as the dictionary of a variant.
struct OfVariant {
    provider: Rc<dyn IResourceProvider>,
    key: RefCell<Option<ThemeVariant>>,
}

impl IResourceNode for OfVariant {
    fn has_resources(&self) -> bool {
        self.provider.has_resources()
    }
    fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        self.provider.try_get_resource(key, theme)
    }
    fn resource_key_variance(&self, key: (&ResourceKey,)) -> (bool, bool) {
        self.provider.resource_key_variance(key)
    }
}

impl IResourceProvider for OfVariant {
    fn owner(&self) -> Option<ResourceHostRef> {
        self.provider.owner()
    }
    fn owner_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.provider.owner_changed(handler)
    }
    fn add_owner(&self, owner: &ResourceHostRef) {
        self.provider.add_owner(owner);
    }
    fn remove_owner(&self, owner: &ResourceHostRef) {
        self.provider.remove_owner(owner);
    }
}

impl IThemeVariantProvider for OfVariant {
    fn key(&self) -> Option<ThemeVariant> {
        self.key.borrow().clone()
    }
    fn set_key(&self, value: Option<ThemeVariant>) {
        *self.key.borrow_mut() = value;
    }
}

/// Gives a dictionary the provider for a variant, or the Fluent theme its palette, or takes it out for 0. UI thread only.
///
/// # Safety
/// `owner` is the address of one of these.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_theme_dictionary(owner: *const FerroObject, variant: i32, provider: FerroHandle) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let owner = unsafe { &*owner };
    let Some(variant) = variant_at(variant) else { return FERRO_INVALID_ARGUMENT };
    let given = object_of(provider);
    #[cfg(feature = "themes-fluent")]
    if let Some(theme) = owner.downcast_ref::<ferroui_themes_fluent::FluentTheme>() {
        return call(|| {
            let palettes = theme.palettes();
            palettes.remove(&variant);
            if let Some(palette) = given.and_then(|given| given.cast()) {
                palettes.try_add(variant, palette).unwrap_or_else(|refusal| ferroui_base::refuse!(Argument, (), "{refusal}"));
            }
        });
    }
    let Some(dictionary) = owner.downcast_ref::<ResourceDictionary>() else { return FERRO_BAD_HANDLE };
    call(|| {
        dictionary.remove_theme_dictionary(&variant);
        let Some(given) = given else { return };
        match given.cast::<ResourceDictionary>() {
            Some(themed) => {
                themed.set_key(Some(variant.clone()));
                dictionary.add_theme_dictionary(variant, themed);
            }
            None => {
                if let Some(provider) = provider_of(&given) {
                    let themed: Rc<dyn IThemeVariantProvider> = Rc::new(OfVariant { provider, key: RefCell::new(Some(variant.clone())) });
                    dictionary.add_theme_dictionary(variant, themed);
                }
            }
        }
    })
}

/// Whether an object has resources: any of those [`ferro_avalonia_resource_find`] looks in. UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_has_resources(object: *const FerroObject) -> bool {
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    let mut has = false;
    call(|| {
        has = if let Some(element) = object.downcast_ref::<StyledElement>() {
            element.has_resources()
        } else if let Some(application) = application_of(object) {
            application.has_resources()
        } else {
            provider_of(object).is_some_and(|provider| provider.has_resources())
        }
    });
    has
}

/// Asks an element for its resources, and with `is_around` those around it up to the application, which the root of a tree belongs to:
/// `ask` gets each that may have any, with its address, until it has an answer. Without one, the address of the last element where .NET
/// has to say what is around that, else 0.
fn walk<T>(element: &StyledElement, is_around: bool, mut ask: impl FnMut(usize, Option<&StyledElement>) -> Option<T>) -> Result<T, u64> {
    let mut at = element.to_ref();
    loop {
        let address = std::ptr::from_ref::<StyledElement>(&at) as usize;
        if at.may_have_resources() {
            if let Some(answer) = ask(address, Some(&at)) {
                return Ok(answer);
            }
        }
        if !is_around {
            return Err(0);
        }
        match at.styling_parent() {
            Some(StyleHostRef::Element(parent)) => at = parent,
            None if !at.is::<TopLevel>() => return Err(address as u64),
            _ => return ask(APPLICATION, None).ok_or(0),
        }
    }
}

/// Finds a resource where the answer is known: 1 with it written, 0 where there is none, -1 where [`ferro_avalonia_resource_find`] has to
/// look. `what` is 2 for one of a host itself, an element or the application, and 3 for one of an element or what is around it, where 0
/// comes with the address of the last element, as the value, when .NET has to say what is around that. `key` is the number of a key, and
/// `variant` 0 for the variant of the host. It calls nothing of .NET. UI thread only.
///
/// # Safety
/// `object` is the address of an element or the application, and `found` takes the resource.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_resource_known(object: *const FerroObject, what: i32, key: i32, variant: i32, found: *mut ValueForm) -> i32 {
    let _leaf = leaf();
    // SAFETY: the caller's.
    let (object, found) = unsafe { (&*object, &mut *found) };
    let Some(version) = version() else { return UNKNOWN };
    KEYS.with(|keys| {
        let mut keys = keys.borrow_mut();
        let Some(known) = keys.get_mut(key as usize).and_then(Option::as_mut).filter(|known| known.version == version) else { return UNKNOWN };
        let question = (what as u64) << 62 | (key as u64) << 32 | u64::from(variant as u32);
        // The variant of the application is not among the changes that are counted.
        let holds = variant != 0 || object.is::<StyledElement>();
        let (answers, is_shared) = (&known.answers, &mut known.is_shared);
        let mut give = |host: usize, variant: i32| {
            let Some(answer) = answers.iter().find(|answer| answer.host == host && answer.variant == variant) else { return UNKNOWN };
            let known = answer.found.give(found);
            if let Some(form) = answer.found.form().filter(|_| known == FOUND && answer.is_kept && holds) {
                share(object, question, std::ptr::from_ref(form) as usize as u64);
                *is_shared = true;
            }
            known
        };
        // SAFETY: the caller's. Nothing is known for a variant whose number is not.
        let variant = if variant != 0 { variant } else { unsafe { ferro_avalonia_variant_of(object) } };
        let Some(element) = object.downcast_ref::<StyledElement>() else {
            return if variant == 0 || !is_own(object) { UNKNOWN } else { give(APPLICATION, variant) };
        };
        let last = match walk(element, what == AROUND, |host, _| Some(give(host, variant)).filter(|answer| *answer != NOTHING)) {
            Ok(answer) => return answer,
            Err(last) => last,
        };
        found.value = last;
        NOTHING
    })
}

/// Asks who may have a resource, writes what it has, and notes that for [`ferro_avalonia_resource_known`].
fn look(host: usize, place: i32, key: &ResourceKey, variant: i32, found: &mut ValueForm, ask: impl FnOnce() -> Option<ResourceValue>) -> Option<ResourceValue> {
    let (before, given) = (version(), GIVEN.get());
    let value = ask().filter(|value| write(value, found));
    let answer = match &value {
        None => Found::Nothing,
        Some(None) => Found::Null,
        Some(Some(_)) if found.what == 1 && found.object.number == 0 => Found::Number(Box::new(*found)),
        Some(Some(value)) => Found::Value(Rc::downgrade(value), (found.what != 4).then(|| Box::new(*found))),
    };
    note(place, key, before, Answer { host, variant, found: answer, is_kept: GIVEN.get() == given });
    value
}

/// Finds a resource: 1 with it written, 0 where there is none. `what` is 0 for one of a dictionary itself, 1 for one of a provider, a style
/// or a list of styles, and 2 and 3 as for [`ferro_avalonia_resource_known`]. What is written lives until the next call. UI thread only.
///
/// # Safety
/// `object` is the address of an object, and `found` takes the resource.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_resource_find(object: *const FerroObject, what: i32, key: i32, variant: i32, found: *mut ValueForm) -> i32 {
    // SAFETY: the caller's.
    let (object, found) = unsafe { (&*object, &mut *found) };
    *found = ValueForm::none();
    let Some(asked) = key_at(key) else { return NOTHING };
    let mut known = None;
    call(|| {
        let theme = variant_at(variant);
        if let Some(element) = object.downcast_ref::<StyledElement>() {
            let theme = theme.or_else(|| element.actual_theme_variant());
            let number = number_of(theme.as_ref());
            let answer = walk(element, what == AROUND, |address, host| {
                look(address, key, &asked, number, found, || match host {
                    Some(host) => host.try_get_resource(&asked, theme.as_ref()),
                    None => own_application()?.as_resource_host().try_get_resource(&asked, theme.as_ref()),
                })
            });
            match answer {
                Ok(value) => known = Some(value),
                Err(last) => found.value = last,
            }
        } else if let Some(application) = application_of(object) {
            let theme = theme.or_else(|| variant_in(&application));
            let ask = || application.as_resource_host().try_get_resource(&asked, theme.as_ref());
            known = match is_own(object) {
                true => look(APPLICATION, key, &asked, number_of(theme.as_ref()), found, ask),
                false => ask().filter(|value| write(value, found)),
            };
        } else {
            let value = match object.downcast_ref::<ResourceDictionary>().filter(|_| what == ITSELF) {
                Some(dictionary) => dictionary.try_get_value(&asked),
                None => provider_of(object).and_then(|provider| provider.try_get_resource(&asked, theme.as_ref())),
            };
            known = value.filter(|value| write(value, found));
        }
    });
    let Some(known) = known else { return NOTHING };
    let before = LAST.with(|last| last.replace(known));
    drop(before);
    FOUND
}

// ---- properties that follow a resource ----------------------------------------------------------------------------------

/// The last resource of a reference and the value made of it, which all elements of its style have. Who uses them keeps them.
type Adapted = RefCell<Option<(Weak<dyn AnyValue>, Weak<dyn AnyValue>)>>;

/// A resource as the value of a property of .NET with objects; `own` is the property of FerroUI beside it.
fn adapt(property: &'static FerroProperty, own: Option<&'static FerroProperty>, last: &Adapted, value: ResourceValue) -> ResourceValue {
    if let (Some(value), Some((from, made))) = (&value, &*last.borrow()) {
        if std::ptr::addr_eq(Rc::as_ptr(value), from.as_ptr()) {
            if let Some(made) = made.upgrade() {
                return Some(made);
            }
        }
    }
    let (mut form, unset) = (ValueForm::none(), || Some(FerroProperty::unset_value()));
    let Some(calls) = for_call(CALLS.with(Cell::get)).filter(|_| write(&value, &mut form)) else { return unset() };
    // SAFETY: .NET gave the function; the form lives through the call, and its text as long as the value.
    let answer = unsafe { (calls.adapt)(number_of_property(property), &mut form) };
    let known = value.as_ref().and_then(|value| managed_object(&**value));
    let made = match (answer, known) {
        (1, Some(object)) => object,
        (2, _) => ManagedObject::new(form.object),
        _ => return unset(),
    };
    if let Some(native) = own.and_then(|own| own_value(own, value.clone())) {
        made.set_native(native);
    }
    let made: BoxedValue = Rc::new(made);
    last.replace(value.map(|value| (Rc::downgrade(&value), Rc::downgrade(&made))));
    Some(made)
}

/// A resource as the value of a property of FerroUI.
fn own_value(own: &'static FerroProperty, value: ResourceValue) -> ResourceValue {
    let target = ferroui_base::type_names::value_type_of(own);
    let value = match target.is::<Rc<dyn IBrush>>() || target.is::<Option<Rc<dyn IBrush>>>() {
        true => ColorToBrushConverter::convert_to(value, Some(ValueType::of::<Rc<dyn IBrush>>())),
        false => value,
    };
    let Some(value) = value else { return ValueTypes::null_value(target) };
    ValueTypes::try_cast(&value, target)
}

/// What follows a resource for a property, and for the one of FerroUI beside it.
pub(crate) fn resource(property: &'static FerroProperty, what: &FollowedForm) -> Option<Reference> {
    let &FollowedForm { place, key, variant, .. } = what;
    if place != 0 {
        return Some(make_following(property, key_at(key)?, variant, place));
    }
    let wanted = (std::ptr::from_ref(property), variant);
    let known = KEYS.with(|keys| {
        let keys = keys.borrow();
        let known = keys.get(key as usize)?.as_ref()?;
        Some((known.key.clone(), known.followed.iter().find(|(followed, _)| *followed == wanted).map(|(_, reference)| reference.clone())))
    });
    let (known, reference) = known?;
    if reference.is_some() {
        return reference;
    }
    let made = make_following(property, known, variant, 0);
    let before = KEYS.with(|keys| {
        let mut keys = keys.borrow_mut();
        let followed = &mut keys.get_mut(key as usize)?.as_mut()?.followed;
        let before = (followed.len() == FOLLOWED).then(|| followed.remove(0));
        followed.push((wanted, made.clone()));
        before
    });
    drop(before);
    Some(made)
}

fn make_following(property: &'static FerroProperty, key: ResourceKey, variant: i32, place: FerroHandle) -> Reference {
    let place = object_of(place);
    let host = place.as_ref().and_then(|place| match place.cast::<StyledElement>() {
        Some(element) => Some(ResourceHostRef::Element(element)),
        None => application_of(place).map(|application| ResourceHostRef::Other(application.as_resource_host())),
    });
    let provider = place.filter(|_| host.is_none()).and_then(|place| provider_of(&place));
    // Who binds a property to it says at which priority.
    let make = |adapter: Option<ResourceAdapter>| -> Rc<dyn BindingBase> {
        DynamicResourceExtension::for_language(key.clone(), host.clone(), provider.clone(), variant_at(variant), BindingPriority::Style, adapter)
    };
    if kind_of(property) != 13 {
        return Reference(make(None), None);
    }
    let own = own_beside(property);
    let last = Adapted::default();
    let adapter: ResourceAdapter = Rc::new(move |property, value| adapt(property, own, &last, value));
    Reference(make(Some(adapter)), own.map(|_| make(None)))
}

/// Gives a style the setters of a reference.
///
/// # Safety
/// `reference` is one of [`crate::managed_binding::ferro_avalonia_follow`], which is not used again.
pub(crate) unsafe fn add_following(style: &StyleBase, property: &'static FerroProperty, reference: *mut Reference) {
    // SAFETY: the caller's.
    let Reference(following, own) = *unsafe { Box::from_raw(reference) };
    // First the one FerroUI shows: when the other changes, it is there.
    if let Some((beside, own)) = own_beside(property).zip(own) {
        style.add_setter(Setter::with_value(beside, SetterValue::BindingBase(own)));
    }
    style.add_setter(Setter::with_value(property, SetterValue::BindingBase(following)));
}

// ---- changes ----------------------------------------------------------------------------------------------------------

/// Tells what uses the resources of an object that they changed: an element and what is in it, the application, or the owner of a provider.
/// UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_resources_notify(object: *const FerroObject) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    call(|| {
        let change = ResourcesChangedEventArgs::create();
        if let Some(element) = object.downcast_ref::<StyledElement>() {
            element.notify_resources_changed(change, true);
        } else if let Some(application) = application_of(object) {
            application.as_resource_host().notify_hosted_resources_changed(change);
        } else if let Some(owner) = provider_of(object).and_then(|provider| provider.owner()) {
            owner.notify_hosted_resources_changed(change);
        }
    })
}

fn teller(object: &FerroObject, what: i32) -> impl Fn(i32) + 'static {
    let object = object.to_weak();
    move |number| {
        let Some(object) = object.upgrade() else { return };
        if let Some((data, calls)) = data_of(&object) {
            // SAFETY: .NET gave the function and the data.
            unsafe { (calls.told)(data, what, number) };
        }
    }
}

fn watch_application(object: &FerroObject, application: &Application, what: i32) {
    // First: who hears of it asks for the resources again.
    let mut subscriptions = vec![application.resources_changed(|_| forget_answers())];
    if what & RESOURCES != 0 {
        let tell = teller(object, RESOURCES);
        subscriptions.push(application.resources_changed(move |change| tell(change.sequence_number)));
    }
    if what & VARIANT != 0 {
        let tell = teller(object, VARIANT);
        subscriptions.push(application.actual_theme_variant_changed(move || tell(0)));
    }
    let before = OWN.with(|own| std::mem::replace(&mut own.borrow_mut().subscriptions, subscriptions));
    drop(before);
}

/// Has .NET told from now on of the changes of the resources (1), of the variant (2) or of the owner (4) of an object: once of each,
/// however often it asks. UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_resources_watch(object: *const FerroObject, what: i32) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    let address = std::ptr::from_ref(object) as usize;
    if WATCHED.with(|watched| watched.borrow().get(&address).is_some_and(|(kinds, _)| kinds & what != 0)) {
        return FERRO_OK;
    }
    call(|| {
        let tell = teller(object, what);
        let subscription = if let Some(element) = object.downcast_ref::<StyledElement>() {
            match what {
                RESOURCES => element.resources_changed(move |change| tell(change.sequence_number)),
                _ => element.actual_theme_variant_changed(move || tell(0)),
            }
        } else if let Some(application) = application_of(object) {
            let watched = OWN.with(|own| {
                let mut own = own.borrow_mut();
                own.watched |= what;
                own.watched
            });
            return watch_application(object, &application, watched);
        } else if let Some(provider) = provider_of(object).filter(|_| what == OWNER) {
            Subscription::new(provider.owner_changed(Rc::new(move || tell(0))))
        } else {
            return;
        };
        crate::records::hold(object);
        WATCHED.with(|watched| {
            let mut watched = watched.borrow_mut();
            let (kinds, subscriptions) = watched.entry(address).or_default();
            *kinds |= what;
            subscriptions.push(subscription);
        });
    })
}

/// Forgets what was known of an object: .NET released it.
pub(crate) fn forget(address: usize) {
    // Dropped outside the borrow: ending a subscription calls the object.
    let held = (WATCHED.with(|watched| watched.borrow_mut().remove(&address)), OWNERS.with(|owners| owners.borrow_mut().remove(&address)));
    drop(held);
}

#[cfg(test)]
// Those that show a window are called where the crate has one (`tests::on_the_ui_thread`).
#[cfg_attr(not(all(feature = "headless", feature = "skia")), allow(dead_code))]
pub(crate) mod tests {
    use super::*;
    use ferroui_controls::Border;

    /// Checks that variants with one key keep what each inherits from, whichever came first: a resource that is in neither is looked for there.
    #[test]
    fn a_variant_keeps_what_it_inherits_from() {
        let named = |parent: Option<ThemeVariant>| ThemeVariant::new("Contrast", parent);
        let (light, dark) = (named(Some(ThemeVariant::light())), named(Some(ThemeVariant::dark())));
        let all = [light.clone(), dark.clone(), named(None), named(Some(dark.clone())), named(Some(light.clone()))];
        let numbers = all.each_ref().map(|variant| number_of(Some(variant)));
        assert!((1..numbers.len()).all(|at| !numbers[..at].contains(&numbers[at])), "{numbers:?}");
        let parent = |number: i32| {
            let mut key = std::mem::MaybeUninit::uninit();
            // SAFETY: there is a place for the key.
            unsafe { ferro_avalonia_variant_key(number, key.as_mut_ptr()) }
        };
        assert_eq!(numbers.map(parent), [2, 3, 0, numbers[1], numbers[0]]);
        // The same one again has the number it had, and those of FerroUI have theirs.
        assert_eq!(number_of(Some(&named(Some(ThemeVariant::dark())))), numbers[1]);
        assert_eq!([ThemeVariant::default(), ThemeVariant::light(), ThemeVariant::dark()].map(|variant| number_of(Some(&variant))), [1, 2, 3]);
    }

    /// A list arrives whole: an empty one, one that has the room it is read into first, one that needs more, and one that has more each time it is read.
    #[test]
    fn a_list_of_net_arrives_whole() {
        for (count, more, reads) in [(0, 0, 1), (1, 0, 1), (4, 0, 1), (5, 0, 2), (100, 0, 2), (3, 1, 1), (4, 1, 1), (5, 1, 2), (8, 1, 3), (100, 1, 3)] {
            let (mut now, mut asked) = (count, 0);
            let forms = read_all(|room| {
                asked += 1;
                if now <= room.len() {
                    room.iter_mut().zip(1..=now as u64).for_each(|(form, number)| form.number = number);
                }
                now += more;
                now - more
            });
            assert_eq!(forms.iter().map(|form| form.number).collect::<Vec<_>>(), (1..=(count + more * (asked - 1)) as u64).collect::<Vec<_>>(), "{count}, and {more} more each time");
            assert!(asked <= reads, "{count} are read {asked} times");
        }
    }

    /// A variant whose key is an object of .NET, a new one with this value. All of them have one hash, so that .NET is asked for two of them.
    fn with_object(value: u64, inherited: ThemeVariant) -> ThemeVariant {
        ferroui_base::ferro_thread_local! { static MADE: Cell<u64> = const { Cell::new(0) }; }
        MADE.set(MADE.get() + 1);
        let object = ManagedObject::new(Form { number: MADE.get() << crate::managed_object::PLACE_BITS, serial: value });
        ThemeVariant::new(ResourceKey::object(ManagedKey { object, hash: 7 }), Some(inherited))
    }

    /// Checks that .NET compares the keys that are its objects, that it may make a variant meanwhile, and that a leaf, which may not ask it ([`for_call`] ends a leaf
    /// that does), knows the variants that have numbers and no others.
    #[test]
    fn variants_with_objects_are_compared_by_net_and_by_no_leaf() {
        ferroui_base::ferro_thread_local! { static ASKED: Cell<i32> = const { Cell::new(0) }; }
        unsafe extern "C" fn known(_: *const FerroObject) {}
        unsafe extern "C" fn go(_: *const Form, _: *mut crate::managed_binding::Followed) {}
        unsafe extern "C" fn equal(one: *const Form, other: *const Form, _: ObjectData, _: i32) -> bool {
            ASKED.set(ASKED.get() + 1);
            number_of(Some(&ThemeVariant::new("Meanwhile", None)));
            // SAFETY: both live through the call.
            unsafe { (*one).serial == (*other).serial }
        }
        // SAFETY: the functions live as long as the program.
        unsafe { crate::managed_styles::ferro_avalonia_kept_calls(&crate::managed_styles::KeptCalls { known, go, equal, same: crate::managed_styles::same }) };
        let in_a_leaf = |variant: &ThemeVariant| {
            let _leaf = leaf();
            number_known(variant)
        };
        let variants = [with_object(1, ThemeVariant::light()), with_object(1, ThemeVariant::dark()), with_object(2, ThemeVariant::dark())];
        assert_eq!(variants.each_ref().map(in_a_leaf), [None; 3]);
        let numbers = variants.each_ref().map(|variant| number_of(Some(variant)));
        let asked = ASKED.get();
        assert!(asked > 0 && numbers[0] != numbers[1] && numbers[1] != numbers[2] && numbers[2] != numbers[0], "{asked} times, {numbers:?}");
        assert_eq!(variants.each_ref().map(in_a_leaf), numbers.map(Some));
        // Another object that is equal, which .NET says, and another text, which it does not have to.
        let (again, text) = (with_object(1, ThemeVariant::dark()), ThemeVariant::new("Meanwhile", None));
        assert_eq!(in_a_leaf(&again), None);
        assert!(in_a_leaf(&text).is_some_and(|number| !numbers.contains(&number) && number == number_of(Some(&text))));
        assert_eq!(ASKED.get(), asked);
        assert_eq!(number_of(Some(&again)), numbers[1]);
        assert!(ASKED.get() > asked);
    }

    /// Checks that what an application compares two of its objects with may look for a resource itself, and that an answer is noted for no other key that came to the
    /// place meanwhile.
    #[test]
    fn a_comparison_of_net_may_look_for_a_resource() {
        ferroui_base::ferro_thread_local! { static WAS_FREE: Cell<Option<bool>> = const { Cell::new(None) }; }
        ferroui_base::ferro_thread_local! { static GIVES_ANOTHER: Cell<bool> = const { Cell::new(false) }; }
        unsafe extern "C" fn known(_: *const FerroObject) {}
        unsafe extern "C" fn go(_: *const Form, _: *mut crate::managed_binding::Followed) {}
        unsafe extern "C" fn equal(_: *const Form, _: *const Form, _: ObjectData, _: i32) -> bool {
            WAS_FREE.set(Some(KEYS.with(|keys| keys.try_borrow_mut().is_ok())));
            if GIVES_ANOTHER.get() {
                name(5, "Meanwhile");
            }
            true
        }
        // SAFETY: the functions live as long as the program.
        unsafe { crate::managed_styles::ferro_avalonia_kept_calls(&crate::managed_styles::KeptCalls { known, go, equal, same: crate::managed_styles::same }) };
        let object = |number: u64| ManagedObject::new(Form { number: number << crate::managed_object::PLACE_BITS, serial: number });
        let key = |number: u64| ResourceKey::object(ManagedKey { object: object(number), hash: 7 });
        let put = |key: ResourceKey| {
            name(5, "Before");
            KEYS.with(|keys| keys.borrow_mut()[5].as_mut().unwrap().key = key);
        };
        let noted = |key: &ResourceKey| {
            note(5, key, version(), Answer { host: 0, variant: 0, found: Found::Nothing, is_kept: false });
            KEYS.with(|keys| keys.borrow()[5].as_ref().unwrap().answers.len())
        };
        assert!(version().is_some());
        let first = key(1);
        put(first.clone());
        assert_eq!((noted(&first), WAS_FREE.take()), (1, None), "the object itself is not compared");
        assert_eq!((noted(&key(2)), WAS_FREE.take()), (2, Some(true)));
        GIVES_ANOTHER.set(true);
        assert_eq!((noted(&key(3)), WAS_FREE.take()), (0, Some(true)));
        assert_eq!(noted(&ResourceKey::from("Meanwhile")), 1);
        assert_eq!(noted(&first), 1);
    }

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate. The leaves say that they do not know a variant, and know it once a function that is none was asked.
    pub(crate) fn a_leaf_does_not_look_for_a_variant() {
        let element = Border::new();
        element.resources().add_value("Size", 1.0);
        let (object, key): (&FerroObject, _) = ((*element).upcast(), name(3, "Size"));
        // SAFETY: the element lives through the calls.
        let (of, find) = (|| unsafe { ferro_avalonia_variant_of(object) }, || unsafe { ferro_avalonia_variant_find(object) });
        let mut numbers = Vec::new();
        for (value, parent, is_resource) in [(11, ThemeVariant::light(), false), (12, ThemeVariant::dark(), true), (13, ThemeVariant::light(), true)] {
            object.set_value(ThemeVariant::requested_theme_variant_property(), Some(with_object(value, parent)));
            assert_eq!(of(), UNKNOWN);
            if is_resource {
                assert_eq!(ask(object, key), (UNKNOWN, FOUND, 1.0_f64.to_bits()));
            } else {
                assert_eq!(find(), of());
            }
            assert_eq!((ask(object, key).1, ask(object, key).0), (FOUND, FOUND));
            numbers.push(of());
        }
        assert!(numbers[0] > 3 && numbers[0] < numbers[1] && numbers[1] < numbers[2], "{numbers:?}");
    }

    /// Gives a text a number, as .NET does.
    pub(crate) fn name(place: i32, text: &str) -> i32 {
        let form = KeyForm { class: std::ptr::null(), text: text.as_ptr(), length: text.len() as i64, object: Form::default(), hash: 0 };
        // SAFETY: the form and its text live through the call.
        unsafe { ferro_avalonia_resource_key(place, &form) };
        place
    }

    /// What is known of a resource without looking, and what is found then.
    fn ask(element: &FerroObject, key: i32) -> (i32, i32, u64) {
        let mut found = ValueForm::none();
        // SAFETY: the element and the form live through the calls.
        unsafe {
            let known = ferro_avalonia_resource_known(element, AROUND, key, 0, &mut found);
            (known, ferro_avalonia_resource_find(element, AROUND, key, 0, &mut found), found.value)
        }
    }

    /// The number an element has for a key where .NET reads it, without a call.
    fn read(element: &FerroObject, key: i32) -> Option<u64> {
        let question = (AROUND as u64) << 62 | (key as u64) << 32;
        // SAFETY: the answers live as long as the thread, and the form of one as long as it holds.
        unsafe {
            let known = crate::shared::resources::answered(ferro_avalonia_resource_answers(), element, question);
            (known != 0).then(|| (*(known as usize as *const ValueForm)).value)
        }
    }

    /// Needs an application of FerroUI that runs: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn an_application_begins_with_tool_tips_of_its_own() {
        let service = || FerroLocator::current().get_service::<dyn IToolTipService>().expect("the application has tool tips");
        let (before, own) = (service(), Application::new());
        begin((*own).upcast());
        assert!(!Rc::ptr_eq(&before, &service()));
    }

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn an_answer_is_given_again_until_a_resource_changes() {
        assert_eq!(ferroui_capi::ferro_init(), ferroui_capi::FERRO_OK);
        let (outer, inner) = (Border::new(), Border::new());
        outer.set_child(Some(inner.clone().upcast()));
        let element: &FerroObject = (*inner).upcast();
        let number = |value: f64| (FOUND, value.to_bits());
        outer.resources().add_value("Size", 1.0);
        let key = name(3, "Size");
        let (known, found, value) = ask(element, key);
        assert_eq!((known, (found, value)), (UNKNOWN, number(1.0)));
        assert_eq!(read(element, key), None);
        let (known, found, value) = ask(element, key);
        assert_eq!((known, (found, value)), (FOUND, number(1.0)));
        // .NET reads it from here on, until the element has another place or another variant.
        assert_eq!(read(element, key), Some(1.0_f64.to_bits()));
        outer.set_child(None::<Ref<ferroui_controls::Control>>);
        assert_eq!(read(element, key), None);
        outer.set_child(Some(inner.clone().upcast()));
        ask(element, key);
        assert_eq!((ask(element, key).0, read(element, key)), (FOUND, Some(1.0_f64.to_bits())));
        // Another key at the place knows nothing of what the first one had.
        assert_eq!(ask(element, name(3, "Length")).0, UNKNOWN);
        assert_eq!(read(element, 3), None);
        let key = name(3, "Size");
        assert_eq!((ask(element, key).0, ask(element, key).0), (UNKNOWN, FOUND));
        // The same text again keeps what is known.
        assert_eq!((read(element, name(3, "Size")), ask(element, key).0), (Some(1.0_f64.to_bits()), FOUND));
        // A nearer one, another value, and none at all.
        inner.resources().add_value("Size", 2.0);
        assert_eq!(read(element, key), None);
        let (known, found, value) = ask(element, key);
        assert_eq!((known, (found, value)), (UNKNOWN, number(2.0)));
        inner.resources().set("Size", Some(Rc::new(3.0)));
        let (known, found, value) = ask(element, key);
        assert_eq!((known, (found, value)), (UNKNOWN, number(3.0)));
        inner.resources().clear();
        outer.resources().clear();
        assert_eq!(ask(element, key).1, NOTHING);
        // The root is no window: .NET says what is around it.
        assert_eq!(ask(element, key), (NOTHING, NOTHING, std::ptr::from_ref::<StyledElement>((*outer).upcast()) as u64));
    }
}
