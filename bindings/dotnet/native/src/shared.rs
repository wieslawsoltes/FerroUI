//! What .NET does itself in the memory it shares with FerroUI. Each function is written once, here: the bridge writes the same one for .NET from this text
//! (`scripts/dotnet_shared_code.py`: a module is a class, a method of a struct one of its struct), and the tests of this package run these ones on what FerroUI
//! has. So nobody can change the one side without the other. The other functions they call are those .NET imports.
//!
//! The bridge knows the words that are used here. At one it does not know it ends, and says where.
//!
//! The objects are those of the thread of the interface, which alone calls these functions where they say nothing else.

use crate::changes::{ferro_avalonia_changes, ferro_avalonia_changes_take, ferro_avalonia_changes_wait, ferro_avalonia_hearing_version, Answers, Changes};
use crate::heirs::Heirs;
use crate::managed_jobs::{ferro_avalonia_jobs_post, ferro_avalonia_jobs_priority, ferro_avalonia_jobs_timers, ferro_avalonia_jobs_until, ferro_avalonia_jobs_wake, ticks, JobPlaces, TimerNote, TimerNotes};
use crate::managed_object::{Form, PLACE_BITS};
use crate::managed_owned::{ferro_avalonia_owner_free, ferro_avalonia_owner_give, ferro_avalonia_owner_place, ferro_avalonia_owner_places, ferro_avalonia_pixels_untold, gc, OwnerPlace, OwnerRoom};
use crate::managed_released::ferro_avalonia_release_later;
use crate::managed_resources::ResourceAnswers;
use crate::members_bitmaps::{ferro_avalonia_pixels_give, ferro_avalonia_pixels_wait};
use crate::records::{ferro_avalonia_record_blocks, Record};
use crate::slots::{ferro_avalonia_inherited_version, ferro_avalonia_slot_over, ferro_avalonia_slot_read, SlotProperty};
use ferroui_base::language_binding::TreePlaces;
use ferroui_base::platform::PixelPlace;
use ferroui_base::property_store::StoreLayout;
use ferroui_base::FerroObject;
use ferroui_controls::selection::IndexRange;
use ferroui_capi::{FerroSignalTable, FerroStatus, FERRO_OK};
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering};

/// What `FerroNative.Check` is in .NET, which throws the error.
fn check(status: FerroStatus) {
    assert_eq!(status, FERRO_OK);
}

impl Record {
    /// Whether FerroUI may hear a property at once: a mark for the lower part of the ID and one for the upper part are both set
    /// (`ferroui_base::language_binding::Marks`).
    #[inline]
    pub fn is_watched(&self, id: u32) -> bool {
        self.watch.load(Ordering::Relaxed) >> (id & 63) & u64::from(self.watch_high.load(Ordering::Relaxed) >> (id >> 6 & 31)) & 1 != 0
    }

    /// Whether the property of FerroUI with the number `own`, beside one of .NET, may get its value when FerroUI looks: nobody there hears it at once, and that of no
    /// other one waits. A record has room for one.
    #[inline]
    pub fn waits_for(&self, own: u32) -> bool {
        let other: u32 = self.dirty.get() >> 16;
        !self.is_watched(own) && (other == 0 || other == own)
    }

    /// Whether FerroUI tells .NET what happens to the object.
    #[inline]
    pub fn is_known(&self) -> bool {
        self.marks.get() & 1 != 0
    }

    /// Whether somebody in .NET may listen to the property with a number on this object.
    #[inline]
    pub fn is_heard(&self, id: u32) -> bool {
        self.heard.load(Ordering::Relaxed) >> (id & 63) & u64::from(self.heard_high.load(Ordering::Relaxed) >> (id >> 6 & 31)) & 1 != 0
    }
}

impl Heirs {
    /// A number that is another one as soon as one of them may show another value, or be elsewhere in the trees: both that are in it only grow.
    #[inline]
    pub unsafe fn version(&self) -> u64 {
        (*self.values).load(Ordering::Relaxed).wrapping_add(self.places.read())
    }
}

impl Form {
    /// The form of the object at a place of the list of a holder, whose weak handle this is.
    #[inline]
    pub fn of(holder: isize, place: i32, serial: u64) -> Form {
        Form { number: (holder as u64) << PLACE_BITS | u64::from(place as u32), serial }
    }

    /// The weak handle of the holder.
    #[inline]
    pub fn holder(&self) -> isize {
        (self.number >> PLACE_BITS) as isize
    }

