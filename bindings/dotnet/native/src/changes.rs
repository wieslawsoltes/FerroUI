//! Values .NET wrote into the slots of objects itself, and what they have an effect on.
//!
//! Most changes of a size or an offset are heard by nobody: they only make a layout or a drawing invalid, which is looked at later.
//! For those .NET writes the slot, notes the effect in the record of the object and the record in a list ([`Changes`]). FerroUI
//! takes the list as a whole ([`take`]) before anything looks: a layout pass, a call of .NET, or its next job. The values themselves
//! are never late, for they are written where every side reads them.

use crate::managed::is_managed;
use crate::records::{record_of, Record};
use crate::slots::{quiet, OBJECT};
use crate::store::own_beside;
use ferroui_base::language_binding::{apply_effects, hearing_version, is_coerced, may_wait, set_hooks, Hooks, Marks};
use ferroui_base::media::IBrush;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{FerroObject, FerroProperty, Ref, TypeInfo};
use ferroui_capi::{call, FerroStatus, FERRO_OK};
use ferroui_controls::TextBlock;
use std::cell::{Cell, RefCell};
use std::mem::offset_of;
use std::rc::Rc;
use std::sync::atomic::{fence, AtomicBool, AtomicU32, Ordering};

/// The records a list holds before .NET has it taken.
const CAPACITY: usize = 1020;

/// The UTF-16 units of the texts that wait at most: a place in them and a length have 16 bits each.
const TEXTS: usize = 0xffff;

/// The records of a list, which begin at the same place where a pointer has 32 bits (`RECORDS` in `shared.rs`).
#[repr(C, align(8))]
struct Noted([Cell<*const Record>; CAPACITY]);

/// The records of the objects with an effect that is not taken yet: .NET adds one behind the last.
#[repr(C)]
pub struct Changes {
    pub count: Cell<u32>,
    pub capacity: u32,
    /// The texts .NET wrote beside a value that is one ([`text`]), one behind the other: UTF-16.
    pub texts: *mut u16,
    pub text_count: Cell<u32>,
    pub text_room: u32,
    /// Changes when the texts are taken: one of another time is none any more.
    pub text_time: Cell<u32>,
    /// 1 while a job that takes the list waits for its turn: .NET asks for none then ([`ferro_avalonia_changes_wait`]).
    pub is_awaited: Cell<u32>,
    records: Noted,
    /// Objects whose record went with something that is not given yet. .NET does not know of them.
    left: RefCell<Vec<(Ref<FerroObject>, u32)>>,
    /// How many of the records are taken already, while FerroUI takes the list: less than there are, and 0 when there is none.
    taken: Cell<u32>,
}

impl Changes {
    /// Where the records begin.
    pub(crate) const RECORDS: usize = offset_of!(Changes, records);
}

ferroui_base::ferro_thread_local! {
    static CHANGES: Cell<Option<&'static Changes>> = const { Cell::new(None) };
}

/// The list of this thread, for the life of the process. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_changes() -> *const Changes {
    CHANGES.with(|slot| {
        let changes = slot.get().unwrap_or_else(|| {
            listen();
            Box::leak(Box::new(Changes {
                count: Cell::new(0),
                capacity: CAPACITY as u32,
                texts: Vec::leak(vec![0; TEXTS]).as_mut_ptr(),
                text_count: Cell::new(0),
                text_room: TEXTS as u32,
                text_time: Cell::new(0),
                is_awaited: Cell::new(0),
                records: Noted([const { Cell::new(std::ptr::null()) }; CAPACITY]),
                left: RefCell::default(),
                taken: Cell::new(0),
            }))
        });
        slot.set(Some(changes));
        std::ptr::from_ref(changes)
    })
}

/// The address of the number that changes whenever an answer of [`ferro_avalonia_quiet`] may. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_hearing_version() -> *const AtomicU32 {
    hearing_version()
}

