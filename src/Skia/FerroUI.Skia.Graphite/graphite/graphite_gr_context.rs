use super::effect_entries::EffectEntries;
use super::pipeline_gate::{ContextGate, GatedContext, Gate};
use super::pipelined_layer::{BandParts, BandPool};
use super::GraphitePrewarmContext;
use ferroui_skia_core::gpu::{ISkiaGrContext, SkiaGpuBackend, SkiaPrewarm, Undisturbed};
use ferroui_skia_core::image_memory::{effective_inactive_caps, VtS3FifoPolicy};
use ferroui_rendering_contracts::logging::{LogArea, LogEventLevel, Logger};
use ferroui_rendering_contracts::rendering::composition::frames::{FrameError, FrameLease, GpuCompletion};
use skia_safe::gpu::graphite::{self, InsertRecordingInfo};
use skia_safe::gpu::Mipmapped;
use skia_safe::{
    images, AlphaType, BlendMode, ConditionallySend, Data, Image, ImageInfo, Paint,
    RuntimeEffect, SamplingOptions, Surface, SurfaceProps,
};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

/// How long after the flush of a frame a window takes the frame when it waits for the GPU to draw it.
pub(crate) const FRAME_IS_WAITED_FOR: Duration = Duration::from_micros(300);

/// Every how many flushes without an upload the uploaded images that nothing else holds are
/// dropped.
pub(crate) const UPLOADED_IMAGE_SWEEP_INTERVAL: u64 = 60;
/// Whether flush number `flush` drops the textures of the uploaded images nothing else holds,
/// when the last image was uploaded before flush number `last_upload_flush + 1`: with every
/// flush until UPLOADED_IMAGE_SWEEP_INTERVAL flushes after an upload, then every
/// UPLOADED_IMAGE_SWEEP_INTERVAL flushes.
pub(crate) fn uploaded_image_sweep_due(flush: u64, last_upload_flush: u64) -> bool {
    flush.saturating_sub(last_upload_flush) <= UPLOADED_IMAGE_SWEEP_INTERVAL
        || flush % UPLOADED_IMAGE_SWEEP_INTERVAL == 0
}

/// Every how many flushes Graphite is asked to free what it has not used for
/// DEFERRED_CLEANUP_AGE_MS (scratch textures, atlas pages): about two seconds at 60 frames a
/// second.
pub(crate) const DEFERRED_CLEANUP_INTERVAL: u64 = 120;
/// How long a resource has to be unused before the periodic cleanup frees it.
const DEFERRED_CLEANUP_AGE_MS: i64 = 1_500;

/// The flushes after an image was freed that ask Graphite for the memory: the GPU may still draw with
/// the image during the first of them.
const PURGE_FLUSHES: u8 = 4;
/// How many flushes without an upload end a run of images that replace each other (a video, an
/// animated bitmap, the pictures of a list that scrolls).
const UPLOADS_PAUSE: u64 = 4;
/// How long a resource stays while images replace each other, in milliseconds: long enough for the
/// next image of the size to take the texture and the upload buffer of one before it, also when only
/// the pictures of an animated bitmap, ten a second, make frames. What no image takes is freed.
const REPLACED_IMAGE_AGE_MS: i64 = 250;

/// How long, in milliseconds, a resource has to be unused to be freed by flush number `flush`, one of
/// those after an image was freed. No time when no image came for the one that went (a page that was
/// closed): its memory is given back at once. While images are uploaded, the one that went makes room
/// for the next, and to free everything then has every frame make the texture, the upload buffers and
/// all else again that the frame before it had.
pub(crate) fn purge_age_ms(flush: u64, last_upload_flush: u64) -> i64 {
    if flush.saturating_sub(last_upload_flush) < UPLOADS_PAUSE {
        REPLACED_IMAGE_AGE_MS
    } else {
        0
    }
}

/// The submit info of a flush: a frame boundary with the frame's id (`fMarkBoundary`,
/// `fFrameID`), so that Graphite knows where a frame ends. skia-safe has no setter, so the
/// native fields are set through `skia-bindings`, as for `fRequireOrderedRecordings`
/// (desktop-performance.md, section 9.17).
fn frame_submit_info(frame_id: u64) -> graphite::SubmitInfo {
    // `SubmitInfo` is a struct of the one native field: of the same size, the field is at offset 0.
    const _: () = assert!(
        std::mem::size_of::<graphite::SubmitInfo>()
            == std::mem::size_of::<skia_bindings::skgpu_graphite_SubmitInfo>()
    );
    let mut info = graphite::SubmitInfo::new();
    // SAFETY: by the assertion the value is the native structure; both fields are plain values.
    unsafe {
        let native = &mut *(&mut info as *mut graphite::SubmitInfo).cast::<skia_bindings::skgpu_graphite_SubmitInfo>();
        native.fMarkBoundary = skia_bindings::skgpu_graphite_MarkFrameBoundary::kYes;
        native.fFrameID = frame_id;
    }
    info
}

/// The budgeted bytes and the budget of the context and of the recorder (`currentBudgetedBytes`,
/// `maxBudgetedBytes`, which skia-safe does not have), for the memory diagnostics (#1909).
#[cfg(any(ferro_memory_diagnostics, all(test, target_os = "macos", feature = "metal")))]
fn budgets(context: &graphite::Context, recorder: &graphite::Recorder) -> [u64; 4] {
    // SAFETY: `RefHandle` is `repr(transparent)` over the pointer to the native object, which both
    // handles own and which is alive for the calls; the context is behind its lock and the
    // recorder is used on its thread. The calls only read the sizes of the caches.
    unsafe {
        let context = &**(context as *const graphite::Context).cast::<*const skia_bindings::skgpu_graphite_Context>();
        let recorder =
            &**(recorder as *const graphite::Recorder).cast::<*const skia_bindings::skgpu_graphite_Recorder>();
        [
            context.currentBudgetedBytes() as u64,
            context.maxBudgetedBytes() as u64,
            recorder.currentBudgetedBytes() as u64,
            recorder.maxBudgetedBytes() as u64,
        ]
    }
}

/// Pixel buffer returned by [`GraphiteGrContext::async_read_pixels`].
#[derive(Clone, Debug)]
pub struct AsyncReadPixelsResult {
    pub width: i32,
    pub height: i32,
    pub row_bytes: usize,
    pub pixels: Vec<u8>,
}

/// Callback type registered by `ferroui-skia-dawn` to drive non-yielding asynchronous GPU pixel
/// readback without coupling `ferroui-skia-graphite` to Dawn.
pub type AsyncReadPixelsHook = fn(
    &mut graphite::Context,
    &mut Surface,
    &ImageInfo,
    (i32, i32),
    Box<dyn FnOnce(Option<AsyncReadPixelsResult>)>,
);

static ASYNC_READ_PIXELS_HOOK: std::sync::RwLock<Option<AsyncReadPixelsHook>> =
    std::sync::RwLock::new(None);

/// Registers the backend hook used by [`GraphiteGrContext::async_read_pixels`].
#[doc(hidden)]
pub fn register_async_read_pixels_hook(hook: AsyncReadPixelsHook) {
    *ASYNC_READ_PIXELS_HOOK.write().unwrap_or_else(PoisonError::into_inner) = Some(hook);
}

/// Default GPU budget for Graphite contexts and recorders when the caller did not specify one.
pub fn default_graphite_gpu_budget(max_resource_bytes: Option<i64>) -> usize {
    const MIN_BUDGET: usize = 8 * 1024 * 1024;
    #[cfg(any(target_os = "ios", target_os = "android"))]
    const DEFAULT_BUDGET: usize = 64 * 1024 * 1024;
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    const DEFAULT_BUDGET: usize = ferroui_skia_core::DEFAULT_MAX_GPU_RESOURCE_SIZE_BYTES as usize;

    match max_resource_bytes {
        Some(bytes) if bytes > 0 => (bytes as usize).max(MIN_BUDGET),
        _ => DEFAULT_BUDGET,
    }
}

/// Estimates the GPU memory footprint of `image` (with optional +33% mipmap chain).
fn estimate_image_bytes(image: &Image, mipmapped: bool) -> usize {
    let info = image.image_info();
    let base = info
        .min_row_bytes()
        .saturating_mul(info.height().max(0) as usize);
    if mipmapped {
        base.saturating_add(base / 3)
    } else {
        base
    }
}

/// Asks the context and the recorder to free resources unused for at least `age_ms` milliseconds
/// (`performDeferredCleanup`, which skia-safe does not expose).
fn perform_deferred_cleanup_ms(context: &mut graphite::Context, recorder: &mut graphite::Recorder, age_ms: i64) {
    // A `std::chrono::milliseconds` is its count; a disengaged `std::optional` of the longest
    // purge time is all zeros (no limit).
    // SAFETY: the duration is an `i64` in a structure of that size (checked by `transmute`). A closure, because
    // the binding of the duration is not `Copy` with every standard library (libstdc++ on Linux).
    let age = || unsafe { std::mem::transmute::<i64, skia_bindings::std_chrono_milliseconds>(age_ms) };
    let no_limit = || skia_bindings::__BindgenOpaqueArray([0u64; 2]);
    // SAFETY: `RefHandle` is `repr(transparent)` over the pointer to the native object, which
    // both handles own and which is alive for the call; the context is behind its lock.
    unsafe {
        let context = *(context as *mut graphite::Context).cast::<*mut skia_bindings::skgpu_graphite_Context>();
        (*context).performDeferredCleanup(age(), no_limit());
        let recorder = *(recorder as *mut graphite::Recorder).cast::<*mut skia_bindings::skgpu_graphite_Recorder>();
        (*recorder).performDeferredCleanup(age(), no_limit());
    }
}

