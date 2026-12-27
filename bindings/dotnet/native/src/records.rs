//! The record of an object that has one of .NET: what both sides have to know of it, in one place.
//!
//! A record has the number of the handle of its object in the table of the C ABI, which the object knows itself
//! (`FerroObject::record_number`), so that no object of FerroUI is larger for it, and none is looked up in a map. Records lie in
//! blocks that never move and are never given back: .NET keeps the address of one as long as it holds its object.

use crate::managed::Made;
use crate::managed_calls::HOOK_UPDATING;
use ferroui_base::language_binding::{watched_by, Marks};
use ferroui_base::{FerroObject, Ref};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::{offset_of, size_of};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};

/// The records of a block, of which .NET has the same number (`FerroTrees.Record`).
const BLOCK: usize = 1024;

/// A mark of a record: FerroUI tells .NET what happens to the element, for its class was told before the element was made, or .NET told of it itself. [`Record::is_known`] reads it.
const KNOWN: u8 = 1;
/// Another one: something is in a table by the address of the object.
const HELD: u8 = 1 << 1;
/// Another one: .NET waits for the end of the updates that run ([`Record::updates`]).
const WAITS: u8 = 1 << 2;
/// Another one: .NET is about to make its object, with others ([`Record::is_due`]).
const DUE: u8 = 1 << 3;
/// Another one, of one that is due: it has to be connected once it has its object ([`Record::set_due`]).
const CONNECTS: u8 = 1 << 4;

/// The .NET object of an object, and what the two sides tell each other of it. .NET has the same struct (`FerroRecord`).
/// On 64-bit systems it is a line of the memory of the processor.
#[repr(C)]
#[cfg_attr(target_pointer_width = "64", repr(align(64)))]
pub struct Record {
    pub object: Cell<*const FerroObject>,
    /// The weak `GCHandle` of the object of .NET.
    pub data: Cell<*mut c_void>,
    /// The properties whose changes must be heard at once by somebody in FerroUI: their lower marks
    /// (`ferroui_base::language_binding::Marks`).
    pub watch: AtomicU64,
    /// What the values .NET wrote since the last look have an effect on, and from bit 16 the ID of a property of FerroUI that gets one of them,
    /// which lies beside that of .NET (`changes::give`).
    pub dirty: Cell<u32>,
    /// The members the class of .NET overrides, and whether updates run now ([`HOOK_UPDATING`]).
    pub hooks: Cell<u32>,
    /// The events of the input the object has handlers for (`managed_input`).
    pub interest: Cell<u32>,
    /// The upper marks of those of `watch`.
    pub watch_high: AtomicU32,
    /// The address of the child a .NET template built, 0 for none.
    pub template_child: Cell<usize>,
    /// What is so of the object, a bit for each: 1 where FerroUI tells .NET what happens to it, the others for FerroUI alone.
    pub marks: Cell<u8>,
    /// The element left the tree, and may wait for the collector of .NET, which takes it back on a thread of its own ([`Record::leave`]).
    pub has_left: AtomicBool,
    /// The number .NET gives the class of its object.
    pub class: Cell<u16>,
    /// The upper marks of those of `heard`.
    pub heard_high: AtomicU32,
    /// The properties somebody in .NET listens to: .NET writes their marks, from any thread. FerroUI tells it no others.
    pub heard: AtomicU64,
}

// .NET steps from one record to the next by the size of its fields.
const _: () = assert!(size_of::<Record>() == offset_of!(Record, heard) + size_of::<u64>());
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<Record>() == 64 && offset_of!(Record, object) == 0 && offset_of!(Record, data) == 8);
    assert!(offset_of!(Record, watch) == 16 && offset_of!(Record, dirty) == 24 && offset_of!(Record, hooks) == 28 && offset_of!(Record, watch_high) == 36 && offset_of!(Record, marks) == 48 && offset_of!(Record, has_left) == 49 && offset_of!(Record, class) == 50 && offset_of!(Record, heard_high) == 52 && offset_of!(Record, heard) == 56);
};

