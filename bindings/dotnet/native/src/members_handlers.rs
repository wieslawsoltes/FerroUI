//! What the composition has of an application, by the rules of `members.rs`: the list the stops of a gradient brush are in, and the handler that draws
//! a custom visual, with its messages.
//!
//! .NET gives a handle that keeps the object alive ([`Kept`]), which is FerroUI's until it has no use for it any more ([`Own`]). A handler is called on
//! the thread that draws the frames, once for what it does: it draws with records in shared memory (`immediate_drawing.rs`), and asks for its size, the
//! time or another frame by the functions of the C ABI for what FerroUI has of it.

use crate::immediate_drawing::{self, FerroImmediateDrawing};
use crate::managed::for_call;
use crate::members_composition::{gradient_brush_of, make_visual, stop_of, visual_of};
use ferroui_base::media::immutable::ImmutableGradientStop;
use ferroui_base::media::{Color, IGradientStop, ImmediateDrawingContext};
use ferroui_base::rendering::composition::{
    CompositionCustomVisual, CompositionCustomVisualHandler, CompositionVisual, Compositor, GradientStopSource, ICompositionCustomVisualHandler,
};
use ferroui_base::Rect;
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_TYPE_MISMATCH};
use ferroui_capi_base::{opaque, FerroBaseRect};
use std::any::Any;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

/// A handle of .NET that keeps an object of an application alive, null for none. Who gets one frees it.
pub type Kept = *mut c_void;

/// What .NET does with the objects of an application the composition has, each by its handle. Those of a handler are called on the thread that draws.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CompositionCalls {
    /// Says what the stops in a list are now, with [`ferro_avalonia_composition_stops`], which takes the address that comes with it.
    pub stops: unsafe extern "C" fn(*mut c_void, *mut c_void),
    /// Gives a handler a handle of what FerroUI has of it (`CompositionCustomVisualHandler`), which is its from then on.
    pub attach: unsafe extern "C" fn(*mut c_void, FerroHandle),
    /// Gives a handler a message, by the handle of that.
    pub message: unsafe extern "C" fn(*mut c_void, *mut c_void),
    /// The next frame begins, which a handler asked for.
    pub frame: unsafe extern "C" fn(*mut c_void),
    /// Writes where a handler draws.
    pub bounds: unsafe extern "C" fn(*mut c_void, *mut [f64; 4]),
    /// Has a handler draw: what it draws lies in the memory when this returns.
    pub render: unsafe extern "C" fn(*mut c_void, *mut FerroImmediateDrawing),
    /// FerroUI has no use for an object any more, whose handle goes with this. Any thread.
    pub release: unsafe extern "C" fn(*mut c_void),
}

static CALLS: OnceLock<CompositionCalls> = OnceLock::new();

/// Sets what .NET does with the objects of an application the composition has. Once, before it makes a compositor.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_calls(calls: *const CompositionCalls) {
    // SAFETY: the caller's.
    let _ = CALLS.set(unsafe { *calls });
}

/// An object of an application, which .NET keeps until this goes.
struct Own {
    /// The handle as a number: it goes with a message or a handler from one thread to another.
    kept: usize,
    calls: &'static CompositionCalls,
}

impl Own {
    fn take(kept: Kept) -> Outcome<Self> {
        let calls = for_call(CALLS.get()).ok_or_else(|| shim::fault(FERRO_INVALID_STATE, "no functions of .NET are set"))?;
        Ok(Self { kept: kept as usize, calls })
    }

    fn kept(&self) -> Kept {
        self.kept as Kept
    }

    /// The functions of .NET, for who calls one of them now.
    fn calls(&self) -> &'static CompositionCalls {
        for_call(self.calls)
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        if self.kept != 0 {
            if crate::managed::is_process_exiting() {
                return;
            }
            // SAFETY: .NET gave the function and the handle, which nobody uses after this.
            unsafe { (self.calls().release)(self.kept()) };
        }
    }
}

// ---- the stops of a gradient brush -------------------------------------------------------------------------------------

