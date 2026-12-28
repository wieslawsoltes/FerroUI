//! The route of an event that an application builds and raises itself (`EventRoute`), by the rules of [`crate::members`]. FerroUI has the route, with the elements on
//! it and their handlers on both sides; a delegate the application adds is .NET's, by a handle that keeps it for as long as the route has it.

use crate::managed::for_call;
use crate::managed_input::{event_of, is_heard_from, run_added};
use crate::members_handlers::Kept;
use ferroui_base::interactivity::{EventRoute, IRoutedEventArgs, Interactive, RoutedEvent, RoutingStrategies};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NULL_POINTER};
use ferroui_capi_base::opaque;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::OnceLock;

/// What .NET does with what an application adds to a route.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RouteCalls {
    /// The route has no use for an object any more, whose handle goes with this. Any thread.
    pub release: unsafe extern "C" fn(*mut c_void),
}

static CALLS: OnceLock<RouteCalls> = OnceLock::new();

/// Sets what .NET does with what an application adds to a route. Once, before it makes one.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_route_calls(calls: *const RouteCalls) {
    // SAFETY: the caller's.
    let _ = CALLS.set(unsafe { *calls });
}

/// A delegate of an application, which .NET keeps until this goes; null for none.
struct Own {
    kept: Kept,
    calls: &'static RouteCalls,
}

impl Own {
    fn kept(&self) -> Kept {
        self.kept
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        if !self.kept.is_null() && !crate::managed::is_process_exiting() {
            // SAFETY: .NET gave the function and the handle, which nobody uses after this.
            unsafe { (for_call(self.calls).release)(self.kept) };
        }
    }
}

/// An event by its number, which .NET gives as the handle of one.
fn known(e: FerroHandle) -> Outcome<(i32, RoutedEvent)> {
    let number = i32::try_from(e).ok();
    number.and_then(|number| Some((number, event_of(number)?))).ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "there is no such event"))
}

/// Makes a route for an event, without anybody on it. UI thread only.
///
/// # Safety
/// `out` can be written; the caller releases the handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_event_route_new(e: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(opaque::insert(EventRoute::new(&known(e)?.1)));
        Ok(())
    })
}

/// The route of an event from an element, with the handlers of both sides. One nobody on the way may hear has none. UI thread only.
///
/// # Safety
/// `out` can be written; the caller releases the handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_interactive_build_event_route(object: FerroHandle, e: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let (element, (number, event)) = (shim::object::<Interactive>(object)?, known(e)?);
        out.set(opaque::insert(if is_heard_from(&element, number) { element.build_event_route(&event) } else { EventRoute::new(&event) }));
        Ok(())
    })
}

/// Adds a handler to a route: a delegate of an application for an element, with what calls it, null where it is called by itself. UI thread only.
///
/// # Safety
/// `handler` and `adapter` are handles that keep the two, each of which goes back once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_event_route_add(
    this: FerroHandle,
    target: FerroHandle,
    handler: Kept,
    routes: i32,
    handled_events_too: bool,
    adapter: Kept,
) -> FerroStatus {
    shim::run(|| {
        let calls = for_call(CALLS.get()).ok_or_else(|| shim::fault(FERRO_INVALID_STATE, "no functions of .NET are set"))?;
        let (handler, adapter) = (Own { kept: handler, calls }, Own { kept: adapter, calls });
        if handler.kept().is_null() {
            return Err(shim::fault(FERRO_NULL_POINTER, "a route takes a handler"));
        }
        let target = shim::object::<Interactive>(target)?;
        let run = Rc::new(move |target: &Interactive, args: &dyn IRoutedEventArgs| run_added(target, args, handler.kept(), adapter.kept()));
        opaque::with_mut::<EventRoute, _>(this, |route| {
            route.add(&target, run, RoutingStrategies::from_bits_truncate(routes), handled_events_too);
            Ok(())
        })
    })
}
