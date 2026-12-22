//! What .NET asks of the layout of a window beside the C ABI, by the rules of [`crate::members`]: its layout manager as the interface it is there.

use crate::members_controls::Handler;
use ferroui_base::layout::ILayoutManager;
use ferroui_capi::shim::{self, FerroReleaseFn};
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_base::opaque;
use ferroui_controls::TopLevel;
use std::ffi::c_void;
use std::rc::{Rc, Weak};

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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ferroui_base::layout::Layoutable;
    use std::cell::{Cell, RefCell};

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
}
