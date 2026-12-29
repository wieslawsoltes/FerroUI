//! What the elements that one step of a template makes have in common: the properties the template gives values, in their order, with what each follows.
//!
//! The elements of a template differ in their values and not in which properties have one. So the list of the properties is there once for all of them
//! ([`TemplateShape`]), and an element has only its values, in the same order, and how many items of the list are its own. Nobody says beforehand which
//! list an element will have: it follows the list of the element of its class before it for as long as it gets the same properties, and goes over to
//! another one that began the same way where it does not. The list also says how many values there will be, so that the room for them is made once.
//!
//! The laws: `formal/FerroLean/Src/FerroUIBase/TemplateShape.lean`.

use super::bloom_bit;
use crate::{FerroObject, FerroProperty};
use std::cell::{Cell, RefCell, UnsafeCell};
use std::rc::Rc;

/// The number of no property.
const NOTHING: u32 = u32::MAX;
/// How many property IDs live inline inside [`TemplateShape`] to avoid chasing the `ids` vector on typed reads.
const INLINE_SHAPE_IDS: usize = 8;

/// One property of a template.
#[derive(Clone, Copy)]
pub(crate) struct ShapeItem {
    pub id: u32,
    /// Its place among the entries of the frame for the values of the template: how many were there when it came.
    pub at: u32,
    pub property: &'static FerroProperty,
    /// The property of the templated parent it follows.
    pub source: Option<&'static FerroProperty>,
    /// The number of `source`, compared for each change of the templated parent: [`NOTHING`] where the property follows none.
    source_id: u32,
}

impl ShapeItem {
    pub fn new(property: &'static FerroProperty, at: u32, source: Option<&'static FerroProperty>) -> Self {
        Self { id: property.id(), at, property, source, source_id: source.map_or(NOTHING, FerroProperty::id) }
    }

    #[inline]
    fn follows(&self, source: u32) -> bool {
        self.source_id == source
    }
}

impl PartialEq for ShapeItem {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.at == other.at && self.source_id == other.source_id
    }
}

/// The properties of the elements of a class, in the order in which their templates give them.
///
/// Items are only ever added at the end, so what an element that counts some of them sees stays.
pub(crate) struct TemplateShape {
    /// First [`INLINE_SHAPE_IDS`] property IDs kept inline at offset 0 for zero-indirection lookup.
    first_ids: UnsafeCell<[u32; INLINE_SHAPE_IDS]>,
    items: RefCell<Vec<ShapeItem>>,
    /// The property IDs of `items`, kept in lockstep for compact non-reentrant lookup on typed reads.
    ids: RefCell<Vec<u32>>,
    /// Bits of the properties followed ([`bloom_bit`]), of all items.
    sources: Cell<u64>,
    /// The lists that have as many items in common with this one as the number says, and go on with another.
    others: RefCell<Vec<(u32, Rc<TemplateShape>)>>,
}

impl Default for TemplateShape {
    fn default() -> Self {
        Self {
            first_ids: UnsafeCell::new([NOTHING; INLINE_SHAPE_IDS]),
            items: RefCell::default(),
            ids: RefCell::default(),
            sources: Cell::new(0),
            others: RefCell::default(),
        }
    }
}

crate::ferro_thread_local! {
    /// The first list of each class, by the address of its type.
    static SHAPES: RefCell<Vec<(usize, Rc<TemplateShape>)>> = const { RefCell::new(Vec::new()) };
}

impl TemplateShape {
    /// The list to begin with for an object.
    pub fn of(object: &FerroObject) -> Rc<Self> {
        let class = std::ptr::from_ref(object.get_type()).addr();
        SHAPES.with(|shapes| {
            let mut shapes = shapes.borrow_mut();
            match shapes.binary_search_by_key(&class, |(class, _)| *class) {
                Ok(at) => shapes[at].1.clone(),
                Err(at) => {
                    let shape = Rc::<Self>::default();
                    shapes.insert(at, (class, shape.clone()));
                    shape
                }
            }
        })
    }

    /// The list of an element that has the first `count` items of this one and gets `item` now, `None` where it is this one, and whether an element
    /// before it had the same items.
    pub fn after(&self, count: usize, item: ShapeItem) -> (Option<Rc<Self>>, bool) {
        let mut items = self.items.borrow_mut();
        match items.get(count) {
            Some(known) if *known == item => return (None, true),
            Some(_) => {}
            None => {
                debug_assert_eq!(items.len(), count, "nobody has more items than the list");
                items.push(item);
                self.ids.borrow_mut().push(item.id);
                if count < INLINE_SHAPE_IDS {
                    // SAFETY: single-threaded UI store; `first_ids[count]` is only read by elements whose `count > index`.
                    unsafe { (*self.first_ids.get())[count] = item.id };
                }
                self.sources.set(self.sources.get() | item.source.map_or(0, |source| bloom_bit(source.id())));
                return (None, false);
            }
        }
        let mut others = self.others.borrow_mut();
        let known = others.iter().find(|(common, other)| *common as usize == count && other.items.borrow()[count] == item);
        if let Some((_, other)) = known {
            return (Some(other.clone()), true);
        }
        let mut own = Vec::with_capacity(count + 1);
        own.extend_from_slice(&items[..count]);
        own.push(item);
        let ids: Vec<u32> = own.iter().map(|entry| entry.id).collect();
        let mut first = [NOTHING; INLINE_SHAPE_IDS];
        let copy = ids.len().min(INLINE_SHAPE_IDS);
        first[..copy].copy_from_slice(&ids[..copy]);
        let sources = own.iter().filter_map(|item| item.source).fold(0, |bits, source| bits | bloom_bit(source.id()));
        let other = Rc::new(Self {
            first_ids: UnsafeCell::new(first),
            items: RefCell::new(own),
            ids: RefCell::new(ids),
            sources: Cell::new(sources),
            others: RefCell::default(),
        });
        others.push((count as u32, other.clone()));
        (Some(other), false)
    }