    /// The place in the list of the holder, from 1 on.
    #[inline]
    pub fn place(&self) -> i32 {
        (self.number & 0xffff) as i32
    }
}

/// What the bridge writes for .NET from the places (`places` in `bridge.json`).
mod layout {
    use super::*;

    pub unsafe fn valid(target: *const FerroObject) -> u8 {
        target.byte_add(ferroui_base::layout::Layoutable::PLACES.flags as usize).cast::<u8>().read()
    }
}

/// As [`layout`].
mod trees {
    use super::*;

    pub unsafe fn is_in_visual_tree(target: *const FerroObject) -> bool {
        target.byte_add(TreePlaces::ALL.presentation_source as usize).cast::<usize>().read() != 0
    }

    /// That of nobody for an object without one.
    pub unsafe fn record(target: *const FerroObject) -> *const Record {
        crate::records::record_of(&*target).map_or((*ferro_avalonia_record_blocks()).first.get().read(), std::ptr::from_ref)
    }
}

/// The ways up the trees of the elements, from the address of one to that of the next (`TreePlaces`): whether one is above another, how far, and where two
/// meet. Nobody holds what is on the way, as nothing changes a tree meanwhile.
pub mod ways {
    use super::*;

    const PLACES: TreePlaces = TreePlaces::ALL;
    const _: () = assert!(TreePlaces::ABOVE_KNOWN == 4 && TreePlaces::ROOT == 8);

    /// A word of an element with the address of the counts of another one, null for none.
    #[inline]
    unsafe fn word(element: *const u8, place: usize) -> *const u8 {
        element.byte_add(place).cast::<*const u8>().read()
    }

    /// What FerroUI has above an element, null for nothing. The first count of one that is gone is 0.
    #[inline]
    unsafe fn above(element: *const u8, place: usize) -> *const u8 {
        let counts = word(element, place);
        if counts.is_null() || counts.cast::<usize>().read() == 0 { std::ptr::null() } else { counts.byte_add(PLACES.object as usize) }
    }

    /// Whether what is above a root is the host FerroUI has a window in: for .NET nothing is above a root but what it put it into itself.
    #[inline]
    unsafe fn is_host(element: *const u8, above: *const u8) -> bool {
        element.byte_add(PLACES.tree_marks as usize).read() & 8 != 0 && (*trees::record(above.cast::<FerroObject>())).class.get() == 0
    }

    /// The next one on the way, null at its end.
    #[inline]
    unsafe fn next(element: *const u8, place: usize) -> *const u8 {
        let above = above(element, place);
        if !above.is_null() && is_host(element, above) { std::ptr::null() } else { above }
    }

    /// Whether a control of .NET is found to be the nearest one around a visual FerroUI made, which goes from an element to the one whose template it came from, and
    /// where there is none to its visual parent. Where it is not found `ferro_avalonia_owner_of` says who is. Any object may be a templated parent,
    /// and only a visual has the word of the visual tree: nothing is read of one until the way up the visual tree comes to it.
    pub unsafe fn is_around(owner: *const u8, part: *const u8) -> bool {
        let mut element = part;
        let mut template = above(part, PLACES.templated_parent as usize);
        while !element.is_null() && element != owner && template != owner {
            // Another one of .NET is nearer.
            if element != part && (*trees::record(element.cast::<FerroObject>())).class.get() != 0 {
                return false;
            }
            element = above(element, PLACES.visual_parent as usize);
            while !template.is_null() && !element.is_null() && element != template {
                element = above(element, PLACES.visual_parent as usize);
            }
            template = if element.is_null() { std::ptr::null() } else { above(element, PLACES.templated_parent as usize) };
        }
        !element.is_null()
    }

    /// .NET has a reference to what is above an element from now on, until FerroUI says that it is another one (`moved`). Only the thread of the interface may
    /// say so: the byte is part of a word FerroUI writes there.
    pub unsafe fn know(element: *mut u8) {
        let marks = element.byte_add(PLACES.tree_marks as usize);
        marks.write((u32::from(marks.read()) | 4) as u8);
    }

    /// How many steps up the visual tree or the logical one it is from an element to another one: 0 to itself, and -1 where that is not above it.
    pub unsafe fn distance(from: *const u8, to: *const u8, is_visual: bool) -> i32 {
        let place = if is_visual { PLACES.visual_parent as usize } else { PLACES.parent as usize };
        let mut element = from;
        let mut below = from;
        let mut steps = 0_i32;
        while element != to {
            let counts = word(element, place);
            if counts.is_null() || counts.cast::<usize>().read() == 0 {
                return -1;
            }
            below = element;
            element = counts.byte_add(PLACES.object as usize);
            steps = steps.wrapping_add(1);
        }
        // Nothing is above a host, so a way that goes on through one ends without the other.
        if steps > 0 && is_host(below, to) { -1 } else { steps }
    }

