//! What the first window is drawn with is begun with the first call into the library: the device, the context of the renderer with its pipelines, and
//! the fonts of the system need nothing of the application, so threads of their own make them while .NET compiles, builds the application and its view
//! (docs/avalonia-shim-architecture.md, "The start"). And the counters that say what a program does, also while nothing happens in it.

use crate::backend::{renderer_of, system_of};
use ferroui_base::diagnostics::start_times::{Activity, ACTIVITY};
use ferroui_base::rendering::FirstFramePipelines;
use std::sync::atomic::AtomicU64;

/// Begins what the windows of an application are drawn with, for the window system and the renderer it asks for, as `ferro_avalonia_init_backend`
/// has them: before that, with the first call into the library. Whether the application has windows on a screen: without one, as with the platform
/// without a screen, nothing is begun. Only the first call begins anything, nobody waits for it but the first window, and a process that ends does
/// not. UI thread only.
///
/// `FERROUI_FIRST_FRAME=prewarm` leaves it to the start of the platform, and `wait` to the first frame.
#[no_mangle]
pub extern "C" fn ferro_avalonia_start_ahead(windowing: i32, renderer: i32) -> bool {
    let Some(begin) = system_of(windowing).and_then(|system| system.ahead) else {
        return false;
    };
    if FirstFramePipelines::starts_ahead() {
        // The renderer first: the thread that makes the device goes on with what the renderer makes of it.
        begin(renderer_of(renderer).and_then(|renderer| renderer.ahead).and_then(|begin| begin()));
    }
    true
}

/// Four numbers the library counts while the program runs, to be read where they are: the turns of the UI thread that looked at the queue of the
/// dispatcher, the timers that woke it, the ticks of the render loop and the frames that were drawn. While nothing happens in an application, none of
/// them changes. Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_activity() -> *const u64 {
    let _leaf = crate::managed::leaf();
    // The four are all there is in the struct, one after the other.
    const _: () = assert!(std::mem::size_of::<Activity>() == 4 * std::mem::size_of::<AtomicU64>());
    std::ptr::from_ref(&ACTIVITY).cast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{FERRO_RENDERER_AUTO, FERRO_WINDOWING_HEADLESS};

    /// An application without a screen, as every test of a control is, has no thread for one.
    #[cfg(feature = "headless")]
    #[test]
    fn nothing_is_begun_without_a_screen() {
        crate::offered::all();
        assert!(!ferro_avalonia_start_ahead(FERRO_WINDOWING_HEADLESS, FERRO_RENDERER_AUTO));
        #[cfg(feature = "skia")]
        assert!(ferroui_skia::start_ahead::metal_context().is_some() == cfg!(target_vendor = "apple"), "the first window makes its own context");
    }

    #[test]
    fn the_numbers_lie_where_they_are_read() {
        use std::sync::atomic::Ordering;
        // SAFETY: four numbers of the library, which stay where they are.
        let read = |at: usize| unsafe { ferro_avalonia_activity().add(at).read_volatile() };
        for (at, count) in [&ACTIVITY.turns, &ACTIVITY.timers, &ACTIVITY.ticks, &ACTIVITY.frames].into_iter().enumerate() {
            let before = read(at);
            count.fetch_add(1, Ordering::Relaxed);
            assert!(read(at) > before);
        }
    }
}
