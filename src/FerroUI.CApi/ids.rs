//! Integer IDs for types, properties and events, resolved once by name.
//!
//! - A **type ID** names a class found in the tables of types (`TypeInfo::find_by_name`, or
//!   `TypeInfo::find` for a name with its namespace).
//! - A **property ID** or an **event ID** is an interned name: it means the property (event) of
//!   that name on whatever object it is used with, so one ID serves every class (`Text` of a
//!   `TextBlock` and of a `TextBox`). A name with an owner (`Grid.Row`) means the property the
//!   owner registers, attached properties included. The property behind an ID is found the first
//!   time the ID is used with a class, and kept for that class: later uses are an index and a
//!   short scan, with no string and no allocation.
//!
//! The lookups work on any thread: the names are interned in a table behind a lock, which only a
//! lookup and the first use of an ID with a class take.
//!
//! **Stable IDs.** The tables start with the names of the API model (`api_ids.rs`, written
//! with `bindings/model/ferroui-api.json` by `scripts/generate_api_model.py`) in its
//! order, so the ID of a name of the model is the constant the model gives it: a generated
//! binding calls the ABI with constants and looks nothing up. It checks
//! [`ferro_api_fingerprint`] at start. Names the model does not have get the next IDs, as before.

use crate::api_ids;
use crate::error::{status_or_value, Error, Result};
use crate::strings;
use crate::thread::UiCell;
use crate::{FERRO_INVALID_ARGUMENT, FERRO_NOT_FOUND};
use ferroui_base::interactivity::{RoutedEvent, RoutedEventRegistry};
use ferroui_base::metadata::{MarkupEvent, MarkupProperty};
use ferroui_base::{FerroObject, FerroProperty, FerroPropertyRegistry, TypeInfo};
use std::collections::HashMap;
use std::ffi::c_char;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

mod event_selection {
    include!(concat!(env!("OUT_DIR"), "/api_event_selection.rs"));
}

/// Interned names: an ID is the index of the name plus one.
#[derive(Default)]
struct Names {
    list: Vec<&'static str>,
    map: HashMap<&'static str, u32>,
}

impl Names {
    /// The table with the names of the model, in its order: the ID of the first one is 1. They are packed, separated by newlines
    /// (`api_ids::PROPERTY_NAMES_PACKED`, `EVENT_NAMES_PACKED`, #2242): a table of strings has an address for each, which the loader has to write.
    fn of_packed(count: usize, packed: &'static str) -> Self {
        let mut table = Names { list: Vec::with_capacity(count), map: HashMap::with_capacity(count) };
        if !packed.is_empty() {
            for name in packed.split('\n') {
                table.list.push(name);
                table.map.insert(name, table.list.len() as u32);
            }
        }
        table
    }

    /// The table with only the selected `(id, name)` entries (`FERROUI_CAPI_EVENTS`, #2242),
    /// reserving `1..=count` with empty placeholders so dynamic names never collide with model IDs.
    #[allow(dead_code)]
    fn of_selected(count: usize, ids: &[u16], packed: &'static str) -> Self {
        let mut table = Names { list: vec![""; count], map: HashMap::with_capacity(ids.len()) };
        if !ids.is_empty() {
            for (&id, name) in ids.iter().zip(packed.split('\n')) {
                if let Some(slot) = usize::from(id).checked_sub(1).and_then(|index| table.list.get_mut(index)) {
                    *slot = name;
                    table.map.insert(name, u32::from(id));
                }
            }
        }
        table
    }

    fn intern(&mut self, name: &str) -> Result<i64> {
        if let Some(&id) = self.map.get(name) {
            return Ok(i64::from(id));
        }
        let id = u32::try_from(self.list.len() + 1).map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "too many names"))?;
        // Names are few and live as long as the IDs that stand for them: for the process.
        let name: &'static str = Box::leak(name.to_owned().into_boxed_str());
        self.list.push(name);
        self.map.insert(name, id);
        Ok(i64::from(id))
    }

    fn name(&self, id: i64) -> Option<&'static str> {
        let index = usize::try_from(id).ok()?.checked_sub(1)?;
        self.list.get(index).copied().filter(|name| !name.is_empty())
    }
}

/// Type IDs: the classes of the model first (found by name the first time their ID is used),
/// then the other classes in the order they were met.
struct Types {
    list: Vec<Option<&'static TypeInfo>>,
    map: HashMap<usize, u32>,
    /// The IDs of the classes of the model, by name.
    model: HashMap<&'static str, u32>,
}

