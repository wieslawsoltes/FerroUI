//! What .NET asks of the layout of a window beside the C ABI, by the rules of [`crate::members`]: its layout manager as the interface it is there.
//!
//! A root of .NET in a window can have a layout manager of its own ([`ferro_avalonia_root_lay_out_with`]). The elements below it find that one where
//! others find the one of the window (`ferroui_base::language_binding::lay_out_with`), so the layout asks nobody whether there is one. FerroUI keeps
//! it with the root, whose slot attaches it to a window with that layout manager.

use crate::managed::{address_of, for_call, status_of, Addresses};
use crate::managed_calls::HOOK_ROOT;
use crate::managed_input::WeakObject;
use crate::members_controls::Handler;
use crate::records::{hold, record_of};
use ferroui_base::language_binding::{lay_out_with, source_within};
use ferroui_base::layout::{ILayoutManager, Layoutable};
use ferroui_base::rendering::IPresentationSource;
use ferroui_base::{FerroObject, Upcast};
use ferroui_capi::shim::{self, FerroReleaseFn};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_TYPE_MISMATCH};
use ferroui_capi_base::opaque;
use ferroui_controls::TopLevel;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;

/// The layout manager of a window, a popup or another root of controls. UI thread only.
///
/// # Safety
/// `out` can be written; the caller releases the handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_top_level_layout_manager(object: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(opaque::insert_rc_dyn::<dyn ILayoutManager>(shim::object::<TopLevel>(object)?.layout_manager()));
        Ok(())
    })
}

/// One that hears a layout manager until it is dropped.
struct Heard(Weak<dyn ILayoutManager>, u64);

impl Drop for Heard {
    fn drop(&mut self) {
        if let Some(manager) = self.0.upgrade() {
            manager.remove_layout_updated(self.1);
        }
    }
}

/// Tells a function that a layout pass is complete, for as long as there is the subscription in `out`. UI thread only.
///
/// # Safety
/// `release` may be called with `data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_layout_manager_layout_updated(
    this: FerroHandle,
    handler: Handler,
    data: *mut c_void,
    release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (handler, out) = unsafe { (shim::callback(handler, data, release)?, shim::out(out)?) };
        let manager = opaque::get_rc_dyn::<dyn ILayoutManager>(this)?;
        // SAFETY: the function takes the data it came with.
        let token = manager.add_layout_updated(Rc::new(move || unsafe { handler.function()(handler.user_data()) }));
        out.set(opaque::insert(Heard(Rc::downgrade(&manager), token)));
        Ok(())
    })
}

/// What .NET does with a layout manager of an application. The first argument of each is its weak handle.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LayoutManagerCalls {
    /// An element needs a measure.
    pub invalidate_measure: unsafe extern "C" fn(*mut c_void, *const FerroObject),
    /// An element needs an arrangement.
    pub invalidate_arrange: unsafe extern "C" fn(*mut c_void, *const FerroObject),
    /// Lays out what is to be laid out.
    pub execute: unsafe extern "C" fn(*mut c_void),
    /// Lays the root out for the first time.
    pub execute_initial: unsafe extern "C" fn(*mut c_void),
    /// Somebody hears which part of an element can be seen.
    pub register: unsafe extern "C" fn(*mut c_void, *const FerroObject),
    /// Nobody does any more.
    pub unregister: unsafe extern "C" fn(*mut c_void, *const FerroObject),
    /// Adds the listener with a number to the event of a complete pass, which tells it with [`ferro_avalonia_layout_pass_done`], or takes it away.
    pub hear: unsafe extern "C" fn(*mut c_void, i64, bool),
}

static CALLS: OnceLock<LayoutManagerCalls> = OnceLock::new();

ferroui_base::ferro_thread_local! {
    /// The layout managers the roots of .NET have, by the addresses of the roots.
    static MANAGERS: RefCell<Addresses<Rc<dyn ILayoutManager>>> = RefCell::new(Addresses::default());
    /// Who hears a pass of one of them, by the number .NET tells it with.
    static LISTENERS: RefCell<HashMap<i64, Rc<dyn Fn()>>> = RefCell::new(HashMap::new());
    /// The last of the numbers.
    static LAST: Cell<i64> = const { Cell::new(0) };
}

