//! The record of an object that has one of .NET: what both sides have to know of it, in one place.
//!
//! An object holds the number of its record in four bytes its value store does not use
//! (`FerroObject::record_number`), so that no object of FerroUI is larger for it, and none is looked up in a map. Records lie in
//! blocks that never move and are never given back: .NET keeps the address of one as long as it holds its object.

use ferroui_base::language_binding::watched_by;
use ferroui_base::{FerroObject, Ref};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::{offset_of, size_of};
use std::sync::atomic::{AtomicU64, Ordering};

/// The records of a block.
const BLOCK: usize = 1024;

/// The .NET object of an object, and what the two sides tell each other of it. .NET declares the same struct (`FerroRecord`).
#[repr(C, align(64))]
pub struct Record {
    object: Cell<*const FerroObject>,
    /// The weak `GCHandle` of the object of .NET.
    pub(crate) data: Cell<*mut c_void>,
    /// The properties whose changes must be heard at once, by their numbers modulo 64: by somebody in FerroUI or in .NET.
    /// .NET adds to them from any thread.
    pub(crate) watch: AtomicU64,
    /// What the values .NET wrote since the last look have an effect on.
    pub(crate) dirty: Cell<u32>,
    /// The members the class of .NET overrides.
    pub(crate) hooks: Cell<u32>,
    /// The events of the input the object has handlers for (`managed_input`).
    pub(crate) interest: Cell<u32>,
    number: Cell<u32>,
    /// The address of the child a .NET template built, 0 for none.
    pub(crate) template_child: Cell<usize>,
    /// FerroUI tells .NET what happens to the element.
    pub(crate) is_known: Cell<bool>,
    /// The number .NET gives the class of its object.
    class: Cell<u32>,
    /// Those of `watch` that somebody in .NET listens to: .NET writes them.
    pub(crate) heard: AtomicU64,
}

const _: () = {
    assert!(size_of::<Record>() == 64 && offset_of!(Record, object) == 0 && offset_of!(Record, data) == 8);
    assert!(offset_of!(Record, watch) == 16 && offset_of!(Record, dirty) == 24 && offset_of!(Record, hooks) == 28 && offset_of!(Record, class) == 52 && offset_of!(Record, heard) == 56);
};

impl Record {
    #[inline]
    pub(crate) fn class(&self) -> u32 {
        self.class.get()
    }

    /// The object, as long as .NET has not released it.
    pub(crate) fn object(&self) -> Option<Ref<FerroObject>> {
        let object = self.object.get();
        // SAFETY: .NET holds the object until it gives its record back, which clears the address.
        (!object.is_null()).then(|| unsafe { &*object }.to_ref())
    }

    fn new(number: u32) -> Self {
        Self {
            object: Cell::new(std::ptr::null()),
            data: Cell::new(std::ptr::null_mut()),
            watch: AtomicU64::new(0),
            dirty: Cell::new(0),
            hooks: Cell::new(0),
            interest: Cell::new(0),
            number: Cell::new(number),
            template_child: Cell::new(0),
            is_known: Cell::new(false),
            class: Cell::new(0),
            heard: AtomicU64::new(0),
        }
    }
}

#[derive(Default)]
struct Records {
    /// The first records of the blocks.
    blocks: Vec<&'static [Record]>,
    /// The numbers given out, and those that came back. The number 0 is no record.
    last: u32,
    free: Vec<u32>,
}

ferroui_base::ferro_thread_local! {
    static RECORDS: RefCell<Records> = RefCell::new(Records::default());
    /// Where the blocks are, for a look that borrows nothing.
    static BLOCKS: Cell<(*const &'static [Record], usize)> = const { Cell::new((std::ptr::null(), 0)) };
}

/// The record of an object, none for one .NET has no object for.
#[inline]
pub(crate) fn record_of(object: &FerroObject) -> Option<&'static Record> {
    numbered(object.record_number())
}

/// The record with a number an object of this thread has.
#[inline]
pub(crate) fn numbered(number: u32) -> Option<&'static Record> {
    if number == 0 {
        return None;
    }
    let (blocks, count) = BLOCKS.with(Cell::get);
    let block = number as usize / BLOCK;
    if block >= count {
        return None;
    }
    // SAFETY: `blocks` are the `count` blocks of this thread, set whenever they move.
    Some(unsafe { &(&*blocks.add(block))[number as usize % BLOCK] })
}

/// Gives an object a record, or the one it has.
pub(crate) fn give_record(object: &FerroObject) -> &'static Record {
    if let Some(record) = record_of(object) {
        return record;
    }
    let number = RECORDS.with(|records| {
        let mut records = records.borrow_mut();
        records.free.pop().unwrap_or_else(|| {
            records.last += 1;
            let first = (records.blocks.len() * BLOCK) as u32;
            if records.last >= first {
                let block: Vec<Record> = (0..BLOCK as u32).map(|place| Record::new(first + place)).collect();
                // Before the first object has one: what hears of the objects writes to their records.
                crate::changes::listen();
                records.blocks.push(Vec::leak(block));
                BLOCKS.with(|blocks| blocks.set((records.blocks.as_ptr(), records.blocks.len())));
            }
            records.last
        })
    });
    object.set_record_number(number);
    let record = numbered(number).expect("a block holds the number");
    record.object.set(object);
    record.watch.fetch_or(watched_by(object), Ordering::Relaxed);
    record
}

/// Takes the record of an object back: .NET released it.
pub(crate) fn take_record(object: &FerroObject) {
    let Some(record) = record_of(object) else { return };
    object.set_record_number(0);
    let number = record.number.get();
    record.object.set(std::ptr::null());
    record.data.set(std::ptr::null_mut());
    record.watch.store(0, Ordering::Relaxed);
    record.dirty.set(0);
    record.hooks.set(0);
    record.interest.set(0);
    record.template_child.set(0);
    record.is_known.set(false);
    record.class.set(0);
    record.heard.store(0, Ordering::Relaxed);
    RECORDS.with(|records| records.borrow_mut().free.push(number));
}

/// The records objects have now.
pub(crate) fn alive() -> usize {
    RECORDS.with(|records| {
        let records = records.borrow();
        records.last as usize - records.free.len()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_finds_its_record_and_gives_it_back() {
        let objects: Vec<_> = (0..3 * BLOCK).map(|_| FerroObject::new()).collect();
        assert!(record_of(&objects[0]).is_none());
        for (place, object) in objects.iter().enumerate() {
            give_record(object).data.set((place + 1) as *mut c_void);
        }
        // The blocks did not move when others came.
        for (place, object) in objects.iter().enumerate() {
            assert_eq!(record_of(object).unwrap().data.get() as usize, place + 1);
            assert!(std::ptr::eq(record_of(object).unwrap().object.get(), &**object));
        }
        let number = objects[7].record_number();
        take_record(&objects[7]);
        assert!(record_of(&objects[7]).is_none());
        let other = FerroObject::new();
        assert!(give_record(&other).data.get().is_null());
        assert_eq!(other.record_number(), number, "a number that came back is given again");
    }
}
