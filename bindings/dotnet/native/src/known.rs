//! The objects of FerroUI .NET has an object for that stand for themselves, as the entries of a file dialog: where each is with the weak handle of its
//! object of .NET, as [`crate::members_composition`] has them for those of a composition. All of it belongs to the UI thread.

use ferroui_capi::FerroHandle;
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

/// What .NET has an object for. While it is here its place is of no other object.
struct Known {
    object: Weak<dyn Any>,
    peer: isize,
}

#[derive(Default)]
struct All {
    known: HashMap<*const (), Known>,
    /// The weak handles of objects nobody has any more, for the next ones.
    unused: Vec<isize>,
    /// How many there may be until those nobody has any more are looked for.
    room: usize,
}

thread_local! {
    static ALL: RefCell<All> = RefCell::default();
}

/// The object of a handle and the number of its class, where it is of one of those .NET knows.
fn object_of(_handle: FerroHandle) -> Option<(i32, Rc<dyn Any>)> {
    #[cfg(feature = "dialogs")]
    if let Some(known) = crate::members_dialogs::known(_handle) {
        return Some(known);
    }
    None
}

/// The weak handle of the object of .NET for that of a handle, 0 for none, and the number of its class, 0 for a handle of something else.
pub(crate) fn peer(handle: FerroHandle) -> (isize, i32) {
    let Some((class, object)) = object_of(handle) else { return (0, 0) };
    let at = Rc::as_ptr(&object).cast::<()>();
    (ALL.with(|all| all.borrow().known.get(&at).map_or(0, |known| known.peer)), class)
}

/// Records the weak handle of a new object of .NET, or with 0 gives the one that is there for it ([`crate::members_composition::ferro_avalonia_known_as`]).
pub(crate) fn known_as(handle: FerroHandle, weak: isize) -> isize {
    let Some((_, object)) = object_of(handle) else { return 0 };
    ALL.with(|all| {
        let all = &mut *all.borrow_mut();
        let at = Rc::as_ptr(&object).cast::<()>();
        if weak == 0 {
            if let Some(known) = all.known.get(&at) {
                return known.peer;
            }
            if all.known.len() >= all.room {
                all.known.retain(|_, known| {
                    let is_there = known.object.strong_count() > 0;
                    if !is_there {
                        all.unused.push(known.peer);
                    }
                    is_there
                });
                all.room = (all.known.len() * 2).max(64);
            }
        }
        let peer = if weak == 0 { all.unused.pop().unwrap_or_default() } else { weak };
        if peer != 0 {
            all.known.insert(at, Known { object: Rc::downgrade(&object), peer });
        }
        peer
    })
}

#[cfg(all(test, feature = "dialogs"))]
pub(crate) mod tests {
    use super::*;
    use ferroui_capi_base::opaque;
    use ferroui_dialogs::internal::ManagedFileChooserItemViewModel;

    pub(crate) fn an_object_is_known_until_nobody_has_it() {
        let item = ManagedFileChooserItemViewModel::new();
        let (first, second) = (opaque::insert_rc(item.clone()), opaque::insert_rc(item.clone()));
        assert_eq!(known_as(first, 0), 0);
        assert_eq!(known_as(first, 8), 8);
        // Another handle of the object finds the same one.
        assert_eq!(peer(second).0, 8);
        assert_eq!(known_as(second, 0), 8);
        for handle in [first, second] {
            assert_eq!(ferroui_capi_base::ferro_opaque_release(handle), ferroui_capi::FERRO_OK);
        }
        drop(item);
        // The weak handle is for another object as soon as those that are gone are looked for.
        ALL.with(|all| all.borrow_mut().room = 0);
        let next = opaque::insert_rc(ManagedFileChooserItemViewModel::new());
        assert_eq!(known_as(next, 0), 8);
        assert_eq!(ferroui_capi_base::ferro_opaque_release(next), ferroui_capi::FERRO_OK);
    }
}
