//! The record of an object that has one of .NET: what both sides have to know of it, in one place.
//!
//! A record has the number of the handle of its object in the table of the C ABI, which the object knows itself
//! (`FerroObject::record_number`), so that no object of FerroUI is larger for it, and none is looked up in a map. Records lie in
//! blocks that never move and are never given back: .NET keeps the address of one as long as it holds its object.

use ferroui_base::language_binding::{watched_by, Marks};
use ferroui_base::{FerroObject, Ref};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::{offset_of, size_of};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// The records of a block.
const BLOCK: usize = 1024;

/// The .NET object of an object, and what the two sides tell each other of it. .NET has the same struct (`FerroRecord`).
#[repr(C, align(64))]
pub struct Record {
    pub object: Cell<*const FerroObject>,
    /// The weak `GCHandle` of the object of .NET.
    pub data: Cell<*mut c_void>,
    /// The properties whose changes must be heard at once by somebody in FerroUI: their lower marks
    /// (`ferroui_base::language_binding::Marks`).
    pub watch: AtomicU64,
    /// What the values .NET wrote since the last look have an effect on.
    pub dirty: Cell<u32>,
    /// The members the class of .NET overrides.
    pub hooks: Cell<u32>,
    /// The events of the input the object has handlers for (`managed_input`).
    pub interest: Cell<u32>,
    /// The upper marks of those of `watch`.
    pub watch_high: AtomicU32,
    /// The address of the child a .NET template built, 0 for none.
    pub template_child: Cell<usize>,
    /// FerroUI tells .NET what happens to the element: it was made after its class was told.
    pub is_known: Cell<bool>,
    /// The element left the tree, and may wait for the collector of .NET, which writes this.
    pub has_left: Cell<bool>,
    /// The number .NET gives the class of its object.
    pub class: Cell<u16>,
    /// The upper marks of those of `heard`.
    pub heard_high: AtomicU32,
    /// The properties somebody in .NET listens to: .NET writes their marks, from any thread. FerroUI tells it no others.
    pub heard: AtomicU64,
}

const _: () = {
    assert!(size_of::<Record>() == 64 && offset_of!(Record, object) == 0 && offset_of!(Record, data) == 8);
    assert!(offset_of!(Record, watch) == 16 && offset_of!(Record, dirty) == 24 && offset_of!(Record, hooks) == 28 && offset_of!(Record, watch_high) == 36 && offset_of!(Record, has_left) == 49 && offset_of!(Record, class) == 50 && offset_of!(Record, heard_high) == 52 && offset_of!(Record, heard) == 56);
};

impl Record {
    #[inline]
    pub(crate) fn class(&self) -> u32 {
        self.class.get().into()
    }

    /// Whether somebody in .NET may listen to the property with a number on this object.
    #[inline]
    pub(crate) fn is_heard(&self, id: u32) -> bool {
        Marks { low: self.heard.load(Ordering::Relaxed), high: self.heard_high.load(Ordering::Relaxed) }.have(id)
    }

    /// The object, as long as .NET has not released it.
    pub(crate) fn object(&self) -> Option<Ref<FerroObject>> {
        let object = self.object.get();
        // SAFETY: .NET holds the object until it gives its record back, which clears the address.
        (!object.is_null()).then(|| unsafe { &*object }.to_ref())
    }

    /// Somebody hears these properties from now on.
    pub(crate) fn add_watch(&self, properties: Marks) {
        self.watch.fetch_or(properties.low, Ordering::Relaxed);
        self.watch_high.fetch_or(properties.high, Ordering::Relaxed);
    }

    fn new() -> Self {
        Self {
            object: Cell::new(std::ptr::null()),
            data: Cell::new(std::ptr::null_mut()),
            watch: AtomicU64::new(0),
            dirty: Cell::new(0),
            hooks: Cell::new(0),
            interest: Cell::new(0),
            watch_high: AtomicU32::new(0),
            template_child: Cell::new(0),
            is_known: Cell::new(false),
            has_left: Cell::new(false),
            class: Cell::new(0),
            heard_high: AtomicU32::new(0),
            heard: AtomicU64::new(0),
        }
    }
}

#[derive(Default)]
struct Records {
    /// The records of the blocks.
    blocks: Vec<&'static [Record]>,
    /// The records objects have now.
    alive: usize,
}

ferroui_base::ferro_thread_local! {
    static RECORDS: RefCell<Records> = RefCell::new(Records::default());
    /// Where the blocks are, for a look that borrows nothing.
    static BLOCKS: Cell<(*const &'static [Record], usize)> = const { Cell::new((std::ptr::null(), 0)) };
}

/// The record of an object, none for one .NET has no object for.
#[inline]
pub(crate) fn record_of(object: &FerroObject) -> Option<&'static Record> {
    let record = numbered(object.record_number());
    // The record goes with the last handle (`on_last_release`), so the number of an object finds no other's.
    debug_assert!(record.is_none_or(|record| std::ptr::eq(record.object.get(), object)));
    record
}

/// The record with the number of an object of this thread, none for one .NET has no object for.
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
    let record: &'static Record = unsafe { &(&*blocks.add(block))[number as usize % BLOCK] };
    (!record.object.get().is_null()).then_some(record)
}