    /// How many elements are above one.
    pub unsafe fn depth(from: *const u8, is_visual: bool) -> i32 {
        let place = if is_visual { PLACES.visual_parent as usize } else { PLACES.parent as usize };
        let mut element = next(from, place);
        let mut steps = 0_i32;
        while !element.is_null() {
            element = next(element, place);
            steps = steps.wrapping_add(1);
        }
        steps
    }

    /// The nearest element of the visual tree that has two elements in it, which may be one of them; null for none. Each of the two goes up, and from the top
    /// on it goes the way of the other: then both have made as many steps where the ways meet, and where they do not, both are at the end at once.
    pub unsafe fn common(one: *const u8, other: *const u8) -> *const u8 {
        let place = PLACES.visual_parent as usize;
        let mut left = one;
        let mut right = other;
        while left != right {
            left = if left.is_null() { other } else { next(left, place) };
            right = if right.is_null() { one } else { next(right, place) };
        }
        left
    }
}

/// The values of properties where FerroUI keeps them (`slots.rs`): an object has eight slots, each with the number of its property. Reading one takes no
/// call and no copy, nor does writing one nobody in FerroUI has to hear of at once.
pub mod slots {
    use super::*;

    /// The kind of the values that are objects of .NET: FerroUI has the place of one (`FerroHeld`).
    pub const OBJECT: u32 = crate::slots::OBJECT;

    const LAYOUT: StoreLayout = FerroObject::store_layout();
    const _: () = assert!(LAYOUT.slots == 8);

    /// How many times the initialization of an element has begun and not ended, where FerroUI counts it.
    pub unsafe fn init_count(target: *const FerroObject) -> *mut i32 {
        target.byte_add(LAYOUT.init_count as usize).cast::<i32>().cast_mut()
    }

    /// Whether an object may have a value of its own for a property: where not, nothing has to be asked.
    #[inline]
    pub unsafe fn may_have(target: *const FerroObject, id: u32) -> bool {
        target.byte_add(LAYOUT.presence as usize).cast::<u64>().read() >> (id & 63) & 1 != 0
    }

    /// The slot an object has for a property; -1 for none.
    #[inline]
    pub unsafe fn slot_of(target: *const FerroObject, id: u32) -> i32 {
        if may_have(target, id) { among_eight(target.byte_add(LAYOUT.ids as usize).cast::<u16>(), id as u16) } else { -1 }
    }

    /// The place of a number among eight, -1 where it is none of them.
    #[inline]
    unsafe fn among_eight(numbers: *const u16, number: u16) -> i32 {
        std::slice::from_raw_parts(numbers, 8).iter().position(|one| *one == number).map_or(-1, |place| place as i32)
    }

    /// What FerroUI knows of the value in a slot.
    #[inline]
    unsafe fn meta(target: *const FerroObject, slot: i32) -> u32 {
        u32::from(target.byte_add(LAYOUT.meta as usize + slot as usize * 2).cast::<u16>().read())
    }

    /// Where the value of a slot is.
    #[inline]
    pub unsafe fn at(target: *const FerroObject, slot: i32) -> *mut u8 {
        let payload = target.byte_add(LAYOUT.payloads as usize + slot as usize * 8).cast::<u8>().cast_mut();
        if meta(target, slot) & LAYOUT.arena_bit != 0 { payload.cast::<*mut u8>().read() } else { payload }
    }

    /// Whether FerroUI reads the value of a slot now: the upper bits of the meta word count who does.
    #[inline]
    pub unsafe fn is_lent(target: *const FerroObject, slot: i32) -> bool {
        meta(target, slot) >= 0x2000
    }

    /// Whether an object without a slot for a property may have a value for it elsewhere.
    #[inline]
    pub unsafe fn has_elsewhere(target: *const FerroObject, id: u32) -> bool {
        may_have(target, id) && target.byte_add(LAYOUT.rare as usize).cast::<usize>().read() != 0
    }

    #[inline]
    unsafe fn holder(target: *const FerroObject) -> u64 {
        target.byte_add(LAYOUT.holder as usize).cast::<u64>().read()
    }

