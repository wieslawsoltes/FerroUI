//! What the classes of .NET have registered: the tables of `AvaloniaPropertyRegistry`.
//!
//! A property is an object of .NET and goes by its number there; what `AddOwner` makes of a direct property is another object with the same
//! `id`. A class goes by the address of its type. What a class derives from is told once ([`ferro_avalonia_registry_type`]): a question about
//! a class of which that is not known yet has the answer [`UNKNOWN`]. Any other negative answer is the status of a failure.
//!
//! Every thread may register and ask, as .NET runs the constructor of a class where the class is used first.

use ferroui_base::utilities::SharedSort;
use crate::managed::{status_of, Addresses};
use ferroui_capi::{FerroStatus, FERRO_OK};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The answer about a class of which it is not known what it derives from.
pub const UNKNOWN: i32 = i32::MIN;

/// A property as a class has registered it.
#[derive(Clone)]
struct Registered {
    number: i32,
    id: i32,
    is_direct: bool,
    inherits: bool,
    name: Arc<[u16]>,
}

/// The lists of a class, each in the order of its registrations.
#[derive(Default)]
struct Class {
    own: Vec<Registered>,
    attached: Vec<Registered>,
}

/// What one registry has.
#[derive(Default)]
struct Registry {
    classes: Addresses<Class>,
}

#[derive(Default)]
struct Tables {
    /// The type each known type derives from, 0 for none.
    bases: Addresses<usize>,
    /// By number less one: `None` for one that .NET has let go.
    registries: Vec<Option<Registry>>,
}

static TABLES: Mutex<Option<Tables>> = Mutex::new(None);
/// Counts what may change an answer of [`ferro_avalonia_registry_find_registered_direct`].
static VERSION: AtomicU32 = AtomicU32::new(0);

/// The answers of a thread for the direct properties: each read or write of one asks. They are those of a version.
#[derive(Default)]
struct Answers {
    version: u32,
    known: HashMap<(usize, i32, i32), i32>,
}

ferroui_base::ferro_thread_local! {
    static ANSWERS: RefCell<Answers> = RefCell::default();
}

/// Does something with the tables, which are whole whatever a thread did that ended in a panic.
fn with<R>(call: impl FnOnce(&mut Tables) -> R) -> R {
    let mut tables: MutexGuard<Option<Tables>> = TABLES.lock().unwrap_or_else(PoisonError::into_inner);
    call(tables.get_or_insert_with(Tables::default))
}

impl Tables {
    fn registry(&mut self, registry: i32) -> &mut Registry {
        self.registries[registry as usize - 1].get_or_insert_with(Registry::default)
    }

    /// The first thing `find` has for the lists of a class or, in their order, of those it derives from; `Err` where one is not known.
    fn walk<R>(&self, registry: i32, type_: usize, mut find: impl FnMut(&Class) -> Option<R>) -> Result<Option<R>, i32> {
        let registry = self.registries[registry as usize - 1].as_ref();
        let mut current = type_;
        while current != 0 {
            let base = *self.bases.get(&current).ok_or(UNKNOWN)?;
            if let Some(found) = registry.and_then(|registry| registry.classes.get(&current)).and_then(&mut find) {
                return Ok(Some(found));
            }
            current = base;
        }
        Ok(None)
    }
}

/// Writes the numbers of a list, as far as there is room, and gives their count.
///
/// # Safety
/// `numbers` has room for `capacity` numbers.
unsafe fn list(registry: i32, type_: usize, numbers: *mut i32, capacity: i32, mut of: impl FnMut(&Class, &mut dyn FnMut(&Registered))) -> i32 {
    let mut count = 0;
    let known = with(|tables| {
        tables.walk(registry, type_, |class| -> Option<()> {
            of(class, &mut |property| {
                if count < capacity {
                    // SAFETY: the caller has room for as many.
                    unsafe { numbers.add(count as usize).write(property.number) };
                }
                count += 1;
            });
            None
        })
    });
    known.map_or_else(|unknown| unknown, |_| count)
}