/// Asks the Graphite `Context` alone to free resources unused for at least `age_ms` ms.
/// Safe to invoke under `SharedContext::lock()` from a background idle reclaim helper.
#[cfg(not(target_os = "emscripten"))]
fn perform_context_deferred_cleanup_ms(context: &mut graphite::Context, age_ms: i64) {
    let age = || unsafe { std::mem::transmute::<i64, skia_bindings::std_chrono_milliseconds>(age_ms) };
    let no_limit = || skia_bindings::__BindgenOpaqueArray([0u64; 2]);
    // SAFETY: `RefHandle` is `repr(transparent)` over the owned native `Context` pointer.
    unsafe {
        let context = *(context as *mut graphite::Context).cast::<*mut skia_bindings::skgpu_graphite_Context>();
        (*context).performDeferredCleanup(age(), no_limit());
    }
}

fn perform_deferred_cleanup(context: &mut graphite::Context, recorder: &mut graphite::Recorder) {
    perform_deferred_cleanup_ms(context, recorder, DEFERRED_CLEANUP_AGE_MS);
}

/// Polls completed async GPU submissions so textures released by completed command buffers become
/// immediately purgeable in Graphite's resource cache.
fn check_async_work_completion(context: &mut graphite::Context) {
    // SAFETY: `RefHandle` is `repr(transparent)` over the owned native `Context` pointer.
    unsafe {
        let context = *(context as *mut graphite::Context).cast::<*mut skia_bindings::skgpu_graphite_Context>();
        (*context).checkAsyncWorkCompletion();
    }
}

/// Returns whether the Graphite context still has submitted GPU work that has not yet finished.
#[cfg(ferro_skia_graphite_shims)]
#[allow(dead_code)]
pub(super) fn has_unfinished_gpu_work(context: &graphite::Context) -> bool {
    unsafe extern "C" {
        fn C_Context_hasUnfinishedGpuWork(context: *const skia_bindings::skgpu_graphite_Context) -> bool;
    }
    // SAFETY: `RefHandle` is `repr(transparent)` over the owned native `Context` pointer.
    unsafe {
        let context = *(context as *const graphite::Context).cast::<*const skia_bindings::skgpu_graphite_Context>();
        C_Context_hasUnfinishedGpuWork(context)
    }
}

#[cfg(not(ferro_skia_graphite_shims))]
#[allow(dead_code)]
pub(super) fn has_unfinished_gpu_work(_context: &graphite::Context) -> bool {
    false
}

/// Schedules a debounced background poll (`checkAsyncWorkCompletion` + `performDeferredCleanup(0)`)
/// so freed Metal/Vulkan textures are reclaimed promptly even when the app goes completely idle
/// with zero subsequent frames.
#[cfg(not(target_os = "emscripten"))]
fn schedule_idle_context_cleanup(context: Weak<SharedContext>) {
    use std::sync::{Condvar, Mutex, OnceLock};
    static RECLAIMER: OnceLock<Arc<(Mutex<Option<Weak<SharedContext>>>, Condvar)>> = OnceLock::new();
    let state = RECLAIMER.get_or_init(|| {
        let pair = Arc::new((Mutex::new(None::<Weak<SharedContext>>), Condvar::new()));
        let worker = Arc::clone(&pair);
        let _ = std::thread::Builder::new()
            .name("ferroui-skia-reclaim".into())
            .spawn(move || {
                let (lock, cvar) = &*worker;
                loop {
                    let mut pending = {
                        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if let Some(ctx) = slot.take() {
                                break ctx;
                            }
                            slot = cvar.wait(slot).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    // Coalesce bursty flushes before polling once after the GPU finishes.
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    if let Some(newer) = lock.lock().unwrap_or_else(|e| e.into_inner()).take() {
                        pending = newer;
                    }
                    if let Some(shared) = pending.upgrade() {
                        if let Some(mut ctx) = shared.try_lock() {
                            if !ctx.is_device_lost() {
                                check_async_work_completion(&mut ctx);
                                perform_context_deferred_cleanup_ms(&mut ctx, 0);
                            }
                        }
                    }
                }
            });
        pair
    });
    let (lock, cvar) = &**state;
    {
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = Some(context);
    }
    cvar.notify_one();
}

#[cfg(target_os = "emscripten")]
fn schedule_idle_context_cleanup(_context: Weak<SharedContext>) {}

/// Updates the GPU cache budget on both the Graphite context and its main recorder.
fn set_graphite_budgets(context: &mut graphite::Context, recorder: &mut graphite::Recorder, bytes: usize) {
    // SAFETY: `RefHandle` is `repr(transparent)` over the owned native pointers.
    unsafe {
        let context = *(context as *mut graphite::Context).cast::<*mut skia_bindings::skgpu_graphite_Context>();
        (*context).setMaxBudgetedBytes(bytes);
        let recorder = *(recorder as *mut graphite::Recorder).cast::<*mut skia_bindings::skgpu_graphite_Recorder>();
        (*recorder).setMaxBudgetedBytes(bytes);
    }
}

/// Updates the GPU cache budget on a standalone Graphite recorder (main or band worker).
pub(super) fn set_recorder_budget(recorder: &mut graphite::Recorder, bytes: usize) {
    // SAFETY: `RefHandle` is `repr(transparent)` over the owned native `Recorder` pointer.
    unsafe {
        let recorder = *(recorder as *mut graphite::Recorder).cast::<*mut skia_bindings::skgpu_graphite_Recorder>();
        (*recorder).setMaxBudgetedBytes(bytes);
    }
}

/// Frees all unlocked GPU resources on both the Graphite context and its main recorder.
fn free_graphite_gpu_resources(context: &mut graphite::Context, recorder: &mut graphite::Recorder) {
    // SAFETY: `RefHandle` is `repr(transparent)` over the owned native pointers.
    unsafe {
        let context = *(context as *mut graphite::Context).cast::<*mut skia_bindings::skgpu_graphite_Context>();
        (*context).freeGpuResources();
        let recorder = *(recorder as *mut graphite::Recorder).cast::<*mut skia_bindings::skgpu_graphite_Recorder>();
        (*recorder).freeGpuResources();
    }
}

/// Frees all unlocked GPU resources on a standalone Graphite recorder.
pub(super) fn free_recorder_gpu_resources(recorder: &mut graphite::Recorder) {
    // SAFETY: `RefHandle` is `repr(transparent)` over the owned native `Recorder` pointer.
    unsafe {
        let recorder = *(recorder as *mut graphite::Recorder).cast::<*mut skia_bindings::skgpu_graphite_Recorder>();
        (*recorder).freeGpuResources();
    }
}

/// Runs `performDeferredCleanup` on a standalone `graphite::Recorder` (e.g. a pipelined band worker).
pub(super) fn perform_recorder_cleanup(recorder: &mut graphite::Recorder, age_ms: i64) {
    let age = || unsafe { std::mem::transmute::<i64, skia_bindings::std_chrono_milliseconds>(age_ms) };
    let no_limit = || skia_bindings::__BindgenOpaqueArray([0u64; 2]);
    // SAFETY: `RefHandle` is `repr(transparent)` over the owned native `Recorder` pointer.
    unsafe {
        let recorder = *(recorder as *mut graphite::Recorder).cast::<*mut skia_bindings::skgpu_graphite_Recorder>();
        (*recorder).performDeferredCleanup(age(), no_limit());
    }
}

/// Tracks liveness of the source image without pinning raw CPU pixel buffers for managed bitmaps.
enum UploadedImageSource {
    /// Zero-byte liveness token held by `ImmutableBitmap` / `WriteableBitmapImpl`.
    Token(Weak<()>),
    /// Fallback for raw `skia_safe::Image` callers (`SurfaceRenderTarget`, `ImageBrush`).
    RasterImage(Image),
    /// An image somebody else drew with the recorder (`image_provider.rs`). A bitmap is drawn as
    /// another image each time, with the id of its pixels: what was drawn a moment ago is in use too.
    #[cfg(feature = "language-binding")]
    Drawn(Image),
}

/// For how many flushes an image somebody else drew is in use after its last draw.
#[cfg(feature = "language-binding")]
const DRAWN_IMAGE_FLUSHES: u64 = 4;

impl UploadedImageSource {
    /// `unused_for`: how many flushes ended since the last draw.
    fn is_in_use(&self, unused_for: u64) -> bool {
        #[cfg(not(feature = "language-binding"))]
        let _ = unused_for;
        match self {
            Self::Token(weak) => weak.strong_count() > 0,
            #[cfg(feature = "language-binding")]
            Self::Drawn(image) => unused_for < DRAWN_IMAGE_FLUSHES || !image.can_send(),
            // A handle may move to another thread exactly when it is the only
            // reference to its object: that is the reference count test.
            Self::RasterImage(image) => !image.can_send(),
        }
    }
}

/// An image that was uploaded for drawing: its liveness handle and
/// its single texture on the recorder (upgraded in-place when mipmaps are needed).
struct UploadedImage {
    source: UploadedImageSource,
    /// The texture of the image (either non-mipmapped or mipmapped); `None` when upload failed.
    texture: Option<Image>,
    /// Whether `texture` already has mipmaps (can be sampled both with and without mipmaps).
    is_mipmapped: bool,
    /// True once mipmap generation failed so we do not retry every draw.
    mipmap_failed: bool,
    /// Estimated GPU memory footprint of `texture` in bytes.
    bytes: usize,
    /// The flush counter at which this entry was last drawn.
    last_used_flush: u64,
}

impl UploadedImage {
    /// Whether the image is still held by something other than this entry, at flush number `flush`.
    fn is_source_in_use(&self, flush: u64) -> bool {
        self.source.is_in_use(flush.saturating_sub(self.last_used_flush))
    }
}

/// The context behind a lock: the render thread and the threads of the
/// pipelined frame layers, which insert their own recordings
/// (`pipelined_layer.rs`), use it one at a time.
pub struct SharedContext {
    context: Mutex<graphite::Context>,
    // After the context, which waits for the jobs that hold it.
    gate: ContextGate,
}

// SAFETY: a Graphite context is not bound to the thread that made it; Skia
// asks only that one thread uses it at a time, which the lock gives. It is
// dropped on the render thread: the threads of the bands, the only other
// holders, are joined before the state lets go of its reference.
unsafe impl Send for SharedContext {}
// SAFETY: as above; every use goes through the lock.
unsafe impl Sync for SharedContext {}

impl SharedContext {
    /// Locks the underlying Graphite `Context`.
    pub fn lock(&self) -> MutexGuard<'_, graphite::Context> {
        self.context.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Who compiles pipelines of the context and who adds the effects they are made of: held before the lock.
    #[doc(hidden)]
    pub fn gate(&self) -> &'static Gate {
        self.gate.get()
    }

    pub(crate) fn try_lock(&self) -> Option<MutexGuard<'_, graphite::Context>> {
        match self.context.try_lock() {
            Ok(guard) => Some(guard),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        }
    }
}