/// Sets what .NET does with the layout managers of applications. Once, before the first one.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_layout_manager_calls(calls: *const LayoutManagerCalls) {
    // SAFETY: the caller's.
    let _ = CALLS.set(unsafe { *calls });
}

/// A layout manager of .NET says that a pass is complete: to the listener with a number, unless that was taken away. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_layout_pass_done(number: i64) -> FerroStatus {
    crate::changes::take_first!();
    let listener = LISTENERS.with(|listeners| listeners.borrow().get(&number).cloned());
    status_of(|| {
        if let Some(listener) = listener {
            listener();
        }
    })
}

/// A layout manager of .NET, which the application keeps with its root.
struct NetLayoutManager(WeakObject);

impl NetLayoutManager {
    fn tell(&self, body: impl FnOnce(&LayoutManagerCalls, *mut c_void)) {
        if let Some(calls) = for_call(CALLS.get()) {
            body(calls, self.0 .0);
        }
    }
}

/// An element for .NET, which has its object by the address.
fn at(control: &Layoutable) -> *const FerroObject {
    std::ptr::from_ref::<FerroObject>(control.upcast())
}

// SAFETY of all calls: .NET gave the functions, and the elements live through the call.
impl ILayoutManager for NetLayoutManager {
    fn add_layout_updated(&self, handler: Rc<dyn Fn()>) -> u64 {
        let number = LAST.get() + 1;
        LAST.set(number);
        LISTENERS.with(|listeners| listeners.borrow_mut().insert(number, handler));
        self.tell(|calls, manager| unsafe { (calls.hear)(manager, number, true) });
        number as u64
    }

    fn remove_layout_updated(&self, token: u64) {
        let gone = LISTENERS.with(|listeners| listeners.borrow_mut().remove(&(token as i64)));
        if gone.is_some() {
            self.tell(|calls, manager| unsafe { (calls.hear)(manager, token as i64, false) });
        }
    }

    fn invalidate_measure(&self, control: &Layoutable) {
        self.tell(|calls, manager| unsafe { (calls.invalidate_measure)(manager, at(control)) });
    }

    fn invalidate_arrange(&self, control: &Layoutable) {
        self.tell(|calls, manager| unsafe { (calls.invalidate_arrange)(manager, at(control)) });
    }

    fn execute_layout_pass(&self) {
        self.tell(|calls, manager| unsafe { (calls.execute)(manager) });
    }

    fn execute_initial_layout_pass(&self) {
        self.tell(|calls, manager| unsafe { (calls.execute_initial)(manager) });
    }

    fn register_effective_viewport_listener(&self, control: &Layoutable) {
        self.tell(|calls, manager| unsafe { (calls.register)(manager, at(control)) });
    }

    fn unregister_effective_viewport_listener(&self, control: &Layoutable) {
        self.tell(|calls, manager| unsafe { (calls.unregister)(manager, at(control)) });
    }

    /// Who made it disposes of it.
    fn dispose(&self) {}
}

/// Has a layout manager of .NET lay out a root of .NET in a window and what is below it, for null again the one of the window. FerroUI has the weak handle
/// `manager` from then on. UI thread only.
///
/// # Safety
/// `manager` is null or such a handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_root_lay_out_with(root: FerroHandle, manager: *mut c_void) -> FerroStatus {
    let manager = (!manager.is_null()).then(|| Rc::new(NetLayoutManager(WeakObject(manager))) as Rc<dyn ILayoutManager>);
    crate::changes::take_first!();
    shim::run(|| {
        let root = shim::object::<Layoutable>(root)?;
        let object: &FerroObject = (*root).upcast();
        if record_of(object).is_none_or(|record| record.hooks() & HOOK_ROOT == 0) {
            return Err(shim::fault(FERRO_TYPE_MISMATCH, "Only a root of the application can have a layout manager of its own."));
        }
        hold(object);
        let before = MANAGERS.with(|managers| {
            let mut managers = managers.borrow_mut();
            match &manager {
                Some(manager) => managers.insert(address_of(object), manager.clone()),
                None => managers.remove(&address_of(object)),
            }
        });
        if manager.is_some() || before.is_some() {
            lay_out_with(&root, manager.as_ref());
        }
        Ok(())
    })
}

