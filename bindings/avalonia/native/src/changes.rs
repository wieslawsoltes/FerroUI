//! Values .NET wrote into the slots of objects itself, and what they have an effect on.
//!
//! Most changes of a size or an offset are heard by nobody: they only make a layout or a drawing invalid, which is looked at later.
//! For those .NET writes the slot, notes the effect in the record of the object and the record in a list ([`Changes`]). FerroUI
//! takes the list as a whole ([`take`]) before anything looks: a layout pass, a call of .NET, or its next job. The values themselves
//! are never late, for they are written where every side reads them.

use crate::managed::is_managed;
use crate::records::{record_of, Record};
use crate::slots::quiet;
use crate::store::own_beside;
use ferroui_base::language_binding::{apply_effects, effects_on, hearing_version, set_hooks, Hooks, Marks};
use ferroui_base::media::IBrush;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{FerroObject, FerroProperty, Ref};
use ferroui_capi::{call, FerroStatus};
use std::cell::{Cell, RefCell};
use std::mem::offset_of;
use std::rc::Rc;
use std::sync::atomic::{fence, AtomicBool, AtomicU32, Ordering};

/// The records a list holds before .NET has it taken.
const CAPACITY: usize = 1020;

/// The records of the objects with an effect that is not taken yet: .NET adds one behind the last.
#[repr(C)]
pub struct Changes {
    pub count: Cell<u32>,
    pub capacity: u32,
    records: [Cell<*const Record>; CAPACITY],
    /// Objects whose record went with something that is not given yet. .NET does not know of them.
    left: RefCell<Vec<(Ref<FerroObject>, u32)>>,
}

const _: () = assert!(offset_of!(Changes, records) == 8);

ferroui_base::ferro_thread_local! {
    static CHANGES: Cell<Option<&'static Changes>> = const { Cell::new(None) };
    /// A job that takes the list waits for its turn.
    static IS_POSTED: Cell<bool> = const { Cell::new(false) };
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
                records: [const { Cell::new(std::ptr::null()) }; CAPACITY],
                left: RefCell::default(),
            }))
        });
        slot.set(Some(changes));
        std::ptr::from_ref(changes)
    })
}

/// The address of the number that changes whenever an answer of [`ferro_avalonia_quiet`] may. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_hearing_version() -> *const u32 {
    hearing_version().as_ptr()
}

/// Has FerroUI tell this thread of listeners and before it looks at a layout.
pub(crate) fn listen() {
    ferroui_base::language_binding::set_asset_scheme("avares");
    set_hooks(&Hooks { watch, look: take, is_own: is_managed, hears: crate::store::hears, assets: crate::managed_fonts::asset });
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
/// The property of FerroUI beside the one of .NET takes brushes, and a change of it has effects only: it may get a color when FerroUI looks.
const BESIDE: i64 = 1 << 37;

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
/// bit 37 that the property of FerroUI beside this one may get the color of a brush with the effects (`Place` in `managed_object.rs`).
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
    call(|| quietly = property.and_then(|property| quiet(object, property, kind)));
    let beside = quietly.as_ref().and(property).and_then(own_beside).and_then(|own| own.as_styled::<Option<Rc<dyn IBrush>>>());
    let beside = if beside.is_some_and(|own| effects_on(object, own, is_managed).is_some()) { BESIDE } else { 0 };
    // What FerroUI refuses, a property of .NET refuses before: one that does not leaves it to FerroUI.
    let quietly = quietly.filter(|quiet| !quiet.is_validated || about & 2 != 0);
    answers.keep(record_of(object).map_or(0, Record::class), |is_heard| {
        let told = if about & 1 != 0 || is_heard { TOLD } else { 0 } | if about & 4 != 0 { ALWAYS } else { 0 };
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

/// The list is not empty any more: FerroUI takes it with its next job at the latest. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_changes_wait() -> FerroStatus {
    call(|| {
        if !IS_POSTED.with(|posted| posted.replace(true)) {
            Dispatcher::ui_thread().post(
                || {
                    IS_POSTED.with(|posted| posted.set(false));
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

/// Gives what is noted for everything in the list. What that calls may write more, which is taken too.
pub(crate) fn take() {
    let Some(changes) = CHANGES.with(Cell::get) else { return };
    loop {
        // Both lists until both are empty: what hears of an invalid layout may write more, behind the place this one is at, or let go of
        // an object whose record is further on.
        let left = changes.left.borrow_mut().pop();
        if let Some((object, noted)) = left {
            give(&object, noted);
            continue;
        }
        let Some(place) = changes.count.get().checked_sub(1) else { break };
        changes.count.set(place);
        // SAFETY: a record lives as long as the process, and .NET writes no other address.
        let record = unsafe { &*changes.records[place as usize % CAPACITY].get() };
        let noted = record.dirty.replace(0);
        if noted != 0 {
            if let Some(object) = record.object() {
                give(&object, noted);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What .NET sees: nothing where it has to ask.
    fn seen(answers: &Answers, class: u32) -> Option<i64> {
        let is_valid = answers.version.load(Ordering::Relaxed) == hearing_version().load(Ordering::Relaxed) && class < answers.count.get();
        // SAFETY: there are `count` answers.
        is_valid.then(|| unsafe { *answers.all.get().add(class as usize) }).filter(|answer| *answer != 0)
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
        answers.keep(4, |_| 1 << 33);
        // SAFETY: the answers live as long as the program.
        std::thread::spawn({
            let answers = std::ptr::from_ref(answers) as usize;
            move || unsafe { ferro_avalonia_heard(answers as *const Answers) }
        })
        .join()
        .unwrap();
        assert_eq!((seen(answers, 3), answers.is_unheard_by(3)), (None, false));
        answers.keep(3, |is_heard| {
            assert!(is_heard);
            1 << 33 | TOLD
        });
        assert_eq!((seen(answers, 3), seen(answers, 4)), (Some(1 << 33 | TOLD), None), "the others are asked for again");
    }
}
