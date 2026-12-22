//! Values .NET wrote into the slots of objects itself, and what they have an effect on.
//!
//! Most changes of a size or an offset are heard by nobody: they only make a layout or a drawing invalid, which is looked at later.
//! For those .NET writes the slot, notes the effect in the record of the object and the record in a list ([`Changes`]). FerroUI
//! takes the list as a whole ([`take`]) before anything looks: a layout pass, a call of .NET, or its next job. The values themselves
//! are never late, for they are written where every side reads them.

use crate::records::{record_of, Record};
use crate::slots::quiet;
use ferroui_base::language_binding::{apply_effects, set_hooks, Hooks, Marks};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{FerroObject, FerroProperty, Ref};
use ferroui_capi::{call, FerroStatus};
use std::cell::{Cell, RefCell};
use std::mem::offset_of;

/// The records a list holds before .NET has it taken.
const CAPACITY: usize = 1020;

/// The records of the objects with an effect that is not taken yet. .NET declares the same struct (`FerroChanges`).
#[repr(C)]
pub struct Changes {
    count: Cell<u32>,
    capacity: u32,
    records: [Cell<*const Record>; CAPACITY],
    /// Objects whose record went with an effect that is not given yet. .NET does not know of them.
    left: RefCell<Vec<(Ref<FerroObject>, u8)>>,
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
    ferroui_base::language_binding::hearing_version().as_ptr()
}

/// Has FerroUI tell this thread of listeners and before it looks at a layout.
pub(crate) fn listen() {
    set_hooks(&Hooks { watch, look: take, is_own: crate::managed::is_managed, hears: crate::store::hears, assets: crate::managed_fonts::asset });
}

/// An object hears more than it did.
fn watch(object: &FerroObject, properties: Marks) {
    if let Some(record) = record_of(object) {
        record.add_watch(properties);
    }
}

/// Whether .NET may write a property of the objects of the class of `object` itself: -1 where a change has to be heard at once, else
/// its effects in the lowest byte, and from bit 16 the meta word of a new slot, with bit 32 set where .NET may make one. Bit 34: FerroUI refuses
/// some values. From bit 40: how many members an enumeration has, which .NET writes as their numbers. UI thread only.
///
/// # Safety
/// The addresses are those of an object and a property of FerroUI.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_quiet(object: *const FerroObject, property: *const FerroProperty, kind: u32) -> i64 {
    // SAFETY: the caller's; a property lives as long as the program.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    let mut answer = -1;
    call(|| {
        if let Some(quiet) = quiet(object, property, kind) {
            answer = i64::from(quiet.effects) | quiet.meta.map_or(0, |meta| i64::from(meta) << 16 | 1 << 32) | i64::from(quiet.is_validated) << 34 | i64::from(quiet.members) << 40;
        }
    });
    answer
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

/// Keeps what changes of an object have an effect on when its record goes. It calls nothing: the table of the handles may be open.
/// The list, which the record is in, is taken before anything looks.
pub(crate) fn leave(object: &FerroObject, effects: u8) {
    if let Some(changes) = CHANGES.with(Cell::get) {
        changes.left.borrow_mut().push((object.to_ref(), effects));
    }
}

/// Gives the effects of everything in the list. What they call may write more, which is taken too.
pub(crate) fn take() {
    let Some(changes) = CHANGES.with(Cell::get) else { return };
    loop {
        // Both lists until both are empty: what hears of an invalid layout may write more, behind the place this one is at, or let go of
        // an object whose record is further on.
        let left = changes.left.borrow_mut().pop();
        if let Some((object, effects)) = left {
            apply_effects(&object, effects);
            continue;
        }
        let Some(place) = changes.count.get().checked_sub(1) else { break };
        changes.count.set(place);
        // SAFETY: a record lives as long as the process, and .NET writes no other address.
        let record = unsafe { &*changes.records[place as usize % CAPACITY].get() };
        let effects = record.dirty.replace(0);
        if effects != 0 {
            if let Some(object) = record.object() {
                apply_effects(&object, effects as u8);
            }
        }
    }
}