impl Types {
    fn of_model() -> Self {
        let names = &api_ids::TYPE_NAMES;
        let model = names.iter().enumerate().map(|(index, &name)| (name, index as u32 + 1)).collect();
        Types { list: vec![None; names.len()], map: HashMap::new(), model }
    }

    fn fill(&mut self, id: u32, type_: &'static TypeInfo) {
        if let Some(slot) = self.list.get_mut(id as usize - 1) {
            *slot = Some(type_);
            self.map.insert(type_ as *const TypeInfo as usize, id);
        }
    }
}

static PROPERTY_NAMES: LazyLock<Mutex<Names>> = LazyLock::new(|| Mutex::new(Names::of_packed(api_ids::PROPERTY_COUNT, api_ids::PROPERTY_NAMES_PACKED)));
static EVENT_NAMES: LazyLock<Mutex<Names>> = LazyLock::new(|| {
    Mutex::new(match event_selection::SELECTED_EVENTS {
        Some((ids, packed)) => Names::of_selected(api_ids::EVENT_COUNT, ids, packed),
        None => Names::of_packed(api_ids::EVENT_COUNT, api_ids::EVENT_NAMES_PACKED),
    })
});
static TYPES: LazyLock<Mutex<Types>> = LazyLock::new(|| Mutex::new(Types::of_model()));

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A name argument: UTF-8, not empty.
unsafe fn name_argument<'a>(name: *const c_char, length: i64) -> Result<&'a str> {
    // SAFETY: forwarded from the caller of the exported function.
    let name = unsafe { strings::borrowed(name, length) }?.trim();
    if name.is_empty() {
        return Err(Error::new(FERRO_INVALID_ARGUMENT, "the name is empty"));
    }
    Ok(name)
}

/// The ID of `type_`, interning it: the ID of the model for a class of the model.
pub(crate) fn intern_type(type_: &'static TypeInfo) -> Option<i64> {
    let key = type_ as *const TypeInfo as usize;
    let reserved = {
        let types = lock(&TYPES);
        if let Some(&id) = types.map.get(&key) {
            return Some(i64::from(id));
        }
        types.model.get(type_.name()).copied().filter(|&id| types.list[id as usize - 1].is_none())
    };
    // The class of the model of that name, found with no lock held (finding registers the types):
    // another class of the same name in another namespace gets an ID of its own.
    if let Some(id) = reserved {
        if find_type(type_.name()).is_ok_and(|found| std::ptr::eq(found, type_)) {
            lock(&TYPES).fill(id, type_);
            return Some(i64::from(id));
        }
    }
    let mut types = lock(&TYPES);
    if let Some(&id) = types.map.get(&key) {
        return Some(i64::from(id));
    }
    let id = u32::try_from(types.list.len() + 1).ok()?;
    types.list.push(Some(type_));
    types.map.insert(key, id);
    Some(i64::from(id))
}

/// Makes `type_` the class of the model ID `id` (a class entry of `api_types.rs`): the ID
/// resolves with no lookup by name, also without the tables of types.
pub(crate) fn register_model_type(id: i64, type_: &'static TypeInfo) {
    if let Ok(id) = u32::try_from(id) {
        if id > 0 {
            lock(&TYPES).fill(id, type_);
            if let Some(entered) = ENTERED.get(id as usize / 64) {
                entered.fetch_or(1 << (id % 64), Ordering::Relaxed);
            }
        }
    }
}

/// The classes of the model whose entry was called, a bit for each.
static ENTERED: [AtomicU64; api_ids::TYPE_NAMES.len() / 64 + 1] = [const { AtomicU64::new(0) }; api_ids::TYPE_NAMES.len() / 64 + 1];

/// Whether the entry of the class with this number was called (`ferro_type_<class>`): without the tables of types FerroUI can make one only
/// then, also of a class it knows because it uses it itself.
pub fn is_entered(id: i64) -> bool {
    usize::try_from(id).ok().and_then(|id| Some(ENTERED.get(id / 64)?.load(Ordering::Relaxed) >> (id % 64) & 1 != 0)).unwrap_or(false)
}