fn add(list: &mut Vec<Registered>, property: Registered) -> bool {
    let is_new = list.iter().all(|known| known.id != property.id);
    if is_new {
        list.push(property);
    }
    is_new
}

/// A new registry, by its number.
#[no_mangle]
pub extern "C" fn ferro_avalonia_registry_new() -> i32 {
    with(|tables| {
        tables.registries.push(None);
        tables.registries.len() as i32
    })
}

/// .NET has let a registry go.
#[no_mangle]
pub extern "C" fn ferro_avalonia_registry_free(registry: i32) {
    with(|tables| tables.registries[registry as usize - 1] = None);
}

/// Tells what a type derives from, 0 for nothing. The answer is whether that was not known.
#[no_mangle]
pub extern "C" fn ferro_avalonia_registry_type(type_: isize, base: isize) -> bool {
    with(|tables| tables.bases.insert(type_ as usize, base as usize).is_none())
}

/// A class has a property. The first one it registers with an `id` stays.
///
/// # Safety
/// `name` is a text of `length` units.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_registry_register(registry: i32, type_: isize, number: i32, id: i32, is_direct: bool, inherits: bool, name: *const u16, length: i32) {
    // SAFETY: as the caller says.
    let name = unsafe { std::slice::from_raw_parts(name, length as usize) }.into();
    with(|tables| add(&mut tables.registry(registry).classes.entry(type_ as usize).or_default().own, Registered { number, id, is_direct, inherits, name }));
    if is_direct {
        VERSION.fetch_add(1, Ordering::Release);
    }
}

/// A class can have a value of an attached property.
///
/// # Safety
/// `name` is a text of `length` units.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_registry_register_attached(registry: i32, type_: isize, number: i32, id: i32, is_attached: bool, inherits: bool, name: *const u16, length: i32) -> FerroStatus {
    if is_attached {
        // SAFETY: as the caller says.
        let name = unsafe { std::slice::from_raw_parts(name, length as usize) }.into();
        let property = Registered { number, id, is_direct: false, inherits, name };
        if with(|tables| add(&mut tables.registry(registry).classes.entry(type_ as usize).or_default().attached, property)) {
            return FERRO_OK;
        }
    }
    status_of(|| ferroui_base::refuse!(State, (), "{}", if is_attached { "The property is registered as attached already." } else { "Cannot register a non-attached property as attached." }))
}

/// The properties of all classes, each `id` once.
///
/// # Safety
/// `numbers` has room for `capacity` numbers. The answer is how many there are.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_registry_properties(registry: i32, numbers: *mut i32, capacity: i32) -> i32 {
    with(|tables| {
        let mut all: Vec<_> = tables.registry(registry).classes.values().flat_map(|class| &class.own).map(|property| (property.id, property.number)).collect();
        all.sort_shared_by(Ord::cmp);
        all.dedup_by_key(|property| property.0);
        for (at, property) in all.iter().take(capacity as usize).enumerate() {
            // SAFETY: the caller has room for as many.
            unsafe { numbers.add(at).write(property.1) };
        }
        all.len() as i32
    })
}

/// The properties a class and those it derives from have registered.
///
/// # Safety
/// `numbers` has room for `capacity` numbers. The answer is how many there are.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_registry_get_registered(registry: i32, type_: isize, numbers: *mut i32, capacity: i32) -> i32 {
    // SAFETY: as the caller says.
    unsafe { list(registry, type_ as usize, numbers, capacity, |class, take| class.own.iter().for_each(take)) }
}

/// The attached properties a class can have values of.
///
/// # Safety
/// `numbers` has room for `capacity` numbers. The answer is how many there are.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_registry_get_registered_attached(registry: i32, type_: isize, numbers: *mut i32, capacity: i32) -> i32 {
    // SAFETY: as the caller says.
    unsafe { list(registry, type_ as usize, numbers, capacity, |class, take| class.attached.iter().for_each(take)) }
}

/// The direct properties a class and those it derives from have registered.
///
/// # Safety
/// `numbers` has room for `capacity` numbers. The answer is how many there are.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_registry_get_registered_direct(registry: i32, type_: isize, numbers: *mut i32, capacity: i32) -> i32 {
    // SAFETY: as the caller says.
    unsafe { list(registry, type_ as usize, numbers, capacity, |class, take| class.own.iter().filter(|property| property.is_direct).for_each(take)) }
}