/// Has FerroUI tell this thread of listeners and before it looks at a layout.
pub(crate) fn listen() {
    ferroui_base::language_binding::set_asset_scheme("avares");
    ferroui_base::language_binding::set_moved(crate::managed_trees::moved);
    ferroui_base::language_binding::take_inherited(Some(crate::heirs::takes));
    set_hooks(&Hooks { watch, look: take, is_own: is_managed, hears: crate::store::hears, hearer: crate::store::hearer, hears_on: crate::store::hears_on, hears_inherited: crate::store::hears_inherited, asks_inherited: crate::store::asks_inherited, assets: crate::managed_fonts::asset, keys: crate::managed_input::run_key_bindings });
}

/// An object hears more than it did.
fn watch(object: &FerroObject, properties: Marks) {
    if let Some(record) = record_of(object) {
        record.add_watch(properties);
    }
}

/// Who in .NET hears the changes of a property, and what a change has an effect on: for each class of .NET, by its number, the answer of
/// [`ferro_avalonia_quiet`], 0 where nobody asked. .NET looks here before it writes a value, and FerroUI before it tells one.
#[repr(C)]
pub struct Answers {
    /// The number at [`ferro_avalonia_hearing_version`] the answers are of: at another one they are asked for again.
    pub version: AtomicU32,
    /// How many there are.
    pub count: Cell<u32>,
    pub all: Cell<*const i64>,
    /// Somebody listens to the changes on all objects.
    is_heard: AtomicBool,
    room: RefCell<Vec<i64>>,
}

/// Bits of an answer: FerroUI refuses some values; somebody in .NET hears the change; .NET is told it, whoever hears it.
const VALIDATED: i64 = 1 << 34;
const TOLD: i64 = 1 << 35;
const ALWAYS: i64 = 1 << 36;
/// The property of FerroUI beside the one of .NET takes brushes, and a change of it has effects only, or it is the text of a text block: it may get
/// a color or a text when FerroUI looks.
const BESIDE: i64 = 1 << 37;
/// The class in .NET does something with the change itself, whoever listens.
const OF_CLASS: i64 = 1 << 38;

impl Answers {
    pub(crate) fn new() -> &'static Self {
        Box::leak(Box::new(Self {
            version: AtomicU32::new(0),
            count: Cell::new(0),
            all: Cell::new(std::ptr::null()),
            is_heard: AtomicBool::new(false),
            room: RefCell::default(),
        }))
    }

    /// Whether nobody hears a change on the objects of a class, as far as .NET was asked.
    pub(crate) fn is_unheard_by(&self, class: u32) -> bool {
        !self.is_heard.load(Ordering::Acquire) && self.room.borrow().get(class as usize).is_some_and(|answer| *answer != 0 && answer & (TOLD | ALWAYS) == 0)
    }

    /// Whether a change on the objects of a class is told though nobody hears it, as far as .NET was asked: the object of a value is kept there.
    pub(crate) fn is_only_kept_by(&self, class: u32) -> bool {
        !self.is_heard.load(Ordering::Acquire) && self.room.borrow().get(class as usize).is_some_and(|answer| answer & (TOLD | ALWAYS) == ALWAYS)
    }

    /// Whether somebody listens to the changes on all objects.
    pub(crate) fn is_listened_to(&self) -> bool {
        self.is_heard.load(Ordering::Acquire)
    }

    /// Whether .NET does something with a change on the objects of a class beside telling those who listen, `None` where it was not asked.
    pub(crate) fn concerns(&self, class: u32) -> Option<bool> {
        self.room.borrow().get(class as usize).filter(|answer| **answer != 0).map(|answer| answer & (OF_CLASS | ALWAYS) != 0)
    }

    /// Keeps the answer `make` gives for a class, which it tells whether somebody listens to all objects.
    fn keep(&self, class: u32, make: impl FnOnce(bool) -> i64) -> i64 {
        // Any thread may begin to listen now: it says so before it takes the version away, and this looks after it wrote the version.
        let now = hearing_version().load(Ordering::Relaxed);
        let is_new = self.version.swap(now, Ordering::SeqCst) != now;
        fence(Ordering::SeqCst);
        let answer = make(self.is_heard.load(Ordering::SeqCst));
        let mut room = self.room.borrow_mut();
        if is_new {
            room.fill(0);
        }
        // A class of 0 stands for an object .NET has not told the class of.
        if class != 0 {
            if room.len() <= class as usize {
                room.resize(class as usize + 16, 0);
            }
            room[class as usize] = answer;
        }
        self.count.set(room.len() as u32);
        self.all.set(room.as_ptr());
        answer
    }
}