impl GradientStopSource for Own {
    fn gradient_stops(&self) -> Vec<Rc<dyn IGradientStop>> {
        let mut stops = Vec::<Rc<dyn IGradientStop>>::new();
        // SAFETY: .NET keeps the list as long as this is there, and uses the address only while it is called.
        unsafe { (self.calls().stops)(self.kept(), std::ptr::from_mut(&mut stops).cast()) };
        stops
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Says what the stops in a list of an application are (`stops` of [`CompositionCalls`]): their count with the place and the color of each, as those of a
/// brush are written (`described.rs`), and the handle of each that is one of the composition, whose values may be animated, 0 for others.
///
/// # Safety
/// `into` is the address `stops` was called with, while it is called. `handles` has `count` handles, and `numbers` has `numbers_count` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_stops(
    into: *mut c_void,
    handles: *const FerroHandle,
    count: i64,
    numbers: *const f64,
    numbers_count: i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for all.
        let (stops, handles, numbers) =
            unsafe { (&mut *into.cast::<Vec<Rc<dyn IGradientStop>>>(), shim::slice(handles, count)?, shim::slice(numbers, numbers_count)?) };
        if numbers.len() != 1 + 2 * handles.len() {
            return Err(shim::fault(FERRO_INVALID_ARGUMENT, "a stop has a place and a color"));
        }
        stops.extend(handles.iter().zip(numbers[1..].chunks_exact(2)).map(|(&handle, of)| -> Rc<dyn IGradientStop> {
            match stop_of(handle) {
                Some(stop) => stop,
                None => Rc::new(ImmutableGradientStop::new(of[0], Color::from_uint32(of[1] as u32))),
            }
        }));
        Ok(())
    })
}

/// The list of .NET the stops of a gradient brush are in, by the handle it was given with, which stays the brush's; null for none. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_gradient_brush_gradient_stops(this: FerroHandle, out: *mut Kept) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let source = gradient_brush_of(this)?.gradient_stop_source();
        out.set(source.as_ref().and_then(|source| source.as_any().downcast_ref::<Own>()).map_or(std::ptr::null_mut(), Own::kept));
        Ok(())
    })
}

/// Has the stops of a gradient brush in a list of .NET from now on, which is asked for them when the brush is committed. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_gradient_brush_set_gradient_stops(this: FerroHandle, value: Kept) -> FerroStatus {
    shim::run(|| {
        let own = Own::take(value)?;
        let source: Option<Rc<dyn GradientStopSource>> = if own.kept == 0 { None } else { Some(Rc::new(own)) };
        gradient_brush_of(this)?.set_gradient_stop_source(source);
        Ok(())
    })
}

// ---- the handler of a custom visual ------------------------------------------------------------------------------------

/// A handler of an application, on the thread that draws.
struct OwnHandler {
    /// What FerroUI has of a handler. That of .NET has a handle of it, by which it asks for its size or for another frame.
    base: Rc<CompositionCustomVisualHandler>,
    own: Own,
}

impl OwnHandler {
    fn new(own: Own) -> Self {
        let base = Rc::new(CompositionCustomVisualHandler::new());
        // SAFETY: .NET gave the function and the handle, which it keeps as long as `own` is there. So it does for the other calls below.
        unsafe { (own.calls().attach)(own.kept(), opaque::insert_rc(base.clone())) };
        Self { base, own }
    }
}

impl ICompositionCustomVisualHandler for OwnHandler {
    fn handler_base(&self) -> &CompositionCustomVisualHandler {
        &self.base
    }

    fn on_message(&self, message: Arc<dyn Any + Send + Sync>) {
        if let Some(message) = message.downcast_ref::<Own>() {
            // SAFETY: as in `new`; the message lives through the call.
            unsafe { (self.own.calls().message)(self.own.kept(), message.kept()) };
        }
    }

    fn on_animation_frame_update(&self) {
        // SAFETY: as in `new`.
        unsafe { (self.own.calls().frame)(self.own.kept()) };
    }

    fn on_render(&self, drawing_context: &mut ImmediateDrawingContext<'_>) {
        // SAFETY: as in `new`; the drawing lives through the call.
        immediate_drawing::render(drawing_context, |drawing| unsafe { (self.own.calls().render)(self.own.kept(), drawing) });
    }

    fn get_render_bounds(&self) -> Rect {
        let mut bounds = [0.0; 4];
        // SAFETY: as in `new`; the bounds live through the call.
        unsafe { (self.own.calls().bounds)(self.own.kept(), &mut bounds) };
        let [x, y, width, height] = bounds;
        Rect::new(x, y, width, height)
    }
}

/// Makes a visual that a handler of an application draws. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_create_custom_visual(this: FerroHandle, handler: Kept, out: *mut FerroHandle) -> FerroStatus {
    let own = Own::take(handler);
    let made = |compositor: &Rc<Compositor>| -> Outcome<Rc<CompositionVisual>> {
        let own = own?;
        if own.kept == 0 {
            return Err(shim::fault(FERRO_INVALID_ARGUMENT, "a custom visual needs a handler"));
        }
        // The handler is the drawing thread's, which makes what calls it.
        Ok(Rc::clone(&compositor.create_custom_visual(move || Rc::new(OwnHandler::new(own)))))
    };
    // SAFETY: the caller's.
    unsafe { make_visual(this, out, made) }
}

