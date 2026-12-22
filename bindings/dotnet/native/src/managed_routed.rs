//! What the classes of .NET have registered of events: the tables of `RoutedEventRegistry`.
//!
//! An event is an object of .NET and goes by its place there, a class by the address of its type. A question about a class is about that class alone, as a class does not
//! have the events of those it derives from.
//!
//! Every thread may register and ask, as .NET runs the constructor of a class where the class is used first.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// The classes of a registry in the order they came, each with its events in that order.
type Classes = Vec<(isize, Vec<i32>)>;

/// The registries by number less one: `None` for one .NET has let go, or that has nothing.
static REGISTRIES: Mutex<Vec<Option<Classes>>> = Mutex::new(Vec::new());

/// The registries, which are whole whatever a thread did that ended in a panic.
fn registries() -> MutexGuard<'static, Vec<Option<Classes>>> {
    REGISTRIES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Does something with the place of a registry, and nothing for a number that is none.
fn with<R: Default>(routed: i32, call: impl FnOnce(&mut Option<Classes>) -> R) -> R {
    let at = usize::try_from(routed).ok().and_then(|number| number.checked_sub(1));
    at.and_then(|at| registries().get_mut(at).map(call)).unwrap_or_default()
}

/// Writes the places of events, as far as there is room, and gives their count.
///
/// # Safety
/// `numbers` has room for `capacity` numbers.
unsafe fn give<'a>(events: impl Iterator<Item = &'a i32>, numbers: *mut i32, capacity: i32) -> i32 {
    let mut count = 0;
    for event in events {
        if count < capacity {
            // SAFETY: the caller has room for as many.
            unsafe { numbers.add(count as usize).write(*event) };
        }
        count += 1;
    }
    count
}

/// A new registry, by its number.
#[no_mangle]
pub extern "C" fn ferro_avalonia_routed_new() -> i32 {
    let mut registries = registries();
    registries.push(None);
    registries.len() as i32
}

/// .NET has let a registry go.
#[no_mangle]
pub extern "C" fn ferro_avalonia_routed_free(routed: i32) {
    with(routed, |registry| *registry = None);
}

/// A class has one event more.
#[no_mangle]
pub extern "C" fn ferro_avalonia_routed_register(routed: i32, type_: isize, place: i32) {
    with(routed, |registry| {
        let classes = registry.get_or_insert_with(Vec::new);
        // The events of a class come together, so that it is mostly the last one.
        match classes.iter_mut().rev().find(|class| class.0 == type_) {
            Some(class) => class.1.push(place),
            None => classes.push((type_, vec![place])),
        }
    });
}

/// The events of all classes.
///
/// # Safety
/// `numbers` has room for `capacity` numbers. The answer is how many there are.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_routed_get_all_registered(routed: i32, numbers: *mut i32, capacity: i32) -> i32 {
    // SAFETY: as the caller says.
    with(routed, |registry| unsafe { give(registry.iter().flatten().flat_map(|class| &class.1), numbers, capacity) })
}

/// The events of a class.
///
/// # Safety
/// `numbers` has room for `capacity` numbers. The answer is how many there are.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_routed_get_registered(routed: i32, type_: isize, numbers: *mut i32, capacity: i32) -> i32 {
    with(routed, |registry| {
        let class = registry.iter().flatten().find(|class| class.0 == type_);
        // SAFETY: as the caller says.
        unsafe { give(class.into_iter().flat_map(|class| &class.1), numbers, capacity) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUTTON: isize = 0x1000;
    const SLIDER: isize = 0x2000;

    fn numbers(ask: impl Fn(*mut i32, i32) -> i32) -> Vec<i32> {
        let mut all = vec![0; 8];
        let count = ask(all.as_mut_ptr(), 8);
        all.truncate(count as usize);
        all
    }

    #[test]
    fn the_events_are_in_the_order_of_their_classes() {
        let routed = ferro_avalonia_routed_new();
        for (type_, place) in [(BUTTON, 3), (SLIDER, 1), (BUTTON, 2)] {
            ferro_avalonia_routed_register(routed, type_, place);
        }
        // SAFETY: there is room for eight numbers, and for one where only one is asked for.
        unsafe {
            assert_eq!(numbers(|at, room| ferro_avalonia_routed_get_all_registered(routed, at, room)), [3, 2, 1]);
            assert_eq!(numbers(|at, room| ferro_avalonia_routed_get_registered(routed, BUTTON, at, room)), [3, 2]);
            assert!(numbers(|at, room| ferro_avalonia_routed_get_registered(routed, 0x3000, at, room)).is_empty());
            let mut one = [0];
            assert_eq!((ferro_avalonia_routed_get_registered(routed, BUTTON, one.as_mut_ptr(), 1), one), (2, [3]));
        }
        ferro_avalonia_routed_free(routed);
        // SAFETY: as above.
        assert!(numbers(|at, room| unsafe { ferro_avalonia_routed_get_all_registered(routed, at, room) }).is_empty());
    }
}