/// The answers for a property only .NET has. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_answers() -> *const Answers {
    Answers::new()
}

/// Somebody in .NET hears the changes of a property on every object from now on. Any thread.
///
/// # Safety
/// `answers` is the address of those of a property.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_heard(answers: *const Answers) {
    // SAFETY: the caller's; they live as long as the program.
    let answers = unsafe { &*answers };
    answers.is_heard.store(true, Ordering::SeqCst);
    answers.version.store(0, Ordering::SeqCst);
}

/// Whether .NET may write a property of the objects of the class of `object` itself: negative where a change has to be heard at once, else
/// its effects in the lowest byte, and from bit 16 the meta word of a new slot, with bit 32 set where .NET may make one, and bit 33 in any case.
/// From bit 40: how many members an enumeration has, which .NET writes as their numbers. Bit 35 says that somebody in .NET hears the change, and
/// bit 37 that the property of FerroUI beside this one may get the color of a brush, or a text, with the effects (`Place` in `managed_object.rs`), and
/// bit 38 that it is the class of the object that hears it.
/// The answer stays in `answers` for the class. `property` is null for one only .NET has; `about` has 1 where the class of .NET hears the
/// property, 2 where .NET refuses what FerroUI does, and 4 where it has to be told every change. UI thread only.
///
/// # Safety
/// The addresses are those of an object, a property of FerroUI or none, and the answers for it.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_quiet(
    object: *const FerroObject,
    property: *const FerroProperty,
    answers: *const Answers,
    kind: u32,
    about: u32,
) -> i64 {
    // SAFETY: the caller's; a property and its answers live as long as the program.
    let (object, property, answers): (&FerroObject, Option<&'static FerroProperty>, &'static Answers) = unsafe { (&*object, property.as_ref(), &*answers) };
    let mut quietly = None;
    // An object a class of FerroUI may make another one of goes there each time (`store::take_coerced`).
    let is_coerced = kind == OBJECT && property.and_then(own_beside).is_some_and(|own| is_coerced(object, own));
    call(|| quietly = property.filter(|_| !is_coerced).and_then(|property| quiet(object, property, kind)));
    let beside = quietly.as_ref().and(property).and_then(own_beside).is_some_and(|own| takes_beside(object, own));
    let beside = if beside { BESIDE } else { 0 };
    // What FerroUI refuses, a property of .NET refuses before: one that does not leaves it to FerroUI.
    let quietly = quietly.filter(|quiet| !quiet.is_validated || about & 2 != 0);
    answers.keep(record_of(object).map_or(0, Record::class), |is_heard| {
        let told = if about & 1 != 0 { TOLD | OF_CLASS } else if is_heard { TOLD } else { 0 } | if about & 4 != 0 { ALWAYS } else { 0 };
        match quietly {
            Some(quiet) => {
                told | beside
                    | 1 << 33
                    | i64::from(quiet.effects)
                    | quiet.meta.map_or(0, |meta| i64::from(meta) << 16 | 1 << 32)
                    | if quiet.is_validated { VALIDATED } else { 0 }
                    | i64::from(quiet.members) << 40
            }
            None => told | i64::MIN,
        }
    })
}