/// The class of a type ID.
pub(crate) fn type_info(id: i64) -> Result<&'static TypeInfo> {
    let not_found = || Error::new(FERRO_NOT_FOUND, format!("{id} is not a type ID"));
    let index = usize::try_from(id).ok().and_then(|id| id.checked_sub(1)).ok_or_else(not_found)?;
    let slot = lock(&TYPES).list.get(index).copied().ok_or_else(not_found)?;
    if let Some(type_) = slot {
        return Ok(type_);
    }
    // A class of the model used by its ID for the first time.
    let name = api_ids::TYPE_NAMES[index];
    let type_ = find_type(name)?;
    let mut types = lock(&TYPES);
    match types.map.get(&(type_ as *const TypeInfo as usize)) {
        // Interned under another ID before (a namespace that made the name ambiguous): that one.
        Some(&other) if other as usize != index + 1 => Ok(type_),
        _ => {
            types.fill(index as u32 + 1, type_);
            Ok(type_)
        }
    }
}

/// The fingerprint of the stable IDs of this library: the one of the API model it was built with
/// (`bindings/model/ferroui-api.json`). A binding generated from the model compares it with its
/// own at start; a different value means its ID constants are not the IDs of this library. Never
/// fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_api_fingerprint() -> i64 {
    api_ids::API_FINGERPRINT
}

/// The fingerprint of the selection of classes and calls the library was built for
/// (`scripts/capi/app_library.py`, docs/c-abi.md, section 17): `0` for a library of every class
/// and call (the full and the by-use builds of the crate). A binding generated from the same
/// selection has the same value (`selectionFingerprint()` of the Osprey bindings,
/// `FERRO_APP_SELECTION_FINGERPRINT` of the C header the generator writes); a binding accepts a
/// library whose value is `0` or its own. Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_selection_fingerprint() -> i64 {
    SELECTION_FINGERPRINT
}

/// The value of `FERROUI_CAPI_SELECTION` when the crate was compiled (the generator of a
/// per-application library sets it), else `0`.
const SELECTION_FINGERPRINT: i64 = match option_env!("FERROUI_CAPI_SELECTION") {
    Some(text) => parse_i64(text.as_bytes()),
    None => 0,
};

/// A decimal `i64` at compile time; an invalid text fails the build.
pub(crate) const fn parse_i64(text: &[u8]) -> i64 {
    let (negative, mut index) = if !text.is_empty() && text[0] == b'-' { (true, 1) } else { (false, 0) };
    assert!(index < text.len(), "FERROUI_CAPI_SELECTION is not a number");
    let mut value: i64 = 0;
    while index < text.len() {
        let digit = text[index];
        assert!(digit.is_ascii_digit(), "FERROUI_CAPI_SELECTION is not a number");
        // Accumulated negatively, so that i64::MIN parses.
        value = value * 10 - (digit - b'0') as i64;
        index += 1;
    }
    if negative {
        value
    } else {
        -value
    }
}

/// Finds a class by its name (`Button`) or by its namespace and name (`FerroUI.Controls.Button`).
pub(crate) fn find_type(name: &str) -> Result<&'static TypeInfo> {
    ferroui_controls::register_types();
    if let Some(found) = TypeInfo::find_by_name(name) {
        return Ok(found);
    }
    if let Some((namespace, short)) = name.rsplit_once('.') {
        if let Some(found) = TypeInfo::find(namespace, short) {
            return Ok(found);
        }
    }
    // Without the tables of types a class is known once it is registered (docs/c-abi.md, section 16).
    #[cfg(not(feature = "type-tables"))]
    let message = format!(
        "no registered type is named {name}: this library knows a class once its entry is called \
         (ferro_type_<class>(), which the generated bindings call) or the framework creates one"
    );
    #[cfg(feature = "type-tables")]
    let message = format!("no type is named {name}, or more than one is (give its namespace: FerroUI.Controls.{name})");
    Err(Error::new(FERRO_NOT_FOUND, message))
}

/// The type ID of the class named `name` (`Button`, or `FerroUI.Controls.Button` where two
/// namespaces have a class of the name): a positive ID, or [`FERRO_NOT_FOUND`]. `length` is the
/// length of the name in bytes; a negative length means a NUL-terminated name. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_type_id(name: *const c_char, length: i64) -> i64 {
    status_or_value(|| {
        // SAFETY: the caller passes a string as `ferro_type_id` documents.
        let name = unsafe { name_argument(name, length) }?;
        let type_ = find_type(name)?;
        intern_type(type_).ok_or_else(|| Error::new(FERRO_INVALID_ARGUMENT, "too many types"))
    })
}