impl Record {
    #[inline]
    pub(crate) fn class(&self) -> u32 {
        self.class.get().into()
    }

    /// The properties somebody in .NET listens to on this object.
    #[inline]
    pub(crate) fn heard(&self) -> Marks {
        Marks { low: self.heard.load(Ordering::Relaxed), high: self.heard_high.load(Ordering::Relaxed) }
    }

    /// The object, as long as .NET has not released it.
    pub(crate) fn object(&self) -> Option<Ref<FerroObject>> {
        let object = self.object.get();
        // SAFETY: .NET holds the object until it gives its record back, which clears the address.
        (!object.is_null()).then(|| unsafe { &*object }.to_ref())
    }

    /// The members the class of .NET overrides.
    #[inline]
    pub(crate) fn hooks(&self) -> u32 {
        self.hooks.get() & !HOOK_UPDATING
    }

    pub(crate) fn set_hooks(&self, hooks: u32) {
        self.hooks.set(hooks | self.hooks.get() & HOOK_UPDATING);
    }

    #[inline]
    fn has(&self, mark: u8) -> bool {
        self.marks.get() & mark != 0
    }

    #[inline]
    fn mark(&self, mark: u8) {
        self.marks.set(self.marks.get() | mark);
    }

    /// It does from now on.
    #[inline]
    pub(crate) fn know(&self) {
        self.mark(KNOWN);
    }

    /// So many updates run now, of which .NET reads that there are some. Whether it waited for all to end but the one it began itself.
    pub(crate) fn updates(&self, count: i32) -> bool {
        let is_over = count == 1 && self.has(WAITS);
        if is_over {
            self.marks.set(self.marks.get() & !WAITS);
        }
        let hooks = self.hooks();
        self.hooks.set(if count > 0 { hooks | HOOK_UPDATING } else { hooks });
        is_over
    }

    /// .NET waits for the end of the updates that run.
    pub(crate) fn wait(&self) {
        self.mark(WAITS);
    }

    /// Whether .NET is about to make the object, which it has a handle and a weak one for by now: who asks for it meanwhile gets no others.
    pub(crate) fn is_due(&self) -> bool {
        self.has(DUE)
    }

    /// .NET makes the object now; `connects` is told when it has.
    pub(crate) fn set_due(&self, connects: bool) {
        self.marks.set(self.marks.get() | if connects { DUE | CONNECTS } else { DUE });
    }

    /// .NET has made the object that was due: whether it has to be connected, `None` where none was due.
    pub(crate) fn end_due(&self) -> Option<bool> {
        let marks = self.marks.replace(self.marks.get() & !(DUE | CONNECTS));
        (marks & DUE != 0).then_some(marks & CONNECTS != 0)
    }