/// The properties of a class that inherit their values: first the ones the classes have registered, then the attached ones.
///
/// # Safety
/// `numbers` has room for `capacity` numbers. The answer is how many there are.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_registry_get_registered_inherited(registry: i32, type_: isize, numbers: *mut i32, capacity: i32) -> i32 {
    let mut known = Vec::new();
    // SAFETY: as the caller says.
    let own = unsafe {
        list(registry, type_ as usize, numbers, capacity, |class, take| {
            for property in class.own.iter().filter(|property| property.inherits) {
                known.push(property.id);
                take(property);
            }
        })
    };
    if own < 0 {
        return own;
    }
    let room = (capacity - own).max(0);
    // SAFETY: what is left of the room begins after the first ones, or is not used.
    let attached = unsafe {
        list(registry, type_ as usize, numbers.wrapping_add(own as usize), room, |class, take| {
            class.attached.iter().filter(|property| property.inherits && !known.contains(&property.id)).for_each(take);
        })
    };
    own + attached
}

/// The property of a name a class or one it derives from has registered, 0 for none.
///
/// # Safety
/// `name` is a text of `length` units.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_registry_find_registered(registry: i32, type_: isize, name: *const u16, length: i32) -> i32 {
    // SAFETY: as the caller says.
    let name = unsafe { std::slice::from_raw_parts(name, length as usize) };
    if name.contains(&u16::from(b'.')) {
        return status_of(|| ferroui_base::refuse!(State, (), "Attached properties not supported."));
    }
    with(|tables| tables.walk(registry, type_ as usize, |class| class.own.iter().find(|property| *property.name == *name).map(|property| property.number)))
        .map_or_else(|unknown| unknown, |found| found.unwrap_or(0))
}

/// The direct property with an `id` a class or the nearest it derives from has registered, 0 for none. The one asked with is that of its
/// owner, which .NET sees before it asks.
#[no_mangle]
pub extern "C" fn ferro_avalonia_registry_find_registered_direct(registry: i32, type_: isize, owner: isize, number: i32, id: i32) -> i32 {
    let _leaf = crate::managed::leaf();
    if owner == type_ {
        return number;
    }
    let (type_, version) = (type_ as usize, VERSION.load(Ordering::Acquire));
    let known = ANSWERS.with_borrow_mut(|answers| {
        if answers.version != version {
            answers.known = HashMap::new();
            answers.version = version;
        }
        answers.known.get(&(type_, id, registry)).copied()
    });
    known.unwrap_or_else(|| {
        let found = with(|tables| tables.walk(registry, type_, |class| class.own.iter().find(|property| property.is_direct && property.id == id).map(|property| property.number)));
        let answer = found.map_or_else(|unknown| unknown, |found| found.unwrap_or(0));
        if answer != UNKNOWN {
            ANSWERS.with_borrow_mut(|answers| answers.known.insert((type_, id, registry), answer));
        }
        answer
    })
}