/// The property ID of the name `name` (`Text`, or `Grid.Row` for the property a class owns,
/// attached properties included): a positive ID. The ID is the name: it is checked against a
/// class when it is first used with an object of that class ([`FERRO_NOT_FOUND`] then). `length`
/// as for [`ferro_type_id`]. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_property_id(name: *const c_char, length: i64) -> i64 {
    status_or_value(|| {
        // SAFETY: the caller passes a string as `ferro_property_id` documents.
        let name = unsafe { name_argument(name, length) }?;
        lock(&PROPERTY_NAMES).intern(name)
    })
}

/// The event ID of the name `name` (`Click`): a routed event of the class of the object or of a
/// base class, or an event its metadata declares; `Button.Click` is the routed event a class owns,
/// for a handler on an ancestor of the objects that raise it. As for [`ferro_property_id`], the ID is the
/// name, checked when it is first used with a class. A negative status for a name that is `NULL`
/// or not UTF-8. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_event_id(name: *const c_char, length: i64) -> i64 {
    status_or_value(|| {
        // SAFETY: the caller passes a string as `ferro_event_id` documents.
        let name = unsafe { name_argument(name, length) }?;
        lock(&EVENT_NAMES).intern(name)
    })
}

/// What a property ID stands for on a class.
#[derive(Clone, Copy)]
pub(crate) enum Property {
    /// A registered property (styled, direct or attached).
    Registered(&'static FerroProperty),
    /// A plain property the metadata of the class declares.
    Plain(&'static MarkupProperty),
}

/// What an event ID stands for on a class.
#[derive(Clone, Copy)]
pub(crate) enum Event {
    Routed(RoutedEvent),
    Plain(&'static MarkupEvent),
}

/// What an ID was found to be on one class, `None` for nothing.
type Resolutions<T> = Vec<Vec<(usize, Option<T>)>>;

/// By property ID: what it is on each class it was used with (UI thread).
static PROPERTIES: UiCell<Resolutions<Property>> = UiCell::new(Vec::new());
/// By event ID: what it is on each class it was used with (UI thread).
static EVENTS: UiCell<Resolutions<Event>> = UiCell::new(Vec::new());

#[inline]
fn cached<T: Copy>(cache: &mut Resolutions<T>, id: i64, key: usize) -> Option<Option<T>> {
    let index = usize::try_from(id).ok()?.checked_sub(1)?;
    cache.get(index)?.iter().find(|(class, _)| *class == key).map(|(_, found)| *found)
}

fn remember<T: Copy>(cache: &mut Resolutions<T>, id: i64, key: usize, found: Option<T>) {
    if let Some(index) = usize::try_from(id).ok().and_then(|id| id.checked_sub(1)) {
        if cache.len() <= index {
            cache.resize_with(index + 1, Vec::new);
        }
        cache[index].push((key, found));
    }
}

/// The property the ID `id` stands for on the class `type_`. UI thread.
#[inline]
pub(crate) fn property(type_: &'static TypeInfo, id: i64) -> Result<Property> {
    let key = type_ as *const TypeInfo as usize;
    let found = match PROPERTIES.with(|cache| cached(cache, id, key))? {
        Some(found) => found,
        None => {
            let name = property_name(id)?;
            // Found with no access of the cache running: finding initialises the class.
            let found = find_property(type_, name);
            PROPERTIES.with(|cache| remember(cache, id, key, found))?;
            found
        }
    };
    found.ok_or_else(|| not_found_on("property", property_name(id).unwrap_or("?"), type_))
}

/// [`property`] when the caller has already verified `thread::check`.
#[inline]
pub(crate) fn property_checked(type_: &'static TypeInfo, id: i64) -> Result<Property> {
    let key = type_ as *const TypeInfo as usize;
    let found = match PROPERTIES.with_checked(|cache| cached(cache, id, key)) {
        Some(found) => found,
        None => {
            let name = property_name(id)?;
            // Found with no access of the cache running: finding initialises the class.
            let found = find_property(type_, name);
            PROPERTIES.with_checked(|cache| remember(cache, id, key, found));
            found
        }
    };
    found.ok_or_else(|| not_found_on("property", property_name(id).unwrap_or("?"), type_))
}

/// The routed event `name` of the class `owner` (`Button`, `Click`). UI thread only.
pub fn routed_event_of(owner: &str, name: &str) -> Option<RoutedEvent> {
    match find_event(find_type(owner).ok()?, name)? {
        Event::Routed(event) => Some(event),
        Event::Plain(_) => None,
    }
}

/// The type the type ID `id` stands for. UI thread only.
pub fn type_of(id: i64) -> Option<&'static TypeInfo> {
    type_info(id).ok()
}

/// The number of the class the class with a number derives from, 0 for none. UI thread only.
pub fn base_type_of(id: i64) -> i64 {
    type_of(id).and_then(TypeInfo::base_type).and_then(intern_type).unwrap_or_default()
}

/// The registered or attached property `name` of the class `owner` (`Canvas`, `Left`). UI thread only.
pub fn property_named(owner: &str, name: &str) -> Option<&'static FerroProperty> {
    match find_property(find_type(owner).ok()?, &format!("{owner}.{name}"))? {
        Property::Registered(property) => Some(property),
        Property::Plain(_) => None,
    }
}

/// The registered property the ID `id` stands for on the class of `object`. UI thread only.
pub fn property_of(object: &FerroObject, id: i64) -> Option<&'static FerroProperty> {
    match property(object.get_type(), id).ok()? {
        Property::Registered(property) => Some(property),
        Property::Plain(_) => None,
    }
}