/// Whether a property of FerroUI may get what .NET has written only when FerroUI looks: nobody hears the change before. A text block hears its text itself,
/// and has nobody else hear it: it lets go of its layout. One with inlines, which go with a new text, is watched (`managed_trees`).
fn takes_beside(object: &FerroObject, own: &'static FerroProperty) -> bool {
    if let Some(own) = own.as_styled::<Option<Rc<dyn IBrush>>>() {
        return may_wait(object, own, is_managed);
    }
    let is_quiet = |class: &TypeInfo| is_managed(class) || std::ptr::eq(class, TextBlock::TYPE);
    std::ptr::eq(own, TextBlock::text_property().as_property()) && may_wait(object, TextBlock::text_property(), is_quiet)
}

/// The text .NET wrote beside a value (`Place` in `managed_object.rs`): its place among the texts, its length and its time, none where that is over.
pub(crate) fn text(beside: u64) -> Option<String> {
    let changes = CHANGES.with(Cell::get)?;
    let (place, length) = (beside as usize & TEXTS, (beside >> 16) as usize & TEXTS);
    if beside >> 34 != u64::from(changes.text_time.get() & TEXT_TIME) || place + length > changes.text_count.get() as usize {
        return None;
    }
    // SAFETY: .NET wrote what is before the count, and writes behind it only.
    Some(crate::values::text_of(unsafe { std::slice::from_raw_parts(changes.texts.add(place), length) }))
}

/// The bits of the time a text comes with.
const TEXT_TIME: u32 = (1 << 30) - 1;

/// The list is not empty any more: FerroUI takes it with its next job at the latest. Once is enough for as long as that job waits (`is_awaited`),
/// however often the list is taken before. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_changes_wait() -> FerroStatus {
    call(|| {
        let Some(changes) = CHANGES.with(Cell::get) else { return };
        if changes.is_awaited.replace(1) == 0 {
            Dispatcher::ui_thread().post(
                || {
                    CHANGES.with(Cell::get).inspect(|changes| changes.is_awaited.set(0));
                    take();
                },
                DispatcherPriority::SEND,
            );
        }
    })
}

/// Takes the list now. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_changes_take() -> FerroStatus {
    call(take)
}

/// Takes the list for a function that looks at what is in it ([`take_first`]).
#[inline]
pub(crate) fn take_noted() -> FerroStatus {
    let is_noted = CHANGES.with(Cell::get).is_some_and(|changes| changes.count.get() != 0);
    if is_noted { ferro_avalonia_changes_take() } else { FERRO_OK }
}

/// What a function begins with that .NET calls after it wrote values, and that looks at them: it takes the list itself, so .NET makes no call for that
/// before. The generator of the bridge reads the line, and leaves that call out (`FerroElementBridge.Begin`). Where the list could not be taken the function does nothing.
macro_rules! take_first {
    () => {
        let taken = $crate::changes::take_noted();
        if taken != ferroui_capi::FERRO_OK {
            return taken;
        }
    };
}
pub(crate) use take_first;

/// Keeps what .NET noted for an object when its record goes. It calls nothing: the table of the handles may be open.
/// The list, which the record is in, is taken before anything looks.
pub(crate) fn leave(object: &FerroObject, noted: u32) {
    if let Some(changes) = CHANGES.with(Cell::get) {
        changes.left.borrow_mut().push((object.to_ref(), noted));
    }
}

/// Gives what .NET noted for an object (`Record::dirty`): the effects, and a value to the property of FerroUI with the ID above them.
fn give(object: &FerroObject, noted: u32) {
    if noted >> 16 != 0 {
        crate::store::give_beside(object, noted >> 16);
    }
    apply_effects(object, noted as u8);
}