    #[inline]
    unsafe fn inherited_version() -> u64 {
        (*ferro_avalonia_inherited_version()).load(Ordering::Relaxed)
    }

    /// The value of an inherited property an object has none of its own for, null for the default. All below the same holder have the same, so that only the
    /// first asks, until an inherited value changes: the property has the holder, the version, whether there is a value (2 for one FerroUI has in the property
    /// beside), and it.
    #[inline]
    pub unsafe fn inherited(target: *const FerroObject, property: &SlotProperty) -> *mut u64 {
        let seen = property.seen;
        if seen.read() != holder(target) || seen.add(1).read() != inherited_version() {
            inherit(target, property);
        }
        if seen.add(2).read() == 1 { seen.add(4) } else { std::ptr::null_mut() }
    }

    unsafe fn inherit(target: *const FerroObject, property: &SlotProperty) {
        let seen = property.seen;
        let status = ferro_avalonia_slot_read(target, property.address, property.kind, seen.add(4).cast::<c_void>());
        seen.add(2).write(if status == 0 { 1_u64 } else if status == 2 { 2_u64 } else { 0_u64 });
        // Reading may look something up; what it changes is another version.
        seen.write(holder(target));
        seen.add(1).write(inherited_version());
    }

    /// Writes a value into a slot of its own where the object has none for the property and `answer` (`ferro_avalonia_quiet`) has the meta word of one: false
    /// where FerroUI has to find a place for it.
    #[inline]
    unsafe fn add(target: *const FerroObject, id: u32, answer: i64, value: *const c_void, size: i32) -> bool {
        let count = target.byte_add(LAYOUT.state as usize).cast::<u64>().cast_mut();
        let slot = (count.read() & 15) as i32;
        if may_have(target, id) || answer & 1_i64 << 32 == 0 || slot == 8 || count.read() >> LAYOUT.higher_bit & 1 != 0 {
            return false;
        }
        let at = target.byte_add(LAYOUT.payloads as usize + slot as usize * 8).cast::<u8>().cast_mut();
        at.cast::<u64>().write(0);
        std::ptr::copy_nonoverlapping(value.cast::<u8>(), at, size as usize);
        target.byte_add(LAYOUT.ids as usize + slot as usize * 2).cast::<u16>().cast_mut().write(id as u16);
        target.byte_add(LAYOUT.meta as usize + slot as usize * 2).cast::<u16>().cast_mut().write((answer >> 16) as u16);
        count.write(count.read() + 1);
        let presence = target.byte_add(LAYOUT.presence as usize).cast::<u64>().cast_mut();
        presence.write(presence.read() | 1_u64 << (id & 63));
        true
    }

    /// FerroUI has to take the value.
    pub const LEFT: i32 = 0;
    /// It is written, and is the one the object had.
    pub const SAME: i32 = 1;
    /// It is written over the one of the slot.
    pub const OVER: i32 = 2;
    /// It is written, and the object had the default before.
    pub const FIRST: i32 = 3;
    /// It is written, and the one before, which a style gave, is where the new one was.
    pub const GIVEN: i32 = 4;

    /// Writes the local value of a property that is no object, where nobody in FerroUI has to hear it at once (`ferro_avalonia_quiet`): over the one of its slot,
    /// into a new slot, or over the one of a style, which FerroUI does.
    #[inline]
    pub unsafe fn put(target: *const FerroObject, property: &SlotProperty, value: *mut u64, size: i32, slot: i32, answer: i64) -> i32 {
        if slot >= 0 {
            if is_lent(target, slot) {
                return LEFT;
            }
            std::ptr::copy_nonoverlapping(value.cast::<u8>(), at(target, slot), size as usize);
            return OVER;
        }
        if add(target, property.id, answer, value.cast::<c_void>(), size) {
            return FIRST;
        }
        if answer & 1_i64 << 32 == 0 {
            return LEFT;
        }
        let over = ferro_avalonia_slot_over(target, property.address, property.kind, value.cast::<c_void>());
        if over == 2 { GIVEN } else { over }
    }

    /// The values of an object are others than before: what FerroUI has a copy of, it reads again, and it hears of the effects (`FerroChanges.Note`) that are
    /// any: a measure or an arrangement that is not valid does not become it again, and what is in no window is not drawn. So an element nobody has laid out
    /// yet has none. The lowest four bits of `noted` are the effects, the first two of which are those of the byte of the layout.
    #[inline]
    pub unsafe fn changed(target: *const FerroObject, record: *const Record, noted: u32) {
        let laid_out = if noted & 3 != 0 { noted & (u32::from(layout::valid(target)) | !3_u32) } else { noted };
        let shown = if laid_out & 12 != 0 && !trees::is_in_visual_tree(target) { laid_out & !12_u32 } else { laid_out };
        // Never zero: that is a copy that was not read yet.
        let generation = target.byte_add(LAYOUT.generation as usize).cast::<u32>().cast_mut();
        generation.write(generation.read().wrapping_add(1).max(1_u32));
        changes::note(record, shown);
    }