pub(crate) fn property_name(id: i64) -> Result<&'static str> {
    lock(&PROPERTY_NAMES).name(id).ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("{id} is not a property ID")))
}

#[cold]
fn not_found_on(what: &str, name: &str, type_: &'static TypeInfo) -> Error {
    Error::new(FERRO_NOT_FOUND, format!("the class {} has no {what} {name}", type_.name()))
}

#[cold]
fn find_property(type_: &'static TypeInfo, name: &str) -> Option<Property> {
    let registry = FerroPropertyRegistry::instance();
    if let Some((owner, short)) = name.rsplit_once('.') {
        let owner = find_type(owner).ok()?;
        return registry
            .find_registered(owner, short)
            .or_else(|| registry.get_registered_attached(owner).iter().copied().find(|p| p.name() == short))
            .map(Property::Registered);
    }
    if let Some(found) = registry.find_registered(type_, name) {
        return Some(Property::Registered(found));
    }
    let mut current = Some(type_);
    while let Some(class) = current {
        if let Some(found) = class.markup().and_then(|markup| markup.find_property(name)) {
            return Some(Property::Plain(found));
        }
        current = class.base_type();
    }
    None
}

/// The event the ID `id` stands for on the class `type_`. UI thread.
pub(crate) fn event(type_: &'static TypeInfo, id: i64) -> Result<Event> {
    let key = type_ as *const TypeInfo as usize;
    let found = match EVENTS.with(|cache| cached(cache, id, key))? {
        Some(found) => found,
        None => {
            let name = event_name(id)?;
            let found = find_event(type_, name);
            EVENTS.with(|cache| remember(cache, id, key, found))?;
            found
        }
    };
    found.ok_or_else(|| not_found_on("event", event_name(id).unwrap_or("?"), type_))
}

fn event_name(id: i64) -> Result<&'static str> {
    lock(&EVENT_NAMES).name(id).ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("{id} is not an event ID")))
}

#[cold]
fn find_event(type_: &'static TypeInfo, name: &str) -> Option<Event> {
    // `Button.Click`: the event a class owns, for a handler on an ancestor of its raisers.
    if let Some((owner, short)) = name.rsplit_once('.') {
        let owner = find_type(owner).ok()?;
        return match find_event(owner, short)? {
            Event::Routed(event) => Some(Event::Routed(event)),
            Event::Plain(_) => None,
        };
    }
    // The routed events of a class are registered when the class is initialised on the thread.
    type_.ensure_class_init();
    if let Some(found) = RoutedEventRegistry::instance().find_by_name(type_, name) {
        return Some(Event::Routed(found));
    }
    // A routed event is registered the first time its accessor runs: the static field
    // `<Name>Event` of the metadata of the class or of a base class runs it.
    let field = format!("{}Event", name.strip_suffix("Event").unwrap_or(name));
    let mut current = Some(type_);
    while let Some(class) = current {
        if let Some(found) = class.markup().and_then(|markup| markup.find_field(&field)) {
            let value = (found.get)();
            if let Some(event) = ferroui_base::metadata::from_markup_value::<RoutedEvent>(&value) {
                return Some(Event::Routed(event));
            }
            if let Some(found) = RoutedEventRegistry::instance().find_by_name(type_, name) {
                return Some(Event::Routed(found));
            }
        }
        current = class.base_type();
    }
    let mut current = Some(type_);
    while let Some(class) = current {
        if let Some(found) = class.markup().and_then(|markup| markup.find_event(name)) {
            return Some(Event::Plain(found));
        }
        current = class.base_type();
    }
    None
}