    /// The element is in no tree any more, and counts among those that may wait for the collector.
    pub(crate) fn leave(&self) {
        if !self.has_left.swap(true, Ordering::Relaxed) {
            LEFT.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The element is in a tree again, or .NET let go of it: it waits for nobody. Whoever takes the mark away counts it down, once.
    pub(crate) fn unleave(&self) {
        if self.has_left.load(Ordering::Relaxed) && self.has_left.swap(false, Ordering::Relaxed) {
            LEFT.fetch_sub(1, Ordering::Relaxed);
        }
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
            marks: Cell::new(0),
            has_left: AtomicBool::new(false),
            class: Cell::new(0),
            heard_high: AtomicU32::new(0),
            heard: AtomicU64::new(0),
        }
    }
}

/// Where the records of a thread are: `count` blocks of [`BLOCK`], in the order of the numbers. .NET reads the record of an object it has
/// the address of there, by the number in the object (`ferroui_base::language_binding::TreePlaces::number`).
#[repr(C)]
pub struct RecordBlocks {
    pub first: Cell<*const *const Record>,
    pub count: Cell<usize>,
}

/// The records of the thread of the interface, for the life of the process.
#[no_mangle]
pub extern "C" fn ferro_avalonia_record_blocks() -> *const RecordBlocks {
    BLOCKS.with(std::ptr::from_ref)
}

/// The records whose element left its tree (`has_left`), of all threads: .NET takes an element away where its object is gone.
pub(crate) static LEFT: &AtomicI32 = &WAITING[0];
/// How many of them there may be until the collector is asked (`managed_collected`).
pub(crate) static MOST: &AtomicI32 = &WAITING[1];
/// Whether the collector is to look at the newest objects of .NET: 1 where it is, 2 once .NET asked it, until the look after it.
pub(crate) static IS_DUE: &AtomicI32 = &WAITING[2];
/// All of them, one behind the other, where .NET reads and writes them.
pub(crate) static WAITING: [AtomicI32; 3] = [AtomicI32::new(0), AtomicI32::new(crate::managed_collected::LEAST), AtomicI32::new(0)];

ferroui_base::ferro_thread_local! {
    /// The first record of each block.
    static RECORDS: RefCell<Vec<*const Record>> = const { RefCell::new(Vec::new()) };
    /// The records objects have now.
    static ALIVE: Cell<usize> = const { Cell::new(0) };
    /// Where the blocks are, for a look that borrows nothing.
    static BLOCKS: RecordBlocks = const { RecordBlocks { first: Cell::new(std::ptr::null()), count: Cell::new(0) } };
    /// Something was put into a table for an object without a record ([`hold`]), which happens to few programs.
    static HOLDS_BEFORE: Cell<bool> = const { Cell::new(false) };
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
    if number == 0 { None } else { blocks().numbered(number) }
}

/// The records of this thread, for who asks for several.
#[inline]
pub(crate) fn blocks() -> &'static RecordBlocks {
    // SAFETY: it has nothing to drop, so it is there as long as its thread, and a reference to cells goes to no other one.
    BLOCKS.with(|blocks| unsafe { &*std::ptr::from_ref(blocks) })
}

/// The record with a number, whoever has it, where there is a block with it.
#[inline]
fn place_of(number: usize) -> Option<&'static Record> {
    BLOCKS.with(|blocks| blocks.place_of(number))
}

impl RecordBlocks {
    /// As [`numbered`].
    #[inline]
    pub(crate) fn numbered(&self, number: u32) -> Option<&'static Record> {
        if number == 0 {
            return None;
        }
        self.place_of(number as usize).filter(|record| !record.object.get().is_null())
    }

    #[inline]
    fn place_of(&self, number: usize) -> Option<&'static Record> {
        // SAFETY: `first` are the `count` blocks of this thread, set whenever they move, and none is given back.
        (number / BLOCK < self.count.get()).then(|| unsafe { &*(*self.first.get().add(number / BLOCK)).add(number % BLOCK) })
    }
}

/// Gives an object a record, or the one it has. The object has a handle.
pub(crate) fn give_record(object: &FerroObject) -> &'static Record {
    record_of(object).unwrap_or_else(|| {
        ALIVE.with(|alive| alive.set(alive.get() + 1));
        BLOCKS.with(|blocks| blocks.begin(object, watched_by(object)))
    })
}