/// The mutable halves of a Graphite GPU context. The uploaded images are
/// declared first so that they are released before the recorder they live
/// on, and the recorder before the context that created it. The threads
/// that play the frames of the pipelined layers come before all of them:
/// each owns a recorder of the context, and they are joined before the
/// context goes.
struct GraphiteState {
    /// The threads of the pipelined frame layers (`pipelined_layer.rs`);
    /// none until a layer pipelines its first frame.
    bands: BandPool,
    /// The textures of the raster images that were drawn, by the unique id
    /// of the image.
    uploaded_images: HashMap<u32, UploadedImage>,
    /// Total estimated GPU bytes currently held by `uploaded_images`.
    uploaded_image_bytes: usize,
    /// Scan-resistant VT-S3-FIFO eviction policy bounding inactive GPU image bytes strictly below
    /// GPUI's 64 MiB cap while protecting active-frame images.
    policy: VtS3FifoPolicy,
    /// Scratch buffer reused when collecting VT-S3-FIFO eviction victims.
    evict_scratch: Vec<u32>,
    /// Maximum GPU bytes `uploaded_images` and Graphite caches may retain.
    max_gpu_bytes: usize,
    /// Last seen global bitmap-retirement generation for instant eviction.
    last_retired_generation: u64,
    /// Scratch buffer reused when draining retired image unique IDs.
    retired_scratch: Vec<u32>,
    /// Remaining flushes to poll async completion and purge unlocked resources after evictions; it
    /// stands still while images replace each other ([`purge_age_ms`]).
    purge_countdown: u8,
    recorder: graphite::Recorder,
    context: Arc<SharedContext>,
    frame_completion: GpuCompletion,
    completion_handler: Option<Box<dyn Fn(GpuCompletion)>>,
    /// The flushes of the context so far: the id of the frame each one ends, and the clock of the
    /// periodic cleanup and sweep.
    flushes: u64,
    /// The value of `flushes` when an image was last uploaded.
    last_upload_flush: u64,
    /// A recording failed to insert. With ordered recordings (section 9.17) the context refuses
    /// every later recording of the recorder, so the context reports itself lost and is made
    /// again, as after a lost device.
    recording_failed: bool,
}

impl Drop for GraphiteState {
    fn drop(&mut self) {
        // This token covers only commands not yet snapped/submitted; submitted
        // tokens have moved to native completion callbacks in flush_state.
        self.frame_completion.complete();
        // The end of the context waits for its compiles.
        self.context.gate().let_go();
    }
}

/// A Graphite context and the recorder all drawing of the backend goes
/// through.
///
/// Graphite splits what Ganesh calls a context in two: a recorder that
/// surfaces are created from and that accumulates draw commands, and a
/// context that executes snapped recordings. [`flush`](ISkiaGrContext::flush)
/// snaps the recorder, inserts the recording and submits it.
///
/// A Graphite recorder draws only images that live on it: a raster image is
/// dropped from the drawing unless the client converts it, either with an
/// image provider in the recorder options or by making a texture image from
/// it. The context does what such a provider does:
/// [`drawable_image`](ISkiaGrContext::drawable_image) uploads a raster image
/// once and hands out the texture for as long as the image is alive. Only the
/// binding of another language, which draws what it likes on a lent canvas,
/// has a provider as well, which asks the context (`image_provider.rs`).
pub struct GraphiteGrContext {
    /// The effects the context has the code of. What new ones are drawn on goes before the context.
    effects: Rc<EffectEntries>,
    state: RefCell<Option<GraphiteState>>,
    frame_context_id: u64,
    /// How many raster images were uploaded (or tried).
    uploads: Cell<u64>,
    /// How many draws only this recorder draws as an ordinary layer would
    /// were made with the context
    /// ([`note_direct_only_draw`](ISkiaGrContext::note_direct_only_draw)):
    /// what a pipelined frame layer compares between and over its frames
    /// (`pipelined_layer.rs`).
    direct_only_draws: Cell<u64>,
    /// The frames that are drawn on surfaces of the context ([`ISkiaGrContext::open_frames`]).
    open_frames: Cell<usize>,
    /// A pipelined layer was drawn onto a canvas of the recorder since the
    /// last flush: that flush is the one the frame in the threads of the
    /// layer waits for.
    layer_blit: Cell<bool>,
    /// When the last flush ended: where the cost of a frame that a layer
    /// drew directly ends.
    last_flush_end: Cell<Option<Instant>>,
    /// The window took the frame of the last flush only when the GPU had drawn it ([`note_frame_taken`](Self::note_frame_taken)).
    waited_for_frame: Cell<bool>,
    /// The context draws with a Vulkan device (#1365): the images of its layers are not held by the
    /// GPU's work ([`retire`](Self::retire)), and its disposal waits for the GPU.
    vulkan: bool,
    /// The context draws with a Dawn / WebGPU device (#2416).
    dawn: bool,
    /// Whether this context permits blocking `submit_and_wait` / `SyncToCpu::kYes` calls.
    /// `true` on native Dawn (`TimedWaitAny`); `false` on non-yielding browser WebGPU.
    yielding: bool,
    /// What the layers let go of since the last flush and the GPU may still use: moved into
    /// `retired_in_flight` on the next flush and dropped non-blockingly once GPU work completes
    /// (Vulkan and Dawn).
    retired: RefCell<Vec<Box<dyn Any>>>,
    /// Retired Vulkan/Dawn layer images whose final GPU uses have already been submitted and are
    /// awaiting asynchronous GPU completion before being dropped.
    retired_in_flight: RefCell<Vec<Box<dyn Any>>>,
    /// The window surface the next flush leaves in a given state (Vulkan only).
    frame_target: RefCell<Option<FrameTarget>>,
    /// The flushes so far: a texture drawn since the last one is read by
    /// commands not submitted yet (the outputs of 3D scenes, `scene3d.rs`).
    flushes: Cell<u64>,
    /// What the recorder asks for the texture of an image somebody else draws.
    #[cfg(feature = "language-binding")]
    images: super::image_provider::Images,
}

impl Drop for GraphiteGrContext {
    fn drop(&mut self) {
        // A prewarm may hold the list of the effects longer than the context is there.
        self.effects.rest();
        #[cfg(ferro_memory_diagnostics)]
        ferroui_skia_core::memory_counters::remove_graphite(self.frame_context_id);
    }
}

/// The surface of a window frame and the state its texture is left in once the frame's recording
/// has run (`fTargetSurface` and `fTargetTextureState` of the insertion): on Vulkan the layout the
/// present path expects the image in, which Graphite's record of the layout keeps from then on.
pub struct FrameTarget {
    pub surface: Surface,
    pub state: skia_safe::gpu::MutableTextureState,
}