    /// The place of the object a slot has for a property, where another one may take it: nobody else has a copy, and nothing came with the object (`Place`
    /// in `managed_object.rs`). Null where not, and where the slot is not that of the property any more: the comparison of two values, which
    /// came since it was looked for, may be code of an application.
    pub unsafe fn place_at(target: *const FerroObject, slot: i32, id: u32) -> *mut Form {
        let is_there = u32::from(target.byte_add(LAYOUT.ids as usize + slot as usize * 2).cast::<u16>().read()) == id;
        let place = at(target, slot).cast::<*mut Form>().read();
        if is_there && !is_lent(target, slot) && !place.is_null() && place.add(1).cast::<u64>().read() == 1 { place } else { std::ptr::null_mut() }
    }
}

/// Notes what the values .NET writes have an effect on: FerroUI takes the notes in bulk before anything looks at a layout or a drawing (`changes.rs`).
pub mod changes {
    use super::*;

    ferroui_base::ferro_thread_local! {
        static LIST: Cell<*const Changes> = const { Cell::new(std::ptr::null()) };
    }

    /// Where the records of a list begin.
    const RECORDS: usize = 32;
    const _: () = assert!(RECORDS == Changes::RECORDS);

    /// Changes with every answer of `ferro_avalonia_quiet`.
    #[inline]
    pub unsafe fn version() -> u32 {
        (*ferro_avalonia_hearing_version()).load(Ordering::Relaxed)
    }

    /// The objects whose changes FerroUI has not taken yet.
    pub unsafe fn waiting() -> i32 {
        if LIST.get().is_null() { 0 } else { (*LIST.get()).count.get() as i32 }
    }

    unsafe fn list() -> *const Changes {
        if LIST.get().is_null() {
            LIST.set(ferro_avalonia_changes());
        }
        LIST.get()
    }

    /// Notes the effects of a write, and the number of a property of FerroUI above them (`Record::dirty`).
    #[inline]
    pub unsafe fn note(record: *const Record, effects: u32) {
        if (*record).dirty.get() == 0 && effects != 0 {
            add(record, effects);
        } else {
            (*record).dirty.set((*record).dirty.get() | effects);
        }
    }

    unsafe fn add(record: *const Record, effects: u32) {
        let changes = list();
        // Room first: a record that is marked is in the list. Who hears of the changes taken here may note this one too.
        if (*changes).count.get() == (*changes).capacity {
            check(ferro_avalonia_changes_take());
        }
        let before = (*record).dirty.get();
        (*record).dirty.set(before | effects);
        if before != 0 {
            return;
        }
        changes.byte_add(RECORDS).cast::<*const Record>().cast_mut().add((*changes).count.get() as usize).write(record);
        (*changes).count.set((*changes).count.get() + 1);
        if (*changes).is_awaited.get() == 0 {
            check(ferro_avalonia_changes_wait());
        }
    }

    /// Whether a text has room among those that wait; where not, FerroUI takes them, and this one goes with a call.
    pub unsafe fn has_room(length: i32) -> bool {
        let changes = list();
        if length as u32 <= (*changes).text_room - (*changes).text_count.get() {
            return true;
        }
        check(ferro_avalonia_changes_take());
        false
    }

    /// Lets a text wait for the property of FerroUI beside the one it is the value of: what goes beside the object (`Place` in `managed_object.rs`). There is room
    /// for it (`has_room`).
    pub unsafe fn text(text: &[u16]) -> u64 {
        let changes = list();
        let at = (*changes).text_count.get();
        std::ptr::copy_nonoverlapping(text.as_ptr(), (*changes).texts.add(at as usize), text.len());
        (*changes).text_count.set(at + text.len() as u32);
        u64::from((*changes).text_time.get()) << 34 | 1_u64 << 33 | u64::from(text.len() as u32) << 16 | u64::from(at)
    }

    /// Has FerroUI take the notes: before every call that may look at what they are about.
    #[inline]
    pub unsafe fn take_if_pending() {
        if !LIST.get().is_null() && (*LIST.get()).count.get() != 0 {
            check(ferro_avalonia_changes_take());
        }
    }
}