/// Gives an object a record, or the one it has. The object has a handle.
pub(crate) fn give_record(object: &FerroObject) -> &'static Record {
    if let Some(record) = record_of(object) {
        return record;
    }
    let number = object.record_number() as usize;
    assert!(number != 0, "an object of .NET has a handle");
    let record: &'static Record = RECORDS.with(|records| {
        let mut records = records.borrow_mut();
        while records.blocks.len() <= number / BLOCK {
            // Before the first object has one: what hears of the objects writes to their records.
            crate::changes::listen();
            ferroui_capi::on_last_release(take_record);
            records.blocks.push(Vec::leak((0..BLOCK).map(|_| Record::new()).collect()));
            BLOCKS.with(|blocks| blocks.set((records.blocks.as_ptr(), records.blocks.len())));
        }
        records.alive += 1;
        &records.blocks[number / BLOCK][number % BLOCK]
    });
    record.object.set(object);
    record.add_watch(watched_by(object));
    record
}

/// Takes the record of an object back: .NET released it, or it has no handle any more.
pub(crate) fn take_record(object: &FerroObject) {
    let Some(record) = record_of(object) else { return };
    record.object.set(std::ptr::null());
    record.data.set(std::ptr::null_mut());
    record.watch.store(0, Ordering::Relaxed);
    record.watch_high.store(0, Ordering::Relaxed);
    let effects = record.dirty.replace(0);
    if effects != 0 {
        // .NET wrote a value and let go of the object before anything looked. The object may be shown on.
        crate::changes::leave(object, effects as u8);
    }
    record.hooks.set(0);
    record.interest.set(0);
    record.template_child.set(0);
    record.is_known.set(false);
    record.has_left.set(false);
    record.class.set(0);
    record.heard.store(0, Ordering::Relaxed);
    record.heard_high.store(0, Ordering::Relaxed);
    RECORDS.with(|records| records.borrow_mut().alive -= 1);
}

/// The records objects have now.
pub(crate) fn alive() -> usize {
    RECORDS.with(|records| records.borrow().alive)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ferroui_base::Upcast;

    #[test]
    fn an_object_finds_its_record_and_gives_it_back() {
        let objects: Vec<_> = (0..3 * BLOCK).map(|_| FerroObject::new()).collect();
        for (place, object) in objects.iter().enumerate() {
            // As the table of the handles does.
            object.set_record_number(place as u32 + 1);
            assert!(record_of(object).is_none());
            give_record(object).data.set((place + 1) as *mut c_void);
        }
        // The blocks did not move when others came.
        for (place, object) in objects.iter().enumerate() {
            assert_eq!(record_of(object).unwrap().data.get() as usize, place + 1);
            assert!(std::ptr::eq(record_of(object).unwrap().object.get(), &**object));
        }
        assert_eq!(alive(), objects.len());
        take_record(&objects[7]);
        assert!(record_of(&objects[7]).is_none());
        // The handle of another object gets the number.
        let other = FerroObject::new();
        other.set_record_number(8);
        assert!(give_record(&other).data.get().is_null());
        assert_eq!(alive(), objects.len());
    }

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn what_a_value_has_an_effect_on_outlives_the_record() {
        use ferroui_base::{language_binding::MEASURE, Size};
        use ferroui_capi::{ferro_init, ferro_release, handle_of, FERRO_OK};
        assert_eq!(ferro_init(), FERRO_OK);
        crate::changes::ferro_avalonia_changes();
        for is_told in [false, true] {
            let border = ferroui_controls::Border::new();
            border.measure(Size::new(100.0, 100.0));
            let object: &FerroObject = (*border).upcast();
            let handle = handle_of(object.to_ref()).unwrap();
            let record = give_record(object);
            // As .NET does when it writes a size nobody listens to.
            record.dirty.set(u32::from(MEASURE));
            assert!(border.is_measure_valid());
            if is_told {
                take_record(object);
            }
            assert_eq!(ferro_release(handle), FERRO_OK);
            assert!(record_of(object).is_none() && border.is_measure_valid());
            // What a layout does before it looks.
            crate::changes::take();
            assert!(!border.is_measure_valid());
        }
    }

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn a_record_goes_with_the_last_handle() {
        use ferroui_capi::{ferro_init, ferro_release, ferro_retain, handle_of, object_of, FERRO_OK};
        assert_eq!(ferro_init(), FERRO_OK);
        let object = FerroObject::new();
        let handle = handle_of(object.clone()).unwrap();
        give_record(&object).data.set(8 as *mut c_void);
        let before = alive();
        assert_eq!((ferro_retain(handle), ferro_release(handle)), (FERRO_OK, FERRO_OK));
        assert!(record_of(&object).is_some(), "it has a handle still");
        // Nobody told that the object of .NET is gone.
        assert_eq!(ferro_release(handle), FERRO_OK);
        assert_eq!((alive(), object.record_number()), (before - 1, 0));
        // The next object gets the number, and a record with nothing in it.
        let next = handle_of(FerroObject::new()).unwrap();
        let next_object = object_of(next).unwrap();
        assert_eq!(next_object.record_number(), handle as u32);
        assert!(record_of(&next_object).is_none());
        assert!(give_record(&next_object).data.get().is_null());
        assert_eq!(ferro_release(next), FERRO_OK);
    }
}