/// What shows a root of .NET that comes into a window, where it has a layout manager of its own.
pub(crate) fn source_of(root: &Layoutable, window: &Rc<dyn IPresentationSource>) -> Option<Rc<dyn IPresentationSource>> {
    let manager = MANAGERS.with(|managers| managers.borrow().get(&address_of(root.upcast())).cloned())?;
    Some(source_within(root, window, &manager))
}

/// Forgets the layout manager of a root .NET has no object for any more.
pub(crate) fn forget(root: usize) {
    let gone = MANAGERS.with(|managers| managers.borrow_mut().remove(&root));
    drop(gone);
}

#[cfg(test)]
// Those that show a window are called where the crate has one (`tests::on_the_ui_thread`).
#[cfg_attr(not(all(feature = "headless", feature = "skia")), allow(dead_code))]
pub(crate) mod tests {
    use super::*;

    /// One whose passes only tell that they are complete.
    #[derive(Default)]
    struct Passes(RefCell<Vec<(u64, Rc<dyn Fn()>)>>);

    impl ILayoutManager for Passes {
        fn add_layout_updated(&self, handler: Rc<dyn Fn()>) -> u64 {
            self.0.borrow_mut().push((7, handler));
            7
        }
        fn remove_layout_updated(&self, token: u64) {
            self.0.borrow_mut().retain(|(known, _)| *known != token);
        }
        fn invalidate_measure(&self, _: &Layoutable) {}
        fn invalidate_arrange(&self, _: &Layoutable) {}
        fn execute_layout_pass(&self) {
            let heard: Vec<_> = self.0.borrow().iter().map(|(_, handler)| handler.clone()).collect();
            heard.iter().for_each(|handler| handler());
        }
        fn execute_initial_layout_pass(&self) {}
        fn register_effective_viewport_listener(&self, _: &Layoutable) {}
        fn unregister_effective_viewport_listener(&self, _: &Layoutable) {}
        fn dispose(&self) {}
    }

    unsafe extern "C" fn count(data: *mut c_void) {
        // SAFETY: the test gives the address of a cell that outlives the subscription.
        let times = unsafe { &*(data as *const Cell<u32>) };
        times.set(times.get() + 1);
    }

    /// Who hears a layout manager hears each pass, and none after the subscription is released. On the UI thread.
    pub(crate) fn a_layout_manager_is_heard_until_its_subscription_ends() {
        let (manager, times, mut heard) = (Rc::new(Passes::default()), Cell::new(0u32), 0);
        let handle = opaque::insert_rc_dyn::<dyn ILayoutManager>(manager.clone());
        // SAFETY: the cell and the place for the subscription outlive the calls.
        let status = unsafe { ferro_avalonia_i_layout_manager_layout_updated(handle, Some(count), &times as *const Cell<u32> as *mut c_void, None, &mut heard) };
        assert_eq!(status, ferroui_capi::FERRO_OK);
        manager.execute_layout_pass();
        assert_eq!(times.get(), 1, "a pass is told");
        assert_eq!(opaque::ferro_opaque_release(heard), ferroui_capi::FERRO_OK);
        manager.execute_layout_pass();
        assert_eq!(times.get(), 1, "nobody hears it any more");
        assert_eq!(opaque::ferro_opaque_release(handle), ferroui_capi::FERRO_OK);
    }

    ferroui_base::ferro_thread_local! {
        /// What a layout manager of .NET was told: what, the manager, and the element or the number of a listener.
        static TOLD: RefCell<Vec<(char, usize, usize)>> = const { RefCell::new(Vec::new()) };
    }

    fn told() -> Vec<(char, usize, usize)> {
        TOLD.with(RefCell::take)
    }

    macro_rules! tells {
        ($($name:ident: $what:literal;)+) => {
            $(unsafe extern "C" fn $name(manager: *mut c_void, element: *const FerroObject) {
                TOLD.with(|told| told.borrow_mut().push(($what, manager as usize, element as usize)));
            })+
        };
    }

    tells! {
        measure: 'm';
        arrange: 'a';
        register: 'v';
        unregister: 'w';
    }