/// Names the target of an insertion and the state its texture is left in once the recording has
/// run (skia-safe sets neither; through `skia-bindings`, as for `fRequireOrderedRecordings`,
/// desktop-performance.md section 9.17). A recording without a deferred canvas draws where it drew:
/// the target only names the surface whose texture is transitioned.
fn set_target_state(info: &mut InsertRecordingInfo, target: &FrameTarget) {
    // The wrapper holds the pointer to the native structure and a marker of no size: of the size of a
    // pointer, the pointer is at offset 0. Surface and state handles are `repr(transparent)` over the
    // pointer to their native objects.
    const _: () = assert!(std::mem::size_of::<InsertRecordingInfo<'static>>() == std::mem::size_of::<*mut ()>());
    // SAFETY: by the assertion the first word of the wrapper is the native structure it owns; the surface and the
    // state outlive the insertion (the caller holds them), which reads them and takes references of its own.
    unsafe {
        let native =
            *(info as *mut InsertRecordingInfo).cast::<*mut skia_bindings::skgpu_graphite_InsertRecordingInfo>();
        (*native).fTargetSurface = *(&target.surface as *const Surface).cast::<*mut skia_bindings::SkSurface>();
        let state = *(&target.state as *const skia_safe::gpu::MutableTextureState)
            .cast::<*mut skia_bindings::skgpu_MutableTextureState>();
        (*native).fTargetTextureState = state as _;
    }
}

impl GraphiteGrContext {
    /// Wraps a Graphite context, creating its recorder with the default GPU budget.
    pub fn new(context: graphite::Context) -> Option<Self> {
        Self::new_with_budget(context, default_graphite_gpu_budget(None))
    }

    /// Wraps a Graphite context, creating its recorder configured with `max_gpu_bytes`.
    pub fn new_with_budget(context: impl Into<GatedContext>, max_gpu_bytes: usize) -> Option<Self> {
        let GatedContext { unseen, mut context, gate } = context.into();
        crate::graphite_metal_ownership::report_once();
        #[cfg(feature = "language-binding")]
        let images = super::image_provider::Images::default();
        #[cfg(feature = "language-binding")]
        let mut recorder = context.make_recorder(Some(&images.recorder_options()))?;
        #[cfg(not(feature = "language-binding"))]
        let mut recorder = context.make_recorder(None)?;
        set_graphite_budgets(&mut context, &mut recorder, max_gpu_bytes);
        let (small_cap, main_cap) = effective_inactive_caps(max_gpu_bytes);
        let context = Arc::new(SharedContext { context: Mutex::new(context), gate });
        Some(Self {
            effects: Rc::new(EffectEntries::of(&context, unseen)),
            state: RefCell::new(Some(GraphiteState {
                bands: BandPool::default(),
                uploaded_images: HashMap::new(),
                uploaded_image_bytes: 0,
                policy: VtS3FifoPolicy::new(small_cap, main_cap),
                evict_scratch: Vec::new(),
                max_gpu_bytes,
                last_retired_generation: ferroui_skia_core::gpu::retired_image_generation(),
                retired_scratch: Vec::new(),
                purge_countdown: 0,
                recorder,
                context,
                frame_completion: GpuCompletion::new(),
                completion_handler: None,
                flushes: 0,
                last_upload_flush: 0,
                recording_failed: false,
            })),
            frame_context_id: ferroui_skia_core::gpu::next_frame_context_id(),
            uploads: Cell::new(0),
            direct_only_draws: Cell::new(0),
            open_frames: Cell::new(0),
            layer_blit: Cell::new(false),
            last_flush_end: Cell::new(None),
            waited_for_frame: Cell::new(false),
            vulkan: false,
            dawn: false,
            yielding: true,
            retired: RefCell::new(Vec::new()),
            retired_in_flight: RefCell::new(Vec::new()),
            frame_target: RefCell::new(None),
            flushes: Cell::new(0),
            #[cfg(feature = "language-binding")]
            images,
        })
    }

    /// The context where it stays. From now on it answers for the images that others draw with its
    /// recorder (`image_provider.rs`).
    pub fn into_shared(self) -> Rc<Self> {
        let this = Rc::new(self);
        #[cfg(feature = "language-binding")]
        this.images.are_of(&this);
        this
    }

    /// What is drawn for an image somebody else draws with the recorder: its texture, or the image
    /// itself where it has none, which Skia leaves out. `None` while the context is in use: an image
    /// that is made of a picture is drawn while it is uploaded.
    #[cfg(feature = "language-binding")]
    pub(super) fn texture_of(&self, image: &Image, mipmapped: bool) -> Option<Image> {
        let mut state = self.state.try_borrow_mut().ok()?;
        Some(self.uploaded(state.as_mut()?, image, mipmapped, UploadedImageSource::Drawn))
    }

    /// Wraps a Graphite context of a Vulkan device (#1365).
    #[allow(dead_code)]
    pub fn on_vulkan(context: graphite::Context) -> Option<Self> {
        Self::on_vulkan_with_budget(context, default_graphite_gpu_budget(None))
    }

    /// Wraps a Graphite context of a Vulkan device (#1365) with an explicit GPU budget.
    pub fn on_vulkan_with_budget(context: impl Into<GatedContext>, max_gpu_bytes: usize) -> Option<Self> {
        let mut this = Self::new_with_budget(context, max_gpu_bytes)?;
        this.vulkan = true;
        if let Some(state) = this.state.get_mut().as_mut() {
            state.bands.forbid_shared_target();
        }
        Some(this)
    }

    /// Wraps a Graphite context of a Dawn / WebGPU device (#2416) with an explicit GPU budget and
    /// yielding mode (`true` on native Dawn with `TimedWaitAny`, `false` on non-yielding browser
    /// WebGPU where blocking `submit_and_wait` calls are forbidden).
    pub fn on_dawn_with_budget(
        context: impl Into<GatedContext>,
        max_gpu_bytes: usize,
        is_yielding: bool,
    ) -> Option<Self> {
        let mut this = Self::new_with_budget(context, max_gpu_bytes)?;
        this.dawn = true;
        this.yielding = is_yielding;
        if let Some(state) = this.state.get_mut().as_mut() {
            state.bands.forbid_shared_target();
        }
        Some(this)
    }

    /// Shared handle to the locked Graphite `Context` for offscreen GPU synchronization and
    /// readback hooks (`wait_for_shared_dawn_device` / `readback_shared_dawn_texture`).
    pub fn shared_context(&self) -> Option<Arc<SharedContext>> {
        self.state.borrow().as_ref().map(|state| state.context.clone())
    }

    /// Whether this Graphite context is backed by Dawn / WebGPU.
    pub fn is_dawn(&self) -> bool {
        self.dawn
    }

    /// Whether this Dawn Graphite context supports yielding waits (`submit_and_wait`).
    pub fn is_yielding(&self) -> bool {
        self.yielding
    }

    /// Whether any deferred layer resources are awaiting retirement on the next flush.
    pub fn has_pending_retired(&self) -> bool {
        !self.retired.borrow().is_empty()
    }

    /// Polls completed async GPU submissions on the underlying Graphite context without blocking.
    pub fn poll_async_work(&self) {
        let Ok(state) = self.state.try_borrow() else { return };
        let Some(state) = state.as_ref() else { return };
        if let Some(mut context) = state.context.try_lock() {
            if !context.is_device_lost() {
                check_async_work_completion(&mut context);
            }
        };
    }

    /// Whether the underlying Graphite context still has submitted GPU work in flight.
    pub fn has_unfinished_gpu_work(&self) -> bool {
        let Ok(state) = self.state.try_borrow() else {
            return false;
        };
        let Some(state) = state.as_ref() else {
            return false;
        };
        let result = if let Some(context) = state.context.try_lock() {
            if context.is_device_lost() {
                false
            } else {
                has_unfinished_gpu_work(&context)
            }
        } else {
            true
        };
        result
    }

    /// Enqueues a non-yielding asynchronous pixel readback (`C_Context_asyncReadPixels`) after
    /// flushing pending draws, then submits non-blocking work so the transfer executes on the GPU.
    ///
    /// Safe on both native Dawn and non-yielding Emscripten/WebGPU contexts. Callers pump
    /// [`poll_async_work`](Self::poll_async_work) and `IDawnPlatformGraphicsContext::tick` until
    /// `on_complete` fires.
    pub fn async_read_pixels(
        &self,
        surface: &mut Surface,
        info: &ImageInfo,
        src_origin: (i32, i32),
        on_complete: impl FnOnce(Option<AsyncReadPixelsResult>) + 'static,
    ) {
        let hook = *ASYNC_READ_PIXELS_HOOK.read().unwrap_or_else(PoisonError::into_inner);
        let Some(hook) = hook else {
            on_complete(None);
            return;
        };
        self.with_state(|state| {
            self.flush_now(state);
            let _compiling = state.context.gate().hold_to_compile();
            let mut context = state.context.lock();
            hook(&mut context, surface, info, src_origin, Box::new(on_complete));
            let _ = context.submit(None);
        });
    }

    /// Whether this context permits blocking `submit_and_wait` / `SyncToCpu::kYes` calls.
    fn allows_blocking_sync(&self) -> bool {
        if self.dawn && !self.yielding {
            return false;
        }
        true
    }

    /// Keeps what a layer let go of, which the GPU may still use (the image of a layer on Vulkan or
    /// native Dawn), until the next flush has submitted the last use and waited for the GPU.
    /// Dropped at once when the context has been disposed.
    pub(super) fn retire(&self, value: Box<dyn Any>) {
        if self.is_disposed() {
            return;
        }
        if self.vulkan || self.dawn {
            self.retired.borrow_mut().push(value);
        } else {
            drop(value);
        }
    }

    /// Flushes the recorder, leaving the texture of the window surface `target` in `state` once the
    /// recording has run (the end of a window frame on Vulkan).
    pub fn flush_to_target(&self, target: FrameTarget) {
        *self.frame_target.borrow_mut() = Some(target);
        self.flush();
        // A flush that found the context disposed leaves the target behind.
        self.frame_target.borrow_mut().take();
    }

    /// The count of the draws only this recorder draws as an ordinary layer
    /// would (see the field).
    pub(super) fn direct_only_draws(&self) -> u64 {
        self.direct_only_draws.get()
    }

    /// A pipelined layer was drawn onto a canvas of the recorder.
    pub(super) fn note_layer_blit(&self) {
        self.layer_blit.set(true);
    }

    /// When the last flush of the context ended; `None` before the first.
    pub(super) fn last_flush_end(&self) -> Option<Instant> {
        self.last_flush_end.get()
    }

    /// A window whose device waits for nothing but the GPU took the frame of the last flush.
    pub fn note_frame_taken(&self) {
        let is_late = self.last_flush_end.get().is_some_and(|end| end.elapsed() >= FRAME_IS_WAITED_FOR);
        self.waited_for_frame.set(is_late);
    }

    /// Whether the frames wait for the GPU: it is still at the work of one that was flushed, or the last one was waited for. A window
    /// that waits for the display finds the GPU done.
    pub(super) fn is_gpu_behind(&self) -> bool {
        if self.waited_for_frame.get() {
            return true;
        }
        let Ok(state) = self.state.try_borrow() else { return false };
        // With a thread at the context, that one is what is waited for.
        let Some(mut context) = state.as_ref().and_then(|state| state.context.try_lock()) else { return false };
        if context.is_device_lost() {
            return false;
        }
        check_async_work_completion(&mut context);
        has_unfinished_gpu_work(&context)
    }

    /// How many times the context was flushed: what is drawn with it after
    /// a flush is submitted by a later one.
    /// The number of flushes executed on this context.
    pub fn flush_count(&self) -> u64 {
        self.flushes.get()
    }

    /// Runs `f` with what pipelining a frame of a layer needs: the threads,
    /// the recorder and the context. `None` when the context has been
    /// disposed or is in use (a frame that ends inside another use of the
    /// context), which the layer answers by not using the threads.
    pub(super) fn with_band_parts<R>(&self, f: impl FnOnce(BandParts<'_>) -> R) -> Option<R> {
        let Ok(mut state) = self.state.try_borrow_mut() else {
            return None;
        };
        let state = state.as_mut()?;
        Some(f(BandParts {
            pool: &mut state.bands,
            recorder: &mut state.recorder,
            context: &state.context,
            recording_failed: &mut state.recording_failed,
        }))
    }

    /// How many effects the context has the code of.
    #[cfg(all(test, target_os = "macos", feature = "metal"))]
    pub(crate) fn known_effects(&self) -> usize {
        self.effects.count()
    }

    /// How many surfaces were made to draw new effects on, beside that of the context.
    #[cfg(all(test, target_os = "macos", feature = "metal"))]
    pub(crate) fn surfaces_for_effects(&self) -> usize {
        self.effects.unseen_made()
    }

    /// How many surfaces for new effects the contexts of this thread have.
    #[cfg(all(test, target_os = "macos", feature = "metal"))]
    pub(crate) fn living_surfaces_for_effects() -> usize {
        EffectEntries::unseen_living()
    }

    /// The gate of the context.
    #[cfg(all(test, target_os = "macos", feature = "metal"))]
    pub(crate) fn gate(&self) -> &'static Gate {
        self.with_state(|state| state.context.gate())
    }

    fn with_state<R>(&self, f: impl FnOnce(&mut GraphiteState) -> R) -> R {
        let mut state = self.state.borrow_mut();
        f(state
            .as_mut()
            .expect("the Graphite context has been disposed"))
    }

    /// Submits the band recordings the threads of the pipelined layers inserted since the last
    /// submit, without waiting for anything (the threads may still be inserting the rest of a
    /// frame; those go with the next submit). Called at the start of a frame that takes long to
    /// record, or while the GPU is behind, so that it draws the bands of the frame before meanwhile.
    /// Nothing happens when no band was inserted, or when the context is in use.
    pub(crate) fn submit_inserted_bands(&self) {
        let Ok(state) = self.state.try_borrow() else { return };
        let Some(state) = state.as_ref() else { return };
        if state.bands.take_unsubmitted() == 0 {
            return;
        }
        let _pool = super::AutoReleasePool::new();
        let _ = state.context.lock().submit(None);
    }

    /// The bytes in the caches of the context and of the recorder, each followed by its budget (for the
    /// Metal tests).
    #[cfg(all(test, target_os = "macos", feature = "metal"))]
    pub(crate) fn budgets_for_tests(&self) -> [u64; 4] {
        self.with_state(|state| budgets(&state.context.lock(), &state.recorder))
    }

    /// Chooses how the band threads, when they are made, insert (for the tests; #1363).
    #[cfg(all(test, any(all(target_os = "macos", feature = "metal"), feature = "vulkan")))]
    pub(crate) fn set_band_insert_for_tests(&self, mode: super::pipelined_layer::BandInsert) {
        if let Some(state) = self.state.borrow_mut().as_mut() {
            state.bands.set_insert_mode(mode);
        }
    }

    /// How many band recordings the threads inserted that no submit has taken (for the tests;
    /// reading it takes them; the Metal tests).
    #[cfg(all(test, target_os = "macos", feature = "metal"))]
    pub(crate) fn take_unsubmitted_band_inserts(&self) -> usize {
        self.state.borrow().as_ref().map_or(0, |state| state.bands.take_unsubmitted())
    }

    /// Runs `f` with the recorder, for creating surfaces that wrap platform
    /// textures.
    pub fn with_recorder<R>(&self, f: impl FnOnce(&mut graphite::Recorder) -> R) -> R {
        self.with_state(|state| f(&mut state.recorder))
    }

    /// Installs native asynchronous completion on this context's actual queue.
    #[cfg_attr(not(any(all(target_vendor = "apple", feature = "metal"), feature = "vulkan")), allow(dead_code))]
    pub(crate) fn set_frame_completion_handler(&self, handler: Box<dyn Fn(GpuCompletion)>) {
        self.with_state(|state| state.completion_handler = Some(handler));
    }

    /// Releases the recorder and the context.
    pub fn dispose(&self) {
        // The outputs of 3D scenes drawn with the context go before it.
        #[cfg(feature = "media3d")]
        ferroui_skia_core::scene3d::release_context(self.frame_context_id);
        let mut state = self.state.borrow_mut();
        if let Some(state) = state.as_mut() {
            if self.allows_blocking_sync() {
                self.flush_now(state);
            }
            if self.vulkan {
                // The disposal of the GPU waits for it: no image of FerroUI that Graphite drew on (a layer's, a
                // window's) is destroyed while the GPU uses it.
                let _ = state.context.lock().submit_and_wait();
            }
            if self.dawn {
                if self.yielding {
                    let _ = state.context.lock().submit_and_wait();
                } else {
                    // On non-yielding Dawn (`fNeverYieldToWebGPU`), never submit a spurious empty
                    // frame during disposal (that would create new unfinished GPU work right
                    // before destroying `QueueManager`). Only drain any already-submitted work.
                    let mut context = state.context.lock();
                    check_async_work_completion(&mut context);
                    perform_deferred_cleanup_ms(&mut context, &mut state.recorder, 0);
                }
            }
        }
        self.effects.rest();
        *state = None;
        drop(state);
        #[cfg(ferro_memory_diagnostics)]
        ferroui_skia_core::memory_counters::remove_graphite(self.frame_context_id);
        self.retired.borrow_mut().clear();
        self.retired_in_flight.borrow_mut().clear();
    }

    /// Whether the context has been disposed.
    pub fn is_disposed(&self) -> bool {
        self.state.borrow().is_none()
    }

    /// Flushes the recorder and notes when the flush ended; on Vulkan with the frame target, and
    /// on Vulkan / Dawn with retired layer images reclaimed asynchronously once the GPU finishes
    /// earlier work (never blocking ordinary frames or non-yielding WebGPU contexts; only draining
    /// on yielding backends if > 8 retired images pile up during an extreme resize burst).
    fn flush_now(&self, state: &mut GraphiteState) {
        // It waits for the threads of the bands, which compile; the client of a lease may ask for a flush.
        let _others = state.context.gate().let_others();
        // First reclaim previously-submitted retired images if prior GPU work has completed.
        if !self.retired_in_flight.borrow().is_empty() {
            let mut ctx = state.context.lock();
            check_async_work_completion(&mut ctx);
            #[cfg(ferro_skia_graphite_shims)]
            let done = !has_unfinished_gpu_work(&ctx);
            #[cfg(not(ferro_skia_graphite_shims))]
            let done = false;
            drop(ctx);
            if done {
                self.retired_in_flight.borrow_mut().clear();
            }
        }
        let retiring = std::mem::take(&mut *self.retired.borrow_mut());
        let target = self.frame_target.borrow_mut().take();
        Self::flush_state(state, self.layer_blit.take(), target.as_ref());
        #[cfg(ferro_memory_diagnostics)]
        Self::report_memory(self.frame_context_id, state);
        self.flushes.set(self.flushes.get().wrapping_add(1));
        if !retiring.is_empty() {
            let mut in_flight = self.retired_in_flight.borrow_mut();
            in_flight.extend(retiring);
            if self.allows_blocking_sync() {
                #[cfg(ferro_skia_graphite_shims)]
                let must_drain = in_flight.len() > 8;
                #[cfg(not(ferro_skia_graphite_shims))]
                let must_drain = true;
                if must_drain {
                    let _ = state.context.lock().submit_and_wait();
                    in_flight.clear();
                }
            } else {
                let mut context = state.context.lock();
                check_async_work_completion(&mut context);
            }
        }
        drop(target);
        self.waited_for_frame.set(false);
        self.last_flush_end.set(Some(Instant::now()));
    }

    #[cfg(ferro_memory_diagnostics)]
    #[cold]
    #[inline(never)]
    fn report_memory(context_id: u64, state: &GraphiteState) {
        let context = state.context.lock();
        let [context_bytes, context_budget, recorder_bytes, recorder_budget] = budgets(&context, &state.recorder);
        ferroui_skia_core::memory_counters::report_graphite(
            context_id,
            [
                state.uploaded_images.len() as u64,
                state.uploaded_image_bytes as u64,
                context_bytes,
                context_budget,
                recorder_bytes,
                recorder_budget,
            ],
        );
    }

    /// `blitted`: a pipelined layer was drawn onto a canvas of the recorder
    /// since the last flush.
    /// `target`: the window surface whose texture the recording leaves in a given state.
    fn flush_state(state: &mut GraphiteState, blitted: bool, target: Option<&FrameTarget>) {
        // The recordings the threads of the pipelined layers were told to
        // insert come before the recording of this recorder, all of them:
        // what it draws may be the texture they are drawing on, or what a
        // frame they are playing sampled, drawn anew. Nothing is waited for
        // when no frame is in the threads.
        state.bands.wait_for_released();
        state.flushes += 1;
        let flush = state.flushes;
        // Every flush ends a frame of the window (or a read-back): Graphite is told where, with the frame's id.
        let submit_info = frame_submit_info(flush);
        let completion = std::mem::take(&mut state.frame_completion);
        let recording = {
            ferroui_rendering_contracts::start_time!(Commands);
            state.context.gate().compiling(|| state.recorder.snap())
        };
        ferroui_rendering_contracts::start_time!(Submit);
        if let Some(mut recording) = recording {
            let mut info = InsertRecordingInfo::new(&mut recording);
            if let Some(target) = target {
                set_target_state(&mut info, target);
            }
            let (inserted, submitted) = {
                let compiling = state.context.gate().hold_to_compile();
                let mut context = state.context.lock();
                let inserted = context.insert_recording(&info) == graphite::InsertStatus::Success;
                drop(compiling);
                // The submit takes the band recordings inserted before it too.
                state.bands.take_unsubmitted();
                let submitted = context.submit(Some(&submit_info));
                if flush % DEFERRED_CLEANUP_INTERVAL == 0 {
                    perform_deferred_cleanup(&mut context, &mut state.recorder);
                }
                (inserted, submitted)
            };
            state.recording_failed |= !inserted;
            if inserted && submitted {
                if completion.retained_frames() == 0 {
                    completion.complete();
                } else if let Some(handler) = &state.completion_handler {
                    handler(completion);
                } else {
                    completion.mark_indeterminate();
                }
            } else {
                // Submission failure cannot establish whether commands ran.
                completion.mark_indeterminate();
            }
        } else {
            // Preserve the context's ordinary empty-flush processing too.
            let mut context = state.context.lock();
            state.bands.take_unsubmitted();
            let _ = context.submit(Some(&submit_info));
            if flush % DEFERRED_CLEANUP_INTERVAL == 0 {
                perform_deferred_cleanup(&mut context, &mut state.recorder);
            }
            drop(context);
            // A fully clipped draw can retain a lease without recording a GPU
            // read. No recording means no read was submitted, so no fence is
            // required and an empty-submit result must not quarantine storage.
            completion.complete();
        }

        if blitted {
            // The draw of the layer is in the context: the threads may
            // insert the frame they played after it.
            state.bands.release(&mut state.recorder, &state.context, &mut state.recording_failed);
        }

        // Reclaim disposed images deterministically on every flush, then enforce scan-resistant
        // VT-S3-FIFO inactive caps (`<= 32/16/12 MiB`) plus the hard GPU byte cap while keeping
        // entries drawn in the current flush protected.
        let mut freed_bytes = Self::reclaim_retired_and_unused_images(state, flush);
        freed_bytes = freed_bytes.saturating_add(Self::evict_policy_victims(state, flush, Some(flush)));
        freed_bytes = freed_bytes.saturating_add(Self::evict_uploaded_images_over_budget(state, Some(flush)));
        if freed_bytes > 0 {
            // Keep polling async GPU completion for the next few flushes AND schedule an idle
            // background cleanup poll so Metal/Vulkan textures freed by the just-submitted command
            // buffer are purged even if zero subsequent frames arrive.
            state.purge_countdown = PURGE_FLUSHES;
            schedule_idle_context_cleanup(Arc::downgrade(&state.context));
        }
        if state.purge_countdown > 0 {
            let age = purge_age_ms(flush, state.last_upload_flush);
            if age == 0 {
                state.purge_countdown -= 1;
            }
            let mut context = state.context.lock();
            check_async_work_completion(&mut context);
            perform_deferred_cleanup_ms(&mut context, &mut state.recorder, age);
        }
    }

    /// Removes entries whose owning bitmap was disposed/dropped (via the global retirement log or
    /// the periodic liveness sweep) and returns the total GPU bytes evicted.
    fn reclaim_retired_and_unused_images(state: &mut GraphiteState, flush: u64) -> usize {
        let mut freed = 0usize;
        state.retired_scratch.clear();
        let overflowed =
            ferroui_skia_core::gpu::collect_retired_image_ids(&mut state.last_retired_generation, &mut state.retired_scratch);
        if overflowed || uploaded_image_sweep_due(flush, state.last_upload_flush) {
            state.uploaded_images.retain(|&id, uploaded| {
                if uploaded.is_source_in_use(flush) {
                    true
                } else {
                    freed = freed.saturating_add(uploaded.bytes);
                    state.uploaded_image_bytes = state.uploaded_image_bytes.saturating_sub(uploaded.bytes);
                    state.policy.remove(id);
                    false
                }
            });
        } else if !state.retired_scratch.is_empty() {
            for id in state.retired_scratch.drain(..) {
                let should_remove = state
                    .uploaded_images
                    .get(&id)
                    .is_some_and(|uploaded| !uploaded.is_source_in_use(flush));
                if should_remove {
                    if let Some(removed) = state.uploaded_images.remove(&id) {
                        freed = freed.saturating_add(removed.bytes);
                        state.uploaded_image_bytes = state.uploaded_image_bytes.saturating_sub(removed.bytes);
                        state.policy.remove(id);
                    }
                }
            }
        }
        freed
    }

    /// Runs the VT-S3-FIFO inactive-budget & idle-age eviction pass and removes collected victims.
    fn evict_policy_victims(state: &mut GraphiteState, flush: u64, protect_flush: Option<u64>) -> usize {
        state.evict_scratch.clear();
        state
            .policy
            .end_flush_and_collect_evictions(flush, protect_flush, &mut state.evict_scratch);
        let mut freed = 0usize;
        for id in state.evict_scratch.drain(..) {
            if let Some(removed) = state.uploaded_images.remove(&id) {
                freed = freed.saturating_add(removed.bytes);
                state.uploaded_image_bytes = state.uploaded_image_bytes.saturating_sub(removed.bytes);
            }
        }
        freed
    }

    /// Evicts least-recently-used uploaded images until `uploaded_image_bytes <= max_gpu_bytes`.
    /// Entries drawn in `protect_flush` (the in-flight frame) are kept intact.
    fn evict_uploaded_images_over_budget(state: &mut GraphiteState, protect_flush: Option<u64>) -> usize {
        if state.uploaded_image_bytes <= state.max_gpu_bytes {
            return 0;
        }
        let mut candidates: Vec<(u64, u32, usize)> = state
            .uploaded_images
            .iter()
            .filter(|(_, entry)| protect_flush.is_none_or(|f| entry.last_used_flush < f))
            .map(|(&id, entry)| (entry.last_used_flush, id, entry.bytes))
            .collect();
        candidates.sort_unstable_by_key(|&(last_used, _, _)| last_used);
        let mut freed = 0usize;
        for (_, id, _) in candidates {
            if state.uploaded_image_bytes <= state.max_gpu_bytes {
                break;
            }
            if let Some(removed) = state.uploaded_images.remove(&id) {
                freed = freed.saturating_add(removed.bytes);
                state.uploaded_image_bytes = state.uploaded_image_bytes.saturating_sub(removed.bytes);
                state.policy.remove(id);
            }
        }
        freed
    }

    /// Makes a copy of a texture image that has mipmaps.
    ///
    /// The Skia binding in use uploads an image without mipmaps only. A
    /// copy of a surface can be asked for with mipmaps, so the texture is
    /// drawn onto a surface of its size and the copy of that is taken.
    fn make_mipmapped_texture(recorder: &mut graphite::Recorder, texture: &Image) -> Option<Image> {
        let mut surface = graphite::surfaces::render_target(
            recorder,
            texture.image_info(),
            Mipmapped::No,
            None,
            None,
        )?;
        let mut paint = Paint::default();
        paint.set_blend_mode(BlendMode::Src);
        surface.canvas().draw_image_with_sampling_options(
            texture,
            (0.0, 0.0),
            SamplingOptions::default(),
            Some(&paint),
        );
        graphite::surfaces::as_image_copy(&surface, None, Mipmapped::Yes)
    }

    /// The texture of a raster image, uploaded with its first draw; the image itself where that
    /// fails. `source` says how long the image is in use.
    fn uploaded(
        &self,
        state: &mut GraphiteState,
        image: &Image,
        mipmapped: bool,
        source: fn(Image) -> UploadedImageSource,
    ) -> Image {
        let current_flush = state.flushes.wrapping_add(1);
        let id = image.unique_id();

        if !state.uploaded_images.contains_key(&id) {
            self.uploads.set(self.uploads.get() + 1);
            state.last_upload_flush = current_flush;
            let texture = graphite::images::texture_from_image(&mut state.recorder, image);
            if texture.is_none() {
                Self::log_upload_failure(
                    image,
                    "Unable to upload a {Width}x{Height} image to the GPU; it is not drawn.",
                );
            }
            let bytes = if texture.is_some() {
                estimate_image_bytes(image, false)
            } else {
                0
            };
            state.uploaded_image_bytes = state.uploaded_image_bytes.saturating_add(bytes);
            state.uploaded_images.insert(
                id,
                UploadedImage {
                    source: source(image.clone()),
                    texture,
                    is_mipmapped: false,
                    mipmap_failed: false,
                    bytes,
                    last_used_flush: current_flush,
                },
            );
        }

        let (result, entry_bytes) = {
            let uploaded = state.uploaded_images.get_mut(&id).expect("uploaded entry present");
            uploaded.last_used_flush = current_flush;

            let Some(base_texture) = uploaded.texture.as_ref() else {
                return image.clone();
            };
            if mipmapped && !uploaded.is_mipmapped && !uploaded.mipmap_failed {
                if let Some(mip_tex) = Self::make_mipmapped_texture(&mut state.recorder, base_texture) {
                    let old_bytes = uploaded.bytes;
                    let new_bytes = estimate_image_bytes(image, true);
                    // Replace the un-mipmapped texture in-place so steady-state VRAM is 1.33x
                    // instead of holding both base + mipmapped copies (2.33x).
                    uploaded.texture = Some(mip_tex);
                    uploaded.is_mipmapped = true;
                    uploaded.bytes = new_bytes;
                    state.uploaded_image_bytes = state
                        .uploaded_image_bytes
                        .saturating_sub(old_bytes)
                        .saturating_add(new_bytes);
                } else {
                    uploaded.mipmap_failed = true;
                    Self::log_upload_failure(
                        image,
                        "Unable to make the mipmaps of a {Width}x{Height} image on the GPU; it is drawn without them.",
                    );
                }
            }
            (uploaded.texture.as_ref().unwrap_or(image).clone(), uploaded.bytes)
        };

        state.policy.touch_active(id, entry_bytes, current_flush);
        if state.uploaded_image_bytes > state.max_gpu_bytes {
            let freed = Self::evict_uploaded_images_over_budget(state, Some(current_flush));
            if freed > 0 {
                state.purge_countdown = PURGE_FLUSHES;
            }
        }

        result
    }

    fn log_upload_failure(image: &Image, message_template: &str) {
        if let Some(logger) = Logger::try_get(LogEventLevel::Error, LogArea::VISUAL) {
            logger.log_with_values(None, message_template, &[&image.width(), &image.height()]);
        }
    }

    /// The number of raster images the context keeps an upload for.
    pub fn uploaded_image_count(&self) -> usize {
        self.state
            .borrow()
            .as_ref()
            .map_or(0, |state| state.uploaded_images.len())
    }

    /// Total estimated GPU bytes currently retained in `uploaded_images` (for tests).
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn uploaded_image_bytes(&self) -> usize {
        self.state
            .borrow()
            .as_ref()
            .map_or(0, |state| state.uploaded_image_bytes)
    }

    /// How many raster images the context uploaded (or tried to) since it
    /// was created: constant over frames that draw only images it holds the
    /// texture of.
    pub fn upload_count(&self) -> u64 {
        self.uploads.get()
    }

    /// Resolves a Graphite GPU texture for `(cache_id, token)` without invoking `materialize` on a
    /// cache hit, and stores only a `Weak<()>` liveness token so zero CPU pixel bytes are pinned.
    pub(crate) fn drawable_image_with_token(
        &self,
        cache_id: u32,
        token: &Arc<()>,
        mipmapped: bool,
        materialize: impl FnOnce() -> Image,
    ) -> (Image, bool) {
        let mut state_guard = self.state.borrow_mut();
        let Some(state) = state_guard.as_mut() else {
            drop(state_guard);
            return (materialize(), false);
        };
        let current_flush = state.flushes.wrapping_add(1);

        // Fast GPU-resident hit path: never invoke `materialize` (avoids re-decoding cold storage).
        let hit_live = state
            .uploaded_images
            .get(&cache_id)
            .is_some_and(|u| u.is_source_in_use(current_flush) && u.texture.is_some());
        if hit_live {
            let result = {
                let uploaded = state.uploaded_images.get_mut(&cache_id).expect("entry present");
                uploaded.last_used_flush = current_flush;
                if mipmapped && !uploaded.is_mipmapped && !uploaded.mipmap_failed {
                    let base = uploaded.texture.as_ref().expect("texture present");
                    if let Some(mip_tex) = Self::make_mipmapped_texture(&mut state.recorder, base) {
                        let old_bytes = uploaded.bytes;
                        let new_bytes = estimate_image_bytes(&mip_tex, true);
                        uploaded.texture = Some(mip_tex);
                        uploaded.is_mipmapped = true;
                        uploaded.bytes = new_bytes;
                        state.uploaded_image_bytes = state
                            .uploaded_image_bytes
                            .saturating_sub(old_bytes)
                            .saturating_add(new_bytes);
                    } else {
                        uploaded.mipmap_failed = true;
                    }
                }
                let bytes = uploaded.bytes;
                let tex = uploaded.texture.as_ref().expect("texture present").clone();
                (tex, bytes)
            };
            state.policy.touch_active(cache_id, result.1, current_flush);
            return (result.0, false);
        }

        // Release stale dead entry if same ID somehow lingered before flush.
        if let Some(stale) = state.uploaded_images.remove(&cache_id) {
            state.uploaded_image_bytes = state.uploaded_image_bytes.saturating_sub(stale.bytes);
            state.policy.remove(cache_id);
        }

        // Cache miss: release RefCell borrow while materializing (in case user callback re-enters),
        // then upload to Graphite.
        drop(state_guard);
        let image = materialize();
        if image.is_texture_backed() {
            return (image, false);
        }

        let mut state_guard = self.state.borrow_mut();
        let Some(state) = state_guard.as_mut() else {
            return (image, false);
        };
        let current_flush = state.flushes.wrapping_add(1);
        self.uploads.set(self.uploads.get() + 1);
        state.last_upload_flush = current_flush;

        let base_texture = graphite::images::texture_from_image(&mut state.recorder, &image);
        if base_texture.is_none() {
            Self::log_upload_failure(
                &image,
                "Unable to upload a {Width}x{Height} image to the GPU; it is not drawn.",
            );
            state.uploaded_images.insert(
                cache_id,
                UploadedImage {
                    source: UploadedImageSource::Token(Arc::downgrade(token)),
                    texture: None,
                    is_mipmapped: false,
                    mipmap_failed: false,
                    bytes: 0,
                    last_used_flush: current_flush,
                },
            );
            return (image, false);
        }

        let mut final_tex = base_texture.expect("checked Some");
        let mut is_mipmapped = false;
        let mut mipmap_failed = false;
        if mipmapped {
            if let Some(mip_tex) = Self::make_mipmapped_texture(&mut state.recorder, &final_tex) {
                // Immediately drop non-mipmapped base so only the 1.33x mipmapped texture lives.
                final_tex = mip_tex;
                is_mipmapped = true;
            } else {
                mipmap_failed = true;
                Self::log_upload_failure(
                    &image,
                    "Unable to make the mipmaps of a {Width}x{Height} image on the GPU; it is drawn without them.",
                );
            }
        }
        let bytes = estimate_image_bytes(&image, is_mipmapped);
        state.uploaded_image_bytes = state.uploaded_image_bytes.saturating_add(bytes);
        state.uploaded_images.insert(
            cache_id,
            UploadedImage {
                source: UploadedImageSource::Token(Arc::downgrade(token)),
                texture: Some(final_tex.clone()),
                is_mipmapped,
                mipmap_failed,
                bytes,
                last_used_flush: current_flush,
            },
        );
        state.policy.touch_active(cache_id, bytes, current_flush);

        if state.uploaded_image_bytes > state.max_gpu_bytes {
            let freed = Self::evict_uploaded_images_over_budget(state, Some(current_flush));
            if freed > 0 {
                state.purge_countdown = PURGE_FLUSHES;
            }
        }
        (final_tex, true)
    }
}

impl ISkiaGrContext for GraphiteGrContext {
    fn frame_context_id(&self) -> Option<u64> {
        Some(self.frame_context_id)
    }
    fn retain_frame(&self, frame: FrameLease) -> Result<(), FrameError> {
        let mut state = self.state.borrow_mut();
        let state = state.as_mut().ok_or(FrameError::StaleGeneration)?;
        if state.completion_handler.is_none() {
            return Err(FrameError::MissingSynchronization);
        }
        // The storage is held until the commands of the next flush of this
        // recorder have run: the draw that reads it belongs to that flush.
        self.direct_only_draws.set(self.direct_only_draws.get().wrapping_add(1));
        state.frame_completion.retain(frame)
    }

    fn backend(&self) -> SkiaGpuBackend {
        SkiaGpuBackend::Graphite
    }

    fn drawable_image_with_token(
        &self,
        cache_id: u32,
        token: &Arc<()>,
        mipmapped: bool,
        materialize: &mut dyn FnMut() -> Image,
    ) -> (Image, bool) {
        GraphiteGrContext::drawable_image_with_token(self, cache_id, token, mipmapped, materialize)
    }

    fn create_surface(
        &self,
        image_info: &ImageInfo,
        surface_props: &SurfaceProps,
    ) -> Option<Surface> {
        self.with_state(|state| {
            graphite::surfaces::render_target(
                &mut state.recorder,
                image_info,
                Mipmapped::No,
                Some(surface_props),
                None,
            )
        })
    }

    fn image_of_surface(&self, surface: &mut Surface) -> Image {
        // A snapshot is a copy of the whole texture, in every frame.
        graphite::surfaces::as_image(surface).unwrap_or_else(|| surface.image_snapshot())
    }

    fn max_render_target_size(&self) -> Option<i32> {
        // Graphite does not report its texture size limit.
        None
    }

    fn flush(&self) {
        let mut state = self.state.borrow_mut();
        if let Some(state) = state.as_mut() {
            self.flush_now(state);
        }
    }

    fn open_frames(&self) -> Option<&Cell<usize>> {
        Some(&self.open_frames)
    }

    #[inline]
    fn effect_comes(&self, effect: &RuntimeEffect) {
        self.effects.comes(effect);
    }

    fn undisturbed(&self, waits: bool) -> Option<Undisturbed> {
        self.effects.undisturbed(waits)
    }

    fn note_direct_only_draw(&self) {
        self.direct_only_draws.set(self.direct_only_draws.get().wrapping_add(1));
    }

    fn reset_context(&self) {
        // Graphite keeps no shadow copy of the graphics API state.
    }

    fn set_resource_cache_limit(&self, max_resource_bytes: i64) {
        let budget = default_graphite_gpu_budget(Some(max_resource_bytes));
        let mut state = self.state.borrow_mut();
        let Some(state) = state.as_mut() else { return };
        state.max_gpu_bytes = budget;
        let (small_cap, main_cap) = effective_inactive_caps(budget);
        state.policy.set_caps(small_cap, main_cap);
        let flush = state.flushes;
        let mut freed = Self::evict_policy_victims(state, flush, None);
        freed = freed.saturating_add(Self::evict_uploaded_images_over_budget(state, None));
        let mut context = state.context.lock();
        set_graphite_budgets(&mut context, &mut state.recorder, budget);
        if freed > 0 {
            check_async_work_completion(&mut context);
            perform_deferred_cleanup_ms(&mut context, &mut state.recorder, 0);
            state.purge_countdown = PURGE_FLUSHES;
        }
    }

    fn snapshot_to_raster(&self, surface: &mut Surface) -> Option<Image> {
        if !self.allows_blocking_sync() {
            return None;
        }
        self.with_state(|state| {
            // The readback does not see work that is still on the recorder.
            self.flush_now(state);

            let info = surface.image_info().with_alpha_type(AlphaType::Premul);
            let row_bytes = info.min_row_bytes();
            let mut pixels = vec![0u8; row_bytes * info.height().max(0) as usize];

            let _compiling = state.context.gate().hold_to_compile();
            if !state
                .context
                .lock()
                .read_pixels(surface, &info, &mut pixels, row_bytes, (0, 0))
            {
                return None;
            }

            images::raster_from_data(&info, Data::new_copy(&pixels), row_bytes)
        })
    }

    fn drawable_image(&self, image: &Image, mipmapped: bool) -> Image {
        if image.is_texture_backed() {
            return image.clone();
        }

        match self.state.borrow_mut().as_mut() {
            Some(state) => self.uploaded(state, image, mipmapped, UploadedImageSource::RasterImage),
            None => image.clone(),
        }
    }

    fn is_lost(&self) -> bool {
        self.state
            .borrow()
            .as_ref()
            .is_some_and(|state| {
                // A thread of a pipelined layer that inserts holds the
                // context for a moment; the answer then waits for the next
                // ask.
                state.context.try_lock().is_some_and(|context| context.is_device_lost()) || state.recording_failed
            })
    }

    /// A recorder of its own, made by the context, whose pipelines compile
    /// on a thread of its own (`graphite_prewarm.rs`).
    fn begin_prewarm(&self) -> Option<SkiaPrewarm> {
        let (recorder, gate) = {
            let mut state = self.state.borrow_mut();
            let state = state.as_mut()?;
            let mut context = state.context.lock();
            if context.is_device_lost() {
                return None;
            }
            (context.make_recorder(None)?, state.context.gate())
        };
        let prewarm = Rc::new(GraphitePrewarmContext::new(recorder, self.effects.clone(), gate));
        let finishing = prewarm.clone();
        Some(SkiaPrewarm {
            gr_context: prewarm,
            finish: Box::new(move || {
                // The thread runs on by itself.
                let _ = finishing.finish();
            }),
        })
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn trim_memory(&self, level: ferroui_rendering_contracts::platform::MemoryTrimLevel) {
        use ferroui_rendering_contracts::platform::MemoryTrimLevel;
        self.effects.rest();
        let mut state = self.state.borrow_mut();
        let Some(state) = state.as_mut() else { return };
        match level {
            MemoryTrimLevel::Idle => {
                let flush = state.flushes;
                Self::reclaim_retired_and_unused_images(state, flush);
                Self::evict_policy_victims(state, flush, None);
                Self::evict_uploaded_images_over_budget(state, None);
                let mut context = state.context.lock();
                check_async_work_completion(&mut context);
                #[cfg(all(feature = "vulkan", ferro_skia_graphite_shims))]
                if !self.retired_in_flight.borrow().is_empty() && !has_unfinished_gpu_work(&context) {
                    self.retired_in_flight.borrow_mut().clear();
                }
                perform_deferred_cleanup_ms(&mut context, &mut state.recorder, 0);
            }
            MemoryTrimLevel::Background => {
                state.uploaded_images.clear();
                state.uploaded_image_bytes = 0;
                state.policy.clear();
                state.purge_countdown = 0;
                state.bands.trim_memory(false);
                let mut context = state.context.lock();
                check_async_work_completion(&mut context);
                perform_deferred_cleanup_ms(&mut context, &mut state.recorder, 0);
                free_graphite_gpu_resources(&mut context, &mut state.recorder);
            }
            MemoryTrimLevel::Critical => {
                state.bands.wait_for_released();
                state.uploaded_images.clear();
                state.uploaded_image_bytes = 0;
                state.policy.clear();
                state.purge_countdown = 0;
                state.bands.trim_memory(true);
                let mut context = state.context.lock();
                if self.allows_blocking_sync() {
                    let _ = context.submit_and_wait();
                }
                check_async_work_completion(&mut context);
                perform_deferred_cleanup_ms(&mut context, &mut state.recorder, 0);
                free_graphite_gpu_resources(&mut context, &mut state.recorder);
            }
        }
    }
}

#[cfg(test)]
mod schedule_tests {
    use super::*;

    #[test]
    fn released_images_are_swept_with_every_flush_while_images_are_uploaded() {
        for flush in 1..=UPLOADED_IMAGE_SWEEP_INTERVAL {
            assert!(uploaded_image_sweep_due(flush, 0), "flush {flush}");
        }
        assert!(uploaded_image_sweep_due(1000, 999));
        assert!(uploaded_image_sweep_due(1000 + UPLOADED_IMAGE_SWEEP_INTERVAL, 1000));
    }

    #[test]
    fn without_uploads_released_images_are_swept_every_interval() {
        let last_upload = 10;
        let first_idle = last_upload + UPLOADED_IMAGE_SWEEP_INTERVAL + 1;
        let idle = first_idle..(last_upload + 10 * UPLOADED_IMAGE_SWEEP_INTERVAL);
        let swept: Vec<u64> = idle.filter(|flush| uploaded_image_sweep_due(*flush, last_upload)).collect();
        assert!(swept.iter().all(|flush| flush % UPLOADED_IMAGE_SWEEP_INTERVAL == 0), "{swept:?}");
        // At least one sweep in every interval: a released image goes within that many flushes.
        assert!(swept.windows(2).all(|pair| pair[1] - pair[0] == UPLOADED_IMAGE_SWEEP_INTERVAL));
        assert!(!swept.is_empty());
    }

    #[test]
    fn what_a_freed_image_leaves_stays_only_while_images_are_uploaded() {
        // A frame that replaced its image, and the frames just after it.
        for since in 0..UPLOADS_PAUSE {
            assert_eq!(REPLACED_IMAGE_AGE_MS, purge_age_ms(100 + since, 100));
        }
        // An image was freed and none came: everything goes.
        assert_eq!(0, purge_age_ms(100 + UPLOADS_PAUSE, 100));
        assert_eq!(0, purge_age_ms(100_000, 100));
    }

    #[test]
    fn a_flush_marks_a_frame_boundary_with_its_id() {
        let info = frame_submit_info(42);
        // SAFETY: as in `frame_submit_info`, the value is the native structure.
        let native =
            unsafe { &*(&info as *const graphite::SubmitInfo).cast::<skia_bindings::skgpu_graphite_SubmitInfo>() };
        assert_eq!(native.fMarkBoundary, skia_bindings::skgpu_graphite_MarkFrameBoundary::kYes);
        assert_eq!(native.fFrameID, 42);
        assert_eq!(native.fSync, skia_bindings::skgpu_graphite_SyncToCpu::No);
    }
}
