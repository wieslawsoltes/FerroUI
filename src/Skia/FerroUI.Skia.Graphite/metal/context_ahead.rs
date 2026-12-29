//! The Graphite context of the first window, made while the application is still starting (docs/porting/desktop-performance.md, section 9.120).
//!
//! Not from upstream. A context needs the device and its queue and nothing else of the application, so whoever makes the device ahead of the
//! first window makes the context with it, on the same thread. The first [`GraphiteMetalSkiaGpu`](super::GraphiteMetalSkiaGpu) of that device takes it, and
//! waits for the rest of it where it is not done; one of another device, and every later one, makes its own.

use super::AutoReleasePool;
use crate::graphite::pipeline_gate::GatedContext;
use ferroui_rendering_contracts::utilities::{MadeAhead, Promise};
use std::ffi::c_void;

/// A context, with the device and the queue it was made for.
pub(super) struct Made {
    device: usize,
    queue: usize,
    context: GatedContext,
}

// SAFETY: a Graphite context is not bound to the thread that made it; Skia asks only that one thread uses it at a time (`SharedContext` in
// `graphite/graphite_gr_context.rs`). This one is moved to the thread that takes it, and the one that made it keeps nothing of it: the
// precompile context it gave to a thread is made to be used beside it. The recorder that is made with it is moved with it.
unsafe impl Send for Made {}

static CONTEXT: MadeAhead<Made> = MadeAhead::new();

/// The right to make the context of the first window. Dropped without it, the window makes its own.
#[must_use]
#[doc(hidden)]
pub struct MetalContextAhead(Promise<Made>);

impl MetalContextAhead {
    /// Asks for it, before the thread that makes it is started: from then on the first window waits for it. `None` where somebody asked before, or where another driver of Skia draws.
    pub fn ask() -> Option<Self> {
        if !crate::draws_with_metal() {
            return None;
        }
        Self::ask_for(&CONTEXT)
    }

    pub(super) fn ask_for(place: &'static MadeAhead<Made>) -> Option<Self> {
        place.promise().map(Self)
    }

    /// Makes the context, with the pipelines of the records on the pipeline pool.
    ///
    /// # Safety
    ///
    /// `device` is a live `id<MTLDevice>` and `queue` a live `id<MTLCommandQueue>` of it.
    pub unsafe fn make(self, device: *mut c_void, queue: *mut c_void) {
        let _pool = AutoReleasePool::new();
        let gpu_budget = crate::graphite::default_graphite_gpu_budget(None);
        // SAFETY: the caller's.
        if let Some(context) = unsafe { super::skia_metal_gpu::make_context(device, queue, gpu_budget) } {
            self.0.keep(Made { device: device as usize, queue: queue as usize, context });
        }
    }
}

/// The context that was made ahead for `device` and `queue`, waited for while it is being made. One for another device stays for the window of
/// that one.
pub(super) fn take(device: *mut c_void, queue: *mut c_void) -> Option<GatedContext> {
    take_from(&CONTEXT, device, queue)
}

pub(super) fn take_from(place: &MadeAhead<Made>, device: *mut c_void, queue: *mut c_void) -> Option<GatedContext> {
    place.take_if(|made| made.device == device as usize && made.queue == queue as usize).map(|made| made.context)
}