/// Sends a message to the handler of a custom visual, which gets it on the thread that draws with the next commit. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_custom_visual_send_handler_message(this: FerroHandle, message: Kept) -> FerroStatus {
    shim::run(|| {
        let message = Own::take(message)?;
        let visual = CompositionCustomVisual::from_visual(&visual_of(this)?)
            .ok_or_else(|| shim::fault(FERRO_TYPE_MISMATCH, "the object is not of the class the function is for"))?;
        visual.send_handler_message(Arc::new(message));
        Ok(())
    })
}

/// Where a handler draws that does not say it: all of its visual. The thread that draws only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_custom_visual_handler_get_render_bounds(this: FerroHandle, out: *mut FerroBaseRect) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let size = opaque::with::<CompositionCustomVisualHandler, _>(this, |handler| Ok(handler.effective_size()))?;
        out.set(FerroBaseRect { x: 0.0, y: 0.0, width: size.x, height: size.y });
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// What the functions of this test were called with, by the handle.
    static SEEN: Mutex<Vec<(&'static str, usize)>> = Mutex::new(Vec::new());

    fn seen(what: &'static str, kept: *mut c_void) {
        SEEN.lock().unwrap().push((what, kept as usize));
    }

    unsafe extern "C" fn stops(kept: *mut c_void, into: *mut c_void) {
        let count = kept as usize - 1;
        let numbers: Vec<f64> = std::iter::once(count as f64).chain((0..count).flat_map(|at| [at as f64 / 4.0, f64::from(0xff00_0000 + at as u32)])).collect();
        // SAFETY: the address this was called with, and the memory of two vectors.
        let status = unsafe { ferro_avalonia_composition_stops(into, vec![0; count].as_ptr(), count as i64, numbers.as_ptr(), numbers.len() as i64) };
        assert_eq!(status, ferroui_capi::FERRO_OK);
    }

    unsafe extern "C" fn attach(kept: *mut c_void, base: FerroHandle) {
        seen("attach", kept);
        // No visual has the handler yet.
        assert!(opaque::with::<CompositionCustomVisualHandler, _>(base, |_| Ok(())).is_ok());
        ferroui_capi_base::ferro_opaque_release(base);
    }

    unsafe extern "C" fn message(kept: *mut c_void, message: *mut c_void) {
        seen("message", kept);
        seen("of", message);
    }

    unsafe extern "C" fn frame(kept: *mut c_void) {
        seen("frame", kept);
    }

    unsafe extern "C" fn bounds(_: *mut c_void, out: *mut [f64; 4]) {
        // SAFETY: the bounds of `get_render_bounds`.
        unsafe { *out = [1.0, 2.0, 3.0, 4.0] };
    }

    unsafe extern "C" fn render(kept: *mut c_void, _: *mut FerroImmediateDrawing) {
        seen("render", kept);
    }

    unsafe extern "C" fn release(kept: *mut c_void) {
        seen("release", kept);
    }

    /// `KnownObjects.lean`: a handle is freed as often as it was given, after the last call that has it, on whichever thread that is.
    #[test]
    fn an_object_of_an_application_is_freed_once_and_after_its_last_call() {
        let calls = CompositionCalls { stops, attach, message, frame, bounds, render, release };
        // SAFETY: functions of this module.
        unsafe { ferro_avalonia_composition_calls(&calls) };
        let own = |number: usize| Own::take(number as Kept).ok().expect("the functions are set");

        let list = own(4);
        let read = list.gradient_stops();
        assert_eq!(read.iter().map(|stop| (stop.offset(), stop.color().to_uint32())).collect::<Vec<_>>(), [(0.0, 0xff00_0000), (0.25, 0xff00_0001), (0.5, 0xff00_0002)]);
        drop(list);
        assert_eq!(SEEN.lock().unwrap().split_off(0), [("release", 4)]);

        let (handler, sent) = (own(16), own(32));
        std::thread::spawn(move || {
            let handler = OwnHandler::new(handler);
            handler.on_message(Arc::new(sent));
            handler.on_message(Arc::new("not one of .NET"));
            handler.on_animation_frame_update();
            assert_eq!(handler.get_render_bounds(), Rect::new(1.0, 2.0, 3.0, 4.0));
        })
        .join()
        .unwrap();
        assert_eq!(
            SEEN.lock().unwrap().split_off(0),
            [("attach", 16), ("message", 16), ("of", 32), ("release", 32), ("frame", 16), ("release", 16)]
        );

        // A message that is nothing has nothing to free.
        drop(own(0));
        assert!(SEEN.lock().unwrap().is_empty());
    }
}