/// What .NET knows of who hears the changes of a property ([`Answers`]).
pub mod answers {
    use super::*;

    /// The answer for the objects of the class with a number, 0 where FerroUI has to be asked.
    #[inline]
    pub unsafe fn of(answers: *const Answers, number: u32) -> i64 {
        if !answers.is_null() && number < (*answers).count.get() && (*answers).version.load(Ordering::Relaxed) == changes::version() { (*answers).all.get().add(number as usize).read() } else { 0 }
    }
}

/// Who has the pixels of a bitmap a program writes into (`ferroui_base::platform::PixelPlace`). Any thread.
pub mod pixels {
    use super::*;

    /// Has the pixels for the thread with a number, which waits while another one has them. Not where the place is one of another bitmap, or of none.
    pub unsafe fn take(place: *const PixelPlace, bitmap: u64, thread: u32) -> bool {
        if place.is_null() || (*place).bitmap.load(Ordering::Acquire) != bitmap {
            return false;
        }
        if (*place).holder.load(Ordering::Relaxed) & 0x3fff_ffff == thread {
            (*place).depth.set((*place).depth.get() + 1);
        } else if (*place).holder.compare_exchange(0, thread, Ordering::SeqCst, Ordering::Relaxed).is_err() {
            ferro_avalonia_pixels_wait(place, thread);
        }
        // The bitmap may have gone before this thread had them. Who releases it writes that first and looks for a holder then, so one of the two sees the other
        // (`PixelPlace::release`): both steps here are in the one order of all `SeqCst` ones for it.
        if (*place).bitmap.load(Ordering::SeqCst) == bitmap {
            return true;
        }
        give(place, thread);
        false
    }

    /// Gives the pixels back as often as they were taken, by the thread that has them. Not by another one, except where nobody has to wait for them.
    pub unsafe fn give(place: *const PixelPlace, thread: u32) -> bool {
        let seen = (*place).holder.load(Ordering::Relaxed);
        if seen & 0x3fff_ffff != thread && seen & 0x7fff_ffff != 0x4000_0000 {
            return false;
        }
        (*place).version.store((*place).version.load(Ordering::Relaxed).wrapping_add(1), Ordering::Relaxed);
        if (*place).depth.get() > 0 {
            (*place).depth.set((*place).depth.get() - 1);
        } else if (*place).holder.compare_exchange(thread, 0, Ordering::Release, Ordering::Relaxed).is_err() {
            ferro_avalonia_pixels_give(place);
        }
        true
    }
}

/// The turns the jobs of .NET have among those of a dispatcher of FerroUI (`managed_jobs.rs`).
pub mod turns {
    use super::*;

    /// Gives a job its turn, behind all that was queued with its priority before: it is one more in the number of them, and the platform is asked to call unless
    /// somebody has since it last did. FerroUI has a place for the turns of a priority when it has looked at the queue, and is told of those without one. Any
    /// thread.
    pub unsafe fn add(places: &JobPlaces, priority: i32) {
        let at: i32 = priority - places.first;
        let turns: &AtomicU32 = &*places.turns.add(at as usize);
        let mut seen = turns.load(Ordering::Acquire);
        while seen & 0x1fff_ffff != 0x1fff_ffff {
            if turns.compare_exchange(seen, seen + 1, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                if seen & 0x2000_0000 == 0 {
                    (*places.arrived).fetch_or(1_u32 << at, Ordering::AcqRel);
                }
                if (*places.calls).load(Ordering::Acquire) & 1_u32 << at == 0 {
                    check(ferro_avalonia_jobs_wake(places.jobs));
                }
                return;
            }
            seen = turns.load(Ordering::Acquire);
        }
        check(ferro_avalonia_jobs_post(places.jobs, priority));
    }

