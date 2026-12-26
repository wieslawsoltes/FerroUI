//! The names selectors test, as numbers: a class that a compiled selector names, and an element name. Both are given once
//! and last for the life of the thread. The first classes are bits of a mask too.

use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};

/// The classes of an element that selectors name, a bit for each.
pub(crate) type Mask = u128;

/// The classes that have a bit. Those with a higher number are kept as a list.
const BITS: u32 = Mask::BITS;

crate::ferro_thread_local! {
    static CLASSES: RefCell<FxHashMap<Box<str>, u32>> = RefCell::new(FxHashMap::default());
    static NAMES: RefCell<FxHashMap<Box<str>, u32>> = RefCell::new(FxHashMap::default());
    /// The [marks](text_mark) of the classes, by their numbers.
    static MARKS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    /// Moves with each class that gets a number: a mask made before is made again. Never zero, the mark of no mask.
    static EPOCH: Cell<u32> = const { Cell::new(1) };
}

#[inline]
pub(crate) fn epoch() -> u32 {
    EPOCH.with(Cell::get)
}

/// One of 64 bits for the text of a class, from its length, its middle and its end. Whether a class is one of a few others is asked with it first: most of
/// those that are none of them have a mark that none of them has, and are not looked for.
#[inline]
pub(crate) fn text_mark(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let Some(last) = bytes.last() else { return 1 };
    1 << ((bytes.len() * 5 + usize::from(bytes[bytes.len() / 2]) * 3 + usize::from(*last) * 7) % 64)
}

/// The marks of these classes together.
pub(super) fn marks_of(classes: &[u32]) -> u64 {
    MARKS.with(|marks| {
        let marks = marks.borrow();
        classes.iter().fold(0, |all, class| all | marks[*class as usize])
    })
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// How often a class was looked for by its text.
    pub(crate) static LOOKED_UP: Cell<u32> = const { Cell::new(0) };
}

/// The number of a class, if a compiled selector names it.
pub(crate) fn class_number(name: &str) -> Option<u32> {
    #[cfg(test)]
    LOOKED_UP.set(LOOKED_UP.get() + 1);
    CLASSES.with(|classes| classes.borrow().get(name).copied())
}

/// The bit of a class, 0 for one whose number is too high for it.
#[inline]
pub(crate) fn bit(class: u32) -> Mask {
    if class < BITS { 1 << class } else { 0 }
}

/// The number of a class that a selector names, given now if it has none.
pub(super) fn name_class(name: &str) -> u32 {
    if let Some(number) = class_number(name) {
        return number;
    }
    CLASSES.with(|classes| {
        let mut classes = classes.borrow_mut();
        let number = classes.len() as u32;
        classes.insert(name.into(), number);
        MARKS.with(|marks| marks.borrow_mut().push(text_mark(name)));
        EPOCH.with(|epoch| epoch.set(epoch.get().wrapping_add(1).max(1)));
        number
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