/// Whether a class or one it derives from has a property, or can have a value of it as an attached one.
#[no_mangle]
pub extern "C" fn ferro_avalonia_registry_is_registered(registry: i32, type_: isize, id: i32) -> i32 {
    let has = |list: &[Registered]| list.iter().any(|property| property.id == id);
    with(|tables| tables.walk(registry, type_ as usize, |class| (has(&class.own) || has(&class.attached)).then_some(1)))
        .map_or_else(|unknown| unknown, |found| found.unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANIMAL: isize = 0x1000;
    const CAT: isize = 0x2000;

    fn register(registry: i32, type_: isize, number: i32, id: i32, is_direct: bool, inherits: bool, name: &str) {
        let name: Vec<u16> = name.encode_utf16().collect();
        // SAFETY: the name lives as long as the call.
        unsafe { ferro_avalonia_registry_register(registry, type_, number, id, is_direct, inherits, name.as_ptr(), name.len() as i32) }
    }

    fn attach(registry: i32, type_: isize, id: i32, is_attached: bool) -> FerroStatus {
        let name = [u16::from(b'a')];
        // SAFETY: the name lives as long as the call.
        unsafe { ferro_avalonia_registry_register_attached(registry, type_, id, id, is_attached, true, name.as_ptr(), 1) }
    }

    fn numbers(of: unsafe extern "C" fn(i32, isize, *mut i32, i32) -> i32, registry: i32, type_: isize) -> Vec<i32> {
        let mut all = vec![0; 8];
        // SAFETY: there is room for eight numbers.
        let count = unsafe { of(registry, type_, all.as_mut_ptr(), 8) };
        all.truncate(count as usize);
        all
    }

    fn find(registry: i32, type_: isize, name: &str) -> i32 {
        let name: Vec<u16> = name.encode_utf16().collect();
        // SAFETY: the name lives as long as the call.
        unsafe { ferro_avalonia_registry_find_registered(registry, type_, name.as_ptr(), name.len() as i32) }
    }

    #[test]
    fn a_class_has_what_it_and_its_bases_registered() {
        let registry = ferro_avalonia_registry_new();
        register(registry, ANIMAL, 1, 1, false, true, "Name");
        register(registry, CAT, 2, 2, true, false, "Lives");
        assert_eq!(find(registry, 0x7000, "Name"), UNKNOWN);
        ferro_avalonia_registry_type(ANIMAL, 0);
        ferro_avalonia_registry_type(CAT, ANIMAL);
        assert_eq!(numbers(ferro_avalonia_registry_get_registered, registry, CAT), [2, 1]);
        assert_eq!(numbers(ferro_avalonia_registry_get_registered_direct, registry, CAT), [2]);
        assert_eq!((find(registry, CAT, "Name"), find(registry, ANIMAL, "Lives")), (1, 0));
        assert_eq!((ferro_avalonia_registry_is_registered(registry, CAT, 1), ferro_avalonia_registry_is_registered(registry, ANIMAL, 2)), (1, 0));
        // Another registry has nothing of it.
        assert_eq!(find(ferro_avalonia_registry_new(), CAT, "Name"), 0);
    }

    #[test]
    fn the_nearest_owner_of_a_direct_property_answers() {
        let registry = ferro_avalonia_registry_new();
        ferro_avalonia_registry_type(ANIMAL, 0);
        ferro_avalonia_registry_type(CAT, ANIMAL);
        register(registry, ANIMAL, 5, 5, true, false, "Age");
        assert_eq!(ferro_avalonia_registry_find_registered_direct(registry, CAT, 0, 0, 5), 5);
        register(registry, CAT, 6, 5, true, false, "Age");
        assert_eq!(ferro_avalonia_registry_find_registered_direct(registry, CAT, 0, 0, 5), 6);
        assert_eq!(ferro_avalonia_registry_find_registered_direct(registry, ANIMAL, 0, 0, 5), 5);
        assert_eq!(ferro_avalonia_registry_find_registered_direct(registry, ANIMAL, 0, 0, 9), 0);
        assert_eq!(ferro_avalonia_registry_find_registered_direct(registry, ANIMAL, ANIMAL, 3, 9), 3);
    }

    #[test]
    fn an_attached_property_is_inherited_once() {
        let registry = ferro_avalonia_registry_new();
        ferro_avalonia_registry_type(ANIMAL, 0);
        register(registry, ANIMAL, 7, 7, false, true, "a");
        assert_eq!(attach(registry, ANIMAL, 7, true), FERRO_OK);
        assert_eq!(attach(registry, ANIMAL, 8, true), FERRO_OK);
        assert_ne!(attach(registry, ANIMAL, 8, true), FERRO_OK);
        assert_ne!(attach(registry, ANIMAL, 9, false), FERRO_OK);
        assert_eq!(numbers(ferro_avalonia_registry_get_registered_attached, registry, ANIMAL), [7, 8]);
        assert_eq!(numbers(ferro_avalonia_registry_get_registered_inherited, registry, ANIMAL), [7, 8]);
    }
}