    /// Takes the turn after the one that runs, whose job runs at once then, a turn less for FerroUI: where it is the next thing FerroUI has to do, nothing but the
    /// last job has happened since, and no timer is due. The answer is its priority, which FerroUI hears where it is another one than that of the last job, or
    /// `first` where no turn follows.
    pub unsafe fn next(places: &JobPlaces, priority: i32) -> i32 {
        if (*places.goes_on).load(Ordering::Relaxed) == 0 {
            return places.first;
        }
        // A turn FerroUI has not looked at yet is in the first of the two words until it is in the second.
        let mut left: u32 = (*places.arrived).load(Ordering::Acquire) | (*places.waiting).load(Ordering::Acquire);
        while left != 0 {
            let at: i32 = 31 - left.leading_zeros() as i32;
            let turns: &AtomicU32 = &*places.turns.add(at as usize);
            let seen: u32 = turns.load(Ordering::Acquire);
            // What waits with this priority is a job of FerroUI, or behind one.
            if seen & 0x8000_0000 == 0 && (*places.waiting).load(Ordering::Acquire) & 1_u32 << at != 0 {
                return places.first;
            }
            if seen & 0x1fff_ffff == 0 {
                left = left ^ 1_u32 << at;
            } else if at < (*places.lowest).load(Ordering::Relaxed) as i32 || is_timer_due(places) {
                return places.first;
            } else if turns.compare_exchange(seen, if seen & 0x2000_0000 == 0 { seen - 1 } else { seen - 1 | 0x4000_0000 }, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                if places.first + at != priority {
                    ferro_avalonia_jobs_priority(places.first + at);
                }
                return places.first + at;
            }
        }
        places.first
    }

    /// Whether a timer is due since the turn began. FerroUI says once for a row how long that takes, by its clock.
    unsafe fn is_timer_due(places: &JobPlaces) -> bool {
        if (*places.goes_on).load(Ordering::Relaxed) == 2 {
            return false;
        }
        if (*places.until).load(Ordering::Relaxed) == 0 {
            (*places.until).store(ticks() + ferro_avalonia_jobs_until(places.jobs), Ordering::Release);
        }
        ticks() >= (*places.until).load(Ordering::Relaxed)
    }
}

/// What becomes of the timers of .NET, until FerroUI takes it (`managed_jobs.rs`).
pub mod timers {
    use super::*;

    /// How many timers have room among the notes.
    pub const ROOM: u32 = 16;

    /// Notes what a timer is from now on. Of one that is there already only this counts, and that it began: one that begins is behind the others, and another one
    /// keeps its place, as FerroUI takes the notes in this order and timers tick in the order they began. The thread of the dispatcher only.
    pub unsafe fn note(places: &JobPlaces, number: i64, priority: i32, ticks: i64, since: i64, begins: bool) {
        let notes: *const TimerNotes = places.timers;
        // Room first: FerroUI may ask .NET while it takes the notes.
        if (*notes).count.get() == ROOM {
            check(ferro_avalonia_jobs_timers(places.jobs));
        }
        let all: *mut TimerNote = (*notes).all;
        let count: u32 = (*notes).count.get();
        let mut at: u32 = 0;
        while at < count && (*all.add(at as usize)).number.get() != number {
            at = at + 1;
        }
        let begun: u32 = if begins || at < count && (*all.add(at as usize)).begins.get() != 0 { 1_u32 } else { 0_u32 };
        (*notes).count.set(if at == count { count + 1 } else { count });
        while begins && at + 1 < count {
            all.add(at as usize).write(all.add(at as usize + 1).read());
            at = at + 1;
        }
        let last: *mut TimerNote = all.add(at as usize);
        (*last).number.set(number);
        (*last).ticks.set(ticks);
        (*last).since.set(since);
        (*last).priority.set(priority);
        (*last).begins.set(begun);
        if (*notes).is_awaited.get() == 0 {
            check(ferro_avalonia_jobs_timers(places.jobs));
        }
    }
}

/// What elements answered to questions for resources (`managed_resources.rs`).
pub mod resources {
    use super::*;

    /// The place of an answer among those both sides read, of which there are 4096.
    #[inline]
    pub fn place_of(target: u64, question: u64) -> u64 {
        target.wrapping_add(question.wrapping_mul(0x9E37_79B9_7F4A_7C15_u64)).wrapping_mul(0xD6E8_FEB8_6659_FD93_u64) >> 52
    }

    /// What an element answered to a question, 0 where that is not known or may be another answer now.
    #[inline]
    pub unsafe fn answered(answers: *const ResourceAnswers, target: *const FerroObject, question: u64) -> u64 {
        let known = (*answers).answers.add(place_of(target as u64, question) as usize);
        if (*known).question == question && (*known).object == target as u64 && (*known).version == (*answers).version.read() { (*known).answer } else { 0 }
    }
}

/// The signals in shared memory (`signals.rs`).
pub mod signals {
    use super::*;