    unsafe extern "C" fn pass(manager: *mut c_void) {
        TOLD.with(|told| told.borrow_mut().push(('p', manager as usize, 0)));
    }

    unsafe extern "C" fn hear(manager: *mut c_void, number: i64, on: bool) {
        TOLD.with(|told| told.borrow_mut().push((if on { '+' } else { '-' }, manager as usize, number as usize)));
    }

    /// A root of .NET in a window has its layout manager, whenever it comes into the window, and only what is below it does. On the UI thread, with a
    /// platform for a window.
    #[cfg(feature = "headless")]
    pub(crate) fn a_root_has_a_layout_manager_of_dotnet() {
        use crate::managed::tests::{class, make, of_ferro};
        use ferroui_base::Ref;

        crate::managed_trees::tests::start();
        let calls = LayoutManagerCalls { invalidate_measure: measure, invalidate_arrange: arrange, execute: pass, execute_initial: pass, register, unregister, hear };
        // SAFETY: the table lives through the call.
        unsafe { ferro_avalonia_layout_manager_calls(&calls) };
        let (window, root) = (make(class("Window", HOOK_ROOT)), make(class("Border", HOOK_ROOT)));
        let of = |element: &Ref<Layoutable>| at(element) as usize;
        let border: Ref<Layoutable> = root.object.cast().unwrap();
        let (beside, child): (Ref<Layoutable>, Ref<Layoutable>) = (of_ferro("Border").cast().unwrap(), of_ferro("Border").cast().unwrap());
        border.visual_children().add(child.clone().upcast());
        let top = window.object.downcast_ref::<Layoutable>().unwrap().visual_children();
        top.add(beside.clone().upcast());

        // In no window yet: it has it from the first moment it is in one.
        let mut weak = 5u8;
        let manager = std::ptr::from_mut(&mut weak).cast::<c_void>();
        // SAFETY: .NET would have the handle; these functions only note it.
        assert_eq!(unsafe { ferro_avalonia_root_lay_out_with(root.handle, manager) }, ferroui_capi::FERRO_OK);
        let count = Rc::new(Cell::new(0));
        let times = count.clone();
        let heard = child.layout_updated(move || times.set(times.get() + 1));
        assert!(told().is_empty());
        top.add(border.clone().upcast());
        let (number, manager) = (LAST.get(), manager as usize);
        assert_eq!(told(), [('+', manager, number as usize)]);

        for element in [&child, &border, &beside] {
            element.measure(ferroui_base::Size::new(50.0, 50.0));
            element.arrange(ferroui_base::Rect::new(0.0, 0.0, 50.0, 50.0));
        }
        told();
        child.invalidate_measure();
        child.invalidate_measure();
        border.invalidate_arrange();
        beside.invalidate_measure();
        assert_eq!(told(), [('m', manager, of(&child)), ('a', manager, of(&border))]);

        // A pass .NET tells, and one it tells to nobody.
        assert_eq!([number, number + 1].map(|number| ferro_avalonia_layout_pass_done(number)), [ferroui_capi::FERRO_OK; 2]);
        assert_eq!(count.get(), 1);
        drop(heard);
        assert_eq!(told(), [('-', manager, number as usize)]);

        // Again the one of the window, which nobody of .NET hears. The handle is for another object once a look finds that its own is gone, which a program
        // may have until then.
        // SAFETY: none is one it may be given.
        assert_eq!(unsafe { ferro_avalonia_root_lay_out_with(root.handle, std::ptr::null_mut()) }, ferroui_capi::FERRO_OK);
        for found in [0, 2] {
            assert_ne!(crate::managed_released::ferro_avalonia_unused_weak() as usize, manager);
            crate::managed_collected::tests::look(false, &|one| if one.peer as usize == manager { found } else { 0 });
            crate::managed_released::ferro_avalonia_release_now();
        }
        assert_eq!(crate::managed_released::ferro_avalonia_unused_weak() as usize, manager);
        child.measure(ferroui_base::Size::new(50.0, 50.0));
        child.invalidate_measure();
        assert!(told().is_empty());
        for element in [&border, &beside] {
            top.remove(&element.clone().upcast());
        }
        root.release();
        window.release();
    }
}