/// Gives objects that have a handle their records, or those they have, with one look at the blocks for all of them. `watched` says what FerroUI has to hear at
/// once of one that has none, and `given` hears each with its record.
pub(crate) fn give_records(made: &mut [Made], watched: impl Fn(&FerroObject) -> Marks, mut given: impl FnMut(&FerroObject, &'static Record)) {
    let count = BLOCKS.with(|blocks| {
        let mut count = 0;
        for one in made {
            // SAFETY: the handle keeps the object.
            let object = unsafe { &*one.object };
            // One that told .NET something while it was made has its record.
            let record = blocks.place_of(object.record_number() as usize).filter(|record| !record.object.get().is_null()).unwrap_or_else(|| {
                count += 1;
                blocks.begin(object, watched(object))
            });
            one.record = record;
            given(object, record);
        }
        count
    });
    ALIVE.with(|alive| alive.set(alive.get() + count));
}

impl RecordBlocks {
    /// The record nobody has with the number of an object is the one of the object from now on.
    #[inline]
    fn begin(&self, object: &FerroObject, watch: Marks) -> &'static Record {
        let number = object.record_number() as usize;
        assert!(number != 0, "an object of .NET has a handle");
        let record = self.place_of(number).unwrap_or_else(|| add_block(number));
        // Nobody else writes to it before there is an object, and the one before left nothing.
        record.watch.store(watch.low, Ordering::Relaxed);
        record.watch_high.store(watch.high, Ordering::Relaxed);
        record.object.set(object);
        record
    }
}

/// Makes blocks up to the one of a record.
#[cold]
fn add_block(number: usize) -> &'static Record {
    RECORDS.with(|records| {
        let mut records = records.borrow_mut();
        while records.len() <= number / BLOCK {
            // Before the first object has one: what hears of the objects writes to their records.
            crate::changes::listen();
            ferroui_capi::on_last_release(take_record);
            records.push(Vec::leak((0..BLOCK).map(|_| Record::new()).collect()).as_ptr());
            BLOCKS.with(|blocks| {
                blocks.first.set(records.as_ptr());
                blocks.count.set(records.len());
            });
        }
    });
    place_of(number).expect("the block is there")
}

/// Something is in a table by the address of an object from now on, which is looked for when .NET lets go of it (`managed::forget`). For one
/// without a record, those that get one from then on are looked for ([`hold_from_before`]).
pub(crate) fn hold(object: &FerroObject) {
    match record_of(object) {
        Some(record) => record.mark(HELD),
        None => HOLDS_BEFORE.with(|holds| holds.set(true)),
    }
}

/// An object FerroUI made got its record: something may be in a table for it from before.
pub(crate) fn hold_from_before(object: &FerroObject) {
    if HOLDS_BEFORE.with(Cell::get) {
        hold(object);
    }
}

/// Takes the records of objects back .NET has no object for any more, with one look at the blocks for all of them: for each its number and what its record
/// has for the object of .NET that is gone, or another by now. `held` hears the addresses of those something is in a table by.
pub(crate) fn take_from(gone: impl Iterator<Item = (u32, *mut c_void)>, mut held: impl FnMut(usize)) {
    let count = BLOCKS.with(|blocks| {
        let mut count = 0;
        for (number, data) in gone.filter(|(number, data)| *number != 0 && !data.is_null()) {
            let Some(record) = blocks.place_of(number as usize).filter(|record| record.data.get() == data && !record.object.get().is_null()) else { continue };
            let (object, is_held) = (record.object.get(), record.has(HELD));
            // SAFETY: .NET holds the object until it gives its record back, which clears the address.
            record.end(unsafe { &*object });
            count += 1;
            if is_held {
                held(object as usize);
            }
        }
        count
    });
    ALIVE.with(|alive| alive.set(alive.get() - count));
}

/// Takes the record of an object back: .NET released it, or it has no handle any more.
pub(crate) fn take_record(object: &FerroObject) {
    let Some(record) = record_of(object) else { return };
    record.end(object);
    ALIVE.with(|alive| alive.set(alive.get() - 1));
}

