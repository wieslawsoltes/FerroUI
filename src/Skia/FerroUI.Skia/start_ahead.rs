//! What this renderer needs of the system and not of the application, begun on threads of its own while the application is still starting
//! (docs/porting/desktop-performance.md, section 9.120). Not from upstream; for the binding of another language, whose runtime and first view
//! take their time on the thread that would do this otherwise.

use std::ffi::c_void;

pub use ferroui_skia_core::read_system_fonts;

/// What is done with a device and its queue of commands (`id<MTLDevice>`, `id<MTLCommandQueue>`) by the thread that made them, both alive for
/// the time of the call.
pub type DeviceMade = Box<dyn FnOnce(*mut c_void, *mut c_void) + Send>;

/// Makes the Metal context of the first window. Asked for before the thread that makes the device is started: from then on the first window
/// waits for the context instead of making its own. `None` where it was asked for already, or where this build has no such context.
pub fn metal_context() -> Option<DeviceMade> {
    #[cfg(ferro_skia_has_graphite_metal)]
    {
        // Which of them draws with Metal is known when all of them are.
        crate::ensure_default_factories_registered();
        let context = crate::gpu::metal::MetalContextAhead::ask()?;
        // SAFETY: both are alive for the call, as the type says.
        Some(Box::new(move |device, queue| unsafe { context.make(device, queue) }))
    }
    #[cfg(not(ferro_skia_has_graphite_metal))]
    None
}
