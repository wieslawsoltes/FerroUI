//! The names selectors test, as numbers: a class that a compiled selector names has a bit, an element name a number.
//! Both are given once and last for the life of the thread.

use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};

/// The classes of an element that selectors name, a bit for each.
pub(crate) type Mask = u128;

/// Classes beyond this many have no bit: what names them is tested on the list of the element.
const MAX_BITS: usize = 128;

crate::ferro_thread_local! {
    static CLASSES: RefCell<FxHashMap<Box<str>, u8>> = RefCell::new(FxHashMap::default());
    static NAMES: RefCell<FxHashMap<Box<str>, u32>> = RefCell::new(FxHashMap::default());
    /// Moves with each class that gets a bit: a mask made before is made again. Never zero, the mark of no mask.
    static EPOCH: Cell<u32> = const { Cell::new(1) };
}

#[inline]
pub(crate) fn epoch() -> u32 {
    EPOCH.with(Cell::get)
}

/// The bit of a class, if a compiled selector names it.
pub(crate) fn class_bit(name: &str) -> Mask {
    CLASSES.with(|classes| classes.borrow().get(name).map_or(0, |bit| 1 << bit))
}

/// The bit of a class that a selector names, given now if it has none. `None` when all are taken.
pub(super) fn name_class(name: &str) -> Option<Mask> {
    CLASSES.with(|classes| {
        let mut classes = classes.borrow_mut();
        if let Some(bit) = classes.get(name) {
            return Some(1 << bit);
        }
        let bit = classes.len();
        if bit >= MAX_BITS {
            return None;
        }
        classes.insert(name.into(), bit as u8);
        EPOCH.with(|epoch| epoch.set(epoch.get().wrapping_add(1).max(1)));
        Some(1 << bit)
    })
}

/// The number of an element name, 0 for one that no compiled selector names.
pub(super) fn element_name(name: &str) -> u32 {
    NAMES.with(|names| names.borrow().get(name).copied().unwrap_or(0))
}

/// Gives a name that a selector tests its number.
pub(super) fn name_element(name: &str) {
    NAMES.with(|names| {
        let mut names = names.borrow_mut();
        if !names.contains_key(name) {
            let number = names.len() as u32 + 1;
            names.insert(name.into(), number);
        }
    });
}