/// Gives what is noted for everything in the list, in the order .NET wrote it: what is not valid any more is measured in the order in which it became so, and a
/// panel that hears of the first of its children asks what that one shows by now. What this calls may write more, which is taken too.
pub(crate) fn take() {
    let Some(changes) = CHANGES.with(Cell::get) else { return };
    loop {
        // Both lists until both are empty: what hears of an invalid layout may write more, or let go of an object whose record is further on. It may take the
        // list as well, from here on.
        let left = changes.left.borrow_mut().pop();
        if let Some((object, noted)) = left {
            give(&object, noted);
            continue;
        }
        let (place, count) = (changes.taken.get(), changes.count.get());
        if count == 0 {
            break;
        }
        // The last one leaves the list empty before it is given.
        let is_last = place + 1 == count;
        changes.taken.set(if is_last { 0 } else { place + 1 });
        if is_last {
            changes.count.set(0);
        }
        // SAFETY: a record lives as long as the process, and .NET writes no other address.
        let record = unsafe { &*changes.records.0[place as usize % CAPACITY].get() };
        let noted = record.dirty.replace(0);
        if noted != 0 {
            if let Some(object) = record.object() {
                give(&object, noted);
            }
        }
    }
    if changes.text_count.replace(0) != 0 {
        changes.text_time.set(changes.text_time.get().wrapping_add(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What .NET sees: nothing where it has to ask.
    fn seen(answers: &Answers, class: u32) -> Option<i64> {
        // SAFETY: the answers live as long as the program.
        Some(unsafe { crate::shared::answers::of(answers, class) }).filter(|answer| *answer != 0)
    }

    #[test]
    fn answers_are_kept_for_their_class() {
        let answers = Answers::new();
        assert_eq!(seen(answers, 3), None);
        assert!(!answers.is_unheard_by(3), "nobody asked .NET");
        assert_eq!(answers.keep(3, |is_heard| i64::from(is_heard) | 1 << 33), 1 << 33);
        assert_eq!((seen(answers, 3), seen(answers, 4)), (Some(1 << 33), None));
        assert!(answers.is_unheard_by(3) && !answers.is_unheard_by(4));
        // The table grows, and has the first one still.
        answers.keep(300, |_| 1 << 33 | TOLD);
        answers.keep(301, |_| i64::MIN | ALWAYS);
        answers.keep(302, |_| i64::MIN | ALWAYS | TOLD);
        assert_eq!([3, 4, 300, 301, 302].map(|class| answers.is_only_kept_by(class)), [false, false, false, true, false]);
        answers.keep(303, |_| i64::MIN | TOLD | OF_CLASS);
        assert_eq!([3, 4, 300, 301, 303].map(|class| answers.concerns(class)), [Some(false), None, Some(false), Some(true), Some(true)]);
        assert_eq!((seen(answers, 3), seen(answers, 300)), (Some(1 << 33), Some(1 << 33 | TOLD)));
        assert!(!answers.is_unheard_by(300) && !answers.is_unheard_by(301));
        // An object of no class .NET told has none.
        assert_eq!(answers.keep(0, |_| i64::MIN), i64::MIN);
        assert_eq!(seen(answers, 0), None);
    }

    #[test]
    fn who_listens_to_all_objects_is_heard_from_then_on() {
        let answers = Answers::new();
        answers.keep(3, |_| 1 << 33);
        answers.keep(4, |_| 1 << 33 | ALWAYS);
        assert!(answers.is_only_kept_by(4));
        // SAFETY: the answers live as long as the program.
        std::thread::spawn({
            let answers = std::ptr::from_ref(answers) as usize;
            move || unsafe { ferro_avalonia_heard(answers as *const Answers) }
        })
        .join()
        .unwrap();
        assert_eq!((seen(answers, 3), answers.is_unheard_by(3), answers.is_only_kept_by(4)), (None, false, false));
        answers.keep(3, |is_heard| {
            assert!(is_heard);
            1 << 33 | TOLD
        });
        assert_eq!((seen(answers, 3), seen(answers, 4)), (Some(1 << 33 | TOLD), None), "the others are asked for again");
    }
}