impl Record {
    /// Nobody has it any more: it is as a new one.
    fn end(&self, object: &FerroObject) {
        self.object.set(std::ptr::null());
        self.data.set(std::ptr::null_mut());
        self.watch.store(0, Ordering::Relaxed);
        self.watch_high.store(0, Ordering::Relaxed);
        let noted = self.dirty.replace(0);
        if noted != 0 {
            // .NET wrote a value and let go of the object before anything looked. The object may be shown on.
            crate::changes::leave(object, noted);
        }
        self.hooks.set(0);
        self.interest.set(0);
        self.template_child.set(0);
        self.marks.set(0);
        self.unleave();
        self.class.set(0);
        self.heard.store(0, Ordering::Relaxed);
        self.heard_high.store(0, Ordering::Relaxed);
    }
}

/// The objects that have a record.
pub(crate) fn all() -> Vec<Ref<FerroObject>> {
    // SAFETY: a block has `BLOCK` records, and lives as long as the program.
    RECORDS.with(|records| records.borrow().iter().flat_map(|block| unsafe { std::slice::from_raw_parts(*block, BLOCK) }).filter_map(Record::object).collect())
}

/// The records objects have now.
pub(crate) fn alive() -> usize {
    ALIVE.with(Cell::get)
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

    /// An object .NET lets go of is looked for in the tables where something was put into one for it, also before it had its record.
    #[test]
    fn what_was_held_before_the_record_is_looked_for() {
        let objects = [(); 3].map(|()| FerroObject::new());
        let gone = |object: &Ref<FerroObject>| {
            let mut held = Vec::new();
            take_from(std::iter::once((object.record_number(), 8 as *mut c_void)), |address| held.push(address));
            held
        };
        let give = |place: usize| {
            objects[place].set_record_number(place as u32 + 1);
            give_record(&objects[place]).data.set(8 as *mut c_void);
            hold_from_before(&objects[place]);
        };
        give(0);
        assert!(gone(&objects[0]).is_empty());
        hold(&objects[1]);
        give(1);
        assert_eq!(gone(&objects[1]), [std::ptr::from_ref(&*objects[1]).addr()]);
        give(2);
        hold(&objects[2]);
        assert_eq!(gone(&objects[2]).len(), 1);
    }

    /// Who waits for the end of the updates is told it once and then, as if .NET had been told each that began and ended (`ToldWhenHeard.lean`).
    #[test]
    fn the_end_of_updates_is_told_to_who_waits() {
        let mut chance = 7_u64;
        let mut next = |below: u64| {
            chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (chance >> 33) % below
        };
        let (mut told, mut each) = (0, 0);
        for _ in 0..200 {
            let record = Record::new();
            // How many FerroUI counts, with the one .NET began to wait; how many .NET would have counted, and whether it would wait.
            let (mut count, mut depth, mut waits) = (0, 0, false);
            let mut hooks = 0;
            for _ in 0..200 {
                match next(8) {
                    0..=2 => {
                        (count, depth) = (count + 1, depth + 1);
                        assert!(!record.updates(count));
                    }
                    3..=5 if depth > 0 => {
                        (count, depth, each) = (count - 1, depth - 1, each + 1);
                        let is_over = depth == 0 && std::mem::take(&mut waits);
                        assert_eq!(record.updates(count), is_over);
                        if is_over {
                            // .NET ends its own, and is not told that.
                            (count, told) = (count - 1, told + 1);
                            assert!(!record.updates(count));
                        }
                    }
                    6 => {
                        assert_eq!(record.hooks.get() & HOOK_UPDATING != 0, depth > 0, "what .NET reads before it waits");
                        if depth > 0 && !std::mem::replace(&mut waits, true) {
                            count += 1;
                            assert!(!record.updates(count));
                            record.wait();
                        }
                    }
                    // The class says what it overrides at any time, which may be any member there is.
                    _ => {
                        hooks = next(1 << 31) as u32 & !HOOK_UPDATING;
                        record.set_hooks(hooks);
                    }
                }
                assert_eq!(count, depth + i32::from(waits));
                assert_eq!(record.hooks(), hooks, "no mark of the record is taken for a member");
            }
        }
        assert!(told > 0 && each > 4 * told, "{told} calls of .NET in place of {each}");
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