    /// Writes the value of a slot, and then the mark that it is another one. Any thread.
    #[inline]
    pub unsafe fn write(table: *const FerroSignalTable, slot: i64, bits: u64) {
        AtomicU64::from_ptr((*table).values.add(slot as usize)).store(bits, Ordering::Release);
        AtomicU64::from_ptr((*table).dirty.add((slot >> 6) as usize)).fetch_or(1_u64 << (slot & 63), Ordering::AcqRel);
    }
}

/// The places of the objects that own a handle (`managed_owned.rs`).
pub mod owners {
    use super::*;

    /// A bit that is in no handle: no table has so many places. With it an object has a handle that a record names which is not drawn yet.
    pub const IN_RECORD: u64 = 1_u64 << 31;
    /// Another one: nobody has the handle any more but that record, and it is released when that is drawn.
    pub const IS_LAST: u64 = 1_u64 << 30;

    /// A free place. The thread of the interface has places of its own.
    pub unsafe fn take(is_ui_thread: bool) -> *const OwnerPlace {
        if !is_ui_thread {
            return ferro_avalonia_owner_place();
        }
        let free: *const AtomicU64 = ferro_avalonia_owner_free();
        let first: u64 = (*free).load(Ordering::Relaxed);
        let place: *const OwnerPlace = if first == 0 { ferro_avalonia_owner_places() } else { first as usize as *const OwnerPlace };
        (*free).store((*place).handle.get(), Ordering::Relaxed);
        place
    }

    /// The room of a place: it starts at a multiple of its size.
    unsafe fn room_of(place: *const OwnerPlace) -> *const OwnerRoom {
        (place as u64 & !0xfff_u64) as usize as *const OwnerRoom
    }

    /// An object has the place from now on, whose weak handle is there and stands for it: the address of the place, for [`give`].
    pub unsafe fn hold(place: *const OwnerPlace, handle: u64) -> u64 {
        (*place).handle.set(handle);
        (*place).turn.store((*place).turn.load(Ordering::Relaxed) + 1, Ordering::Release);
        (*room_of(place)).is_new.store(1, Ordering::Release);
        tell();
        place as u64
    }

    /// The object lets go of its handle, which is released, and its place is free. Only who took the place from the object may call this, before the memory of
    /// that goes.
    pub unsafe fn give(address: u64, is_ui_thread: bool) {
        ferro_avalonia_release_later(freed(address, is_ui_thread), 0);
        tell();
    }

    /// The handle that was in a place, which is free from now on.
    unsafe fn freed(address: u64, is_ui_thread: bool) -> u64 {
        let place: *const OwnerPlace = address as usize as *const OwnerPlace;
        if !is_ui_thread || (*room_of(place)).is_of_ui_thread.get() == 0 {
            return ferro_avalonia_owner_give(place);
        }
        let handle: u64 = (*place).handle.get();
        (*place).turn.store((*place).turn.load(Ordering::Relaxed) + 1, Ordering::Release);
        let free: *const AtomicU64 = ferro_avalonia_owner_free();
        (*place).handle.set((*free).load(Ordering::Relaxed));
        (*free).store(address, Ordering::Relaxed);
        handle
    }

    /// Tells the collector of the pixels of the bitmaps that came and went, whose own objects are small. It may run now.
    pub unsafe fn tell() {
        let untold: *const AtomicI64 = ferro_avalonia_pixels_untold();
        if (*untold).load(Ordering::Relaxed) == 0 {
            return;
        }
        let bytes: i64 = (*untold).swap(0, Ordering::AcqRel);
        if bytes > 0 {
            gc::add_memory_pressure(bytes);
        } else if bytes < 0 {
            gc::remove_memory_pressure(-bytes);
        }
    }
}

/// The indexes that are selected, which are in ranges: what `IndexRange::get_count` and `IndexRange::get_at` are in FerroUI.
pub mod ranges {
    use super::*;

    /// How many indexes there are.
    pub fn count(ranges: &[IndexRange]) -> i32 {
        let mut count = 0;
        let mut at = 0;
        while at < ranges.len() as i32 {
            let range = ranges[at as usize];
            count = range.end().wrapping_sub(range.begin()).wrapping_add(1).wrapping_add(count);
            at += 1;
        }
        count
    }

    /// The index at a place among them, and -1 where there is none.
    pub fn at(ranges: &[IndexRange], place: i32) -> i32 {
        let mut left = place;
        let mut at = 0;
        while left >= 0 && at < ranges.len() as i32 {
            let range = ranges[at as usize];
            let last = range.end().wrapping_sub(range.begin());
            if left <= last {
                return range.begin() + left;
            }
            left -= last + 1;
            at += 1;
        }
        -1
    }
}
