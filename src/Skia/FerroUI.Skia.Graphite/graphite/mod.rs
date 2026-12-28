//! Core Skia Graphite context, prewarm context, pipeline precompilation, and pipelined frame
//! layers (`#2423`).

mod band_queue;
mod effect_entries;
mod graphite_gr_context;
mod graphite_prewarm;
#[cfg(feature = "language-binding")]
mod image_provider;
// The pipelines made ahead from records: available on all Graphite backends when built with
// FerroUI's patched `skia-bindings` shims, and on Apple targets even with upstream `skia-bindings`.
#[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
pub mod pipeline_record;
#[doc(hidden)]
pub mod pipeline_gate;
#[cfg(test)]
mod pipeline_gate_tests;
mod pipelined_layer;

pub use graphite_gr_context::{
    default_graphite_gpu_budget, register_async_read_pixels_hook, AsyncReadPixelsHook,
    AsyncReadPixelsResult, FrameTarget, GraphiteGrContext, SharedContext,
};
#[cfg(all(test, target_os = "macos", feature = "metal"))]
pub(crate) use graphite_gr_context::UPLOADED_IMAGE_SWEEP_INTERVAL;
pub use graphite_prewarm::GraphitePrewarmContext;
use graphite_prewarm::report_prewarm;
#[cfg(all(test, target_os = "macos", feature = "metal"))]
pub(crate) use pipelined_layer::{band_clips, band_count};
#[cfg(all(test, any(all(target_os = "macos", feature = "metal"), feature = "vulkan")))]
pub(crate) use pipelined_layer::BandInsert;
#[cfg(all(test, target_os = "macos", feature = "metal"))]
pub(crate) use pipelined_layer::LONG_RECORDING;
#[cfg(all(test, target_os = "macos", feature = "metal"))]
pub(crate) use graphite_gr_context::FRAME_IS_WAITED_FOR;
pub use pipelined_layer::{IPipelinedLayerTexture, LayerTexture, PipelinedLayerSurface};

#[cfg(all(target_vendor = "apple", feature = "metal"))]
pub(crate) use crate::metal::AutoReleasePool;

/// The most threads the pipeline compiles of the process use.
#[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
pub const PIPELINE_THREADS: i32 = 8;

/// How many threads compile pipelines: what `FERROUI_PIPELINE_THREADS` asks for (0 for none),
/// else one for each core, [`PIPELINE_THREADS`] at most.
#[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
pub fn pipeline_threads(asked: Option<&str>, cores: usize) -> i32 {
    match asked.and_then(|value| value.trim().parse::<i32>().ok()) {
        Some(asked) => asked.clamp(0, 64),
        None => (cores as i32).clamp(1, PIPELINE_THREADS),
    }
}

/// The thread pool Graphite contexts compile their pipelines on. The options of a context get it from the gate of
/// the context, whose jobs hold it (`ContextOptions::fExecutor`, [`pipeline_gate::Gate::executor`]).
/// Made once and kept: Skia asks that the executor outlive every context made with it.
/// Null when `FERROUI_PIPELINE_THREADS=0` asks for none.
#[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
pub fn pipeline_executor() -> *mut std::ffi::c_void {
    #[cfg(ferro_skia_graphite_shims)]
    unsafe extern "C" {
        fn C_SkExecutor_MakeMultiListFIFOThreadPool(
            num_work_lists: std::ffi::c_int,
            threads: std::ffi::c_int,
            allow_borrowing: bool,
        ) -> *mut std::ffi::c_void;
    }
    #[cfg(not(ferro_skia_graphite_shims))]
    unsafe extern "C" {
        fn ferroui_skia_pipeline_executor_new(threads: std::ffi::c_int) -> *mut std::ffi::c_void;
    }
    static EXECUTOR: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *EXECUTOR.get_or_init(|| {
        let asked = std::env::var("FERROUI_PIPELINE_THREADS").ok();
        let cores = std::thread::available_parallelism().map_or(2, |cores| cores.get());
        let threads = pipeline_threads(asked.as_deref(), cores);
        if threads == 0 {
            return 0;
        }
        // SAFETY: the shim returns a heap-allocated `SkExecutor` (two work lists, non-borrowing)
        // that lives for the duration of the process, or null.
        #[cfg(ferro_skia_graphite_shims)]
        let ptr = unsafe { C_SkExecutor_MakeMultiListFIFOThreadPool(2, threads, false) };
        #[cfg(not(ferro_skia_graphite_shims))]
        let ptr = unsafe { ferroui_skia_pipeline_executor_new(threads) };
        ptr as usize
    }) as *mut std::ffi::c_void
}

/// Where Metal pools the objects Skia autoreleases on a thread, other backends have nothing to
/// pool: the scope of a pool is empty.
#[cfg(not(all(target_vendor = "apple", feature = "metal")))]
#[derive(Default)]
pub(crate) struct AutoReleasePool;

#[cfg(not(all(target_vendor = "apple", feature = "metal")))]
impl AutoReleasePool {
    pub(crate) fn new() -> Self {
        Self
    }

    pub(crate) fn dispose(&self) {}
}