    /// How many items the element had that followed the list the farthest.
    pub fn longest(&self) -> usize {
        self.items.borrow().len()
    }

    pub fn item(&self, at: usize) -> ShapeItem {
        self.items.borrow()[at]
    }

    /// The place of a property among the first `count`.
    #[inline]
    pub fn place_of(&self, count: usize, id: u32) -> Option<usize> {
        self.ids.borrow()[..count].iter().position(|&known| known == id)
    }

    /// The first property ID of this shape, without borrowing `RefCell`.
    ///
    /// # Safety
    /// At least one item has been added to this shape, and `after` is not running concurrently.
    #[inline(always)]
    pub(crate) unsafe fn first_id_unchecked(&self) -> u32 {
        // SAFETY: `first_ids[0]` is written once on the first `after` call and never mutated afterward.
        unsafe { (*self.first_ids.get())[0] }
    }

    /// The place of a property among `1..count`, without borrowing `RefCell`.
    ///
    /// # Safety
    /// No code mutating `TemplateShape` (`after`) runs concurrently on this thread, and `1 < count <= self.ids.borrow().len()`.
    #[inline(always)]
    pub(crate) unsafe fn place_after_first_unchecked(&self, count: usize, id: u32) -> Option<usize> {
        debug_assert!(count > 1);
        debug_assert!(self.ids.try_borrow().is_ok());
        // SAFETY: `first_ids`/`ids` are append-only in `after`.
        let ptr = if count <= INLINE_SHAPE_IDS {
            unsafe { (*self.first_ids.get()).as_ptr() }
        } else {
            let ids = unsafe { &*self.ids.as_ptr() };
            debug_assert!(count <= ids.len());
            ids.as_ptr()
        };
        let mut at = 1;
        loop {
            // SAFETY: `at < count <= len`.
            if unsafe { *ptr.add(at) } == id {
                return Some(at);
            }
            at += 1;
            if at == count {
                return None;
            }
        }
    }

    /// The place of a property among the first `count`, without borrowing `RefCell`.
    ///
    /// # Safety
    /// No code mutating `TemplateShape` (`after`) runs concurrently on this thread, and `0 < count <= self.ids.borrow().len()`.
    #[inline(always)]
    pub(crate) unsafe fn place_of_unchecked(&self, count: usize, id: u32) -> Option<usize> {
        debug_assert!(count > 0);
        if unsafe { self.first_id_unchecked() } == id {
            return Some(0);
        }
        if count <= 1 {
            return None;
        }
        unsafe { self.place_after_first_unchecked(count, id) }
    }

    /// The place, from `from` on, of the next property that follows `source`.
    pub fn next_that_follows(&self, from: usize, count: usize, source: u32) -> Option<usize> {
        self.items.borrow()[..count].iter().skip(from).position(|item| item.follows(source)).map(|at| from + at)
    }

    /// Calls `each` with the first `count` items.
    pub fn for_each(&self, count: usize, each: impl FnMut(&ShapeItem)) {
        self.items.borrow()[..count].iter().for_each(each);
    }

    /// How many of the first `count` follow a property.
    pub fn followers(&self, count: usize) -> u32 {
        self.items.borrow()[..count].iter().filter(|item| item.source.is_some()).count() as u32
    }

    /// Whether one of the first `count` follows the property `source`.
    #[inline]
    pub fn is_followed(&self, count: usize, source: u32) -> bool {
        self.sources.get() & bloom_bit(source) != 0 && self.items.borrow()[..count].iter().any(|item| item.follows(source))
    }

    /// How many of the first `count` follow the property `source`.
    #[inline]
    pub fn times_followed(&self, count: usize, source: u32) -> usize {
        if self.sources.get() & bloom_bit(source) == 0 {
            return 0;
        }
        self.items.borrow()[..count].iter().filter(|item| item.follows(source)).count()
    }

    #[cfg(test)]
    pub fn sources(&self, count: usize) -> Vec<Option<u32>> {
        self.items.borrow()[..count].iter().map(|item| item.source.map(FerroProperty::id)).collect()
    }
}

#[cfg(test)]
#[path = "template_shape_tests.rs"]
mod tests;
