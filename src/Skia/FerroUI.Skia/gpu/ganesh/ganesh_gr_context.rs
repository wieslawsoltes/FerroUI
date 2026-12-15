use crate::gpu::{ISkiaGrContext, SkiaGpuBackend};
use ferroui_base::rendering::composition::frames::{FrameError, FrameLease, GpuCompletion};
use skia_safe::gpu::{self, Budgeted, DirectContext, SurfaceOrigin};
use skia_safe::image::CachingHint;
use skia_safe::{Image, ImageInfo, Surface, SurfaceProps};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// A Ganesh direct context.
///
/// Ganesh keeps a shadow copy of the state of the graphics API, so code that
/// uses the API directly has to call
/// [`reset_context`](ISkiaGrContext::reset_context) before Skia draws again.
pub struct GaneshGrContext {
    context: RefCell<Option<DirectContext>>,
    frame_context_id: u64,
    frame_completion: RefCell<GpuCompletion>,
    frame_completion_handler: RefCell<Option<Rc<dyn Fn(GpuCompletion)>>>,
    /// The flushes so far: what tells a texture a recording not yet submitted reads (the outputs
    /// of the 3D scenes, #608 D8).
    flushes: std::cell::Cell<u64>,
    /// Last seen global bitmap-retirement generation for deterministic scratch-resource purges.
    last_retired_generation: std::cell::Cell<u64>,
    /// Identifier of the last `GlRenderTarget` that drew on this context, so consecutive frames
    /// on the same cached FBO can perform a narrow GL state reset instead of invalidating all of
    /// Ganesh's shadow state.
    last_gl_target_id: std::cell::Cell<u64>,
}
impl Drop for GaneshGrContext {
    fn drop(&mut self) {
        #[cfg(ferro_memory_diagnostics)]
        crate::memory_counters::remove_ganesh(self.frame_context_id);
        self.frame_completion.get_mut().mark_indeterminate();
    }
}

impl GaneshGrContext {
    /// Wraps a direct context.
    pub fn new(context: DirectContext) -> Self {
        Self {
            context: RefCell::new(Some(context)),
            frame_context_id: crate::gpu::next_frame_context_id(),
            frame_completion: RefCell::new(GpuCompletion::new()),
            frame_completion_handler: RefCell::new(None),
            flushes: std::cell::Cell::new(0),
            last_retired_generation: std::cell::Cell::new(crate::gpu::retired_image_generation()),
            last_gl_target_id: std::cell::Cell::new(0),
        }
    }

    /// Records the `GlRenderTarget` drawing this frame and returns whether it matches the previous
    /// GL render target drawn on this context.
    #[cfg_attr(not(ferro_skia_ganesh_gl), allow(dead_code))]
    pub(crate) fn note_gl_target_frame(&self, target_id: u64) -> bool {
        let prev = self.last_gl_target_id.replace(target_id);
        prev != 0 && prev == target_id
    }

    /// Resets only the specified `GrGLBackendState` bitmask on Ganesh so unchanged GL pipeline
    /// state (programs, VAOs, textures, blend/stencil) remains cached across consecutive frames.
    #[cfg_attr(not(ferro_skia_ganesh_gl), allow(dead_code))]
    pub(crate) fn reset_gl_state(&self, backend_state: u32) {
        if let Some(context) = self.context.borrow_mut().as_mut() {
            context.reset(Some(backend_state));
        }
    }

    #[cfg(ferro_memory_diagnostics)]
    fn report_memory(&self, context: &DirectContext) {
        let usage = context.resource_cache_usage();
        crate::memory_counters::report_ganesh(
            self.frame_context_id,
            [
                usage.resource_count as u64,
                usage.resource_bytes as u64,
                context.resource_cache_purgeable_bytes() as u64,
                context.resource_cache_limit() as u64,
            ],
        );
    }

    /// Flushes and submits `surface`, advances the flush counter and frame-completion leases,
    /// and purges unlocked scratch resources if any bitmaps were disposed since the last flush.
    #[cfg_attr(not(ferro_skia_ganesh_gl), allow(dead_code))]
    pub(crate) fn flush_surface(&self, surface: &mut Surface) {
        if let Some(context) = self.context.borrow_mut().as_mut() {
            context.flush_and_submit_surface(surface, None);
            Self::purge_if_images_retired(context, &self.last_retired_generation);
            #[cfg(ferro_memory_diagnostics)]
            self.report_memory(context);
        }
        self.note_surface_flush();
        self.finish_frame_submission();
    }

    fn purge_if_images_retired(context: &mut DirectContext, last_retired: &std::cell::Cell<u64>) {
        let current = crate::gpu::retired_image_generation();
        if current != last_retired.get() {
            last_retired.set(current);
            // Scratch-only purge releases disposed raster image upload textures without evicting
            // live visible cached textures.
            context.purge_unlocked_resources(gpu::PurgeResourceOptions::ScratchResourcesOnly);
        }
    }
    pub(crate) fn set_frame_completion_handler(&self, handler: Rc<dyn Fn(GpuCompletion)>) {
        *self.frame_completion_handler.borrow_mut() = Some(handler);
    }
    fn finish_frame_submission(&self) {
        let completion = std::mem::take(&mut *self.frame_completion.borrow_mut());
        if completion.retained_frames() == 0 {
            completion.complete();
            return;
        }
        let handler = self.frame_completion_handler.borrow().clone();
        if let Some(handler) = handler {
            handler(completion);
        } else {
            completion.mark_indeterminate();
        }
    }

    /// The flushes of the context so far.
    #[cfg_attr(not(feature = "media3d"), allow(dead_code))]
    pub(crate) fn flush_count(&self) -> u64 {
        self.flushes.get()
    }

    /// Records a surface flush and periodically reclaims stale GPU cache resources across desktop,
    /// mobile, and browser targets so long-running sessions do not accumulate unused scratch tiles.
    pub(crate) fn note_surface_flush(&self) {
        let count = self.flushes.get().wrapping_add(1);
        self.flushes.set(count);
        #[cfg(any(target_os = "emscripten", target_os = "android", target_os = "ios"))]
        const CLEANUP_INTERVAL: u64 = 120;
        #[cfg(any(target_os = "emscripten", target_os = "android", target_os = "ios"))]
        const CLEANUP_AGE_SECS: u64 = 10;
        #[cfg(not(any(target_os = "emscripten", target_os = "android", target_os = "ios")))]
        const CLEANUP_INTERVAL: u64 = 240;
        #[cfg(not(any(target_os = "emscripten", target_os = "android", target_os = "ios")))]
        const CLEANUP_AGE_SECS: u64 = 15;
        if count % CLEANUP_INTERVAL == 0 {
            if let Some(context) = self.context.borrow_mut().as_mut() {
                context.perform_deferred_cleanup(std::time::Duration::from_secs(CLEANUP_AGE_SECS), None);
            }
        }
    }

    /// Runs `f` with the direct context, for creating surfaces that wrap
    /// platform framebuffers.
    ///
    /// # Panics
    /// Panics when the context has been disposed.
    pub fn with_context<R>(&self, f: impl FnOnce(&mut DirectContext) -> R) -> R {
        let mut context = self.context.borrow_mut();
        f(context
            .as_mut()
            .expect("the Ganesh context has been disposed"))
    }

    /// Abandons and releases the context. With `release_resources` the GPU
    /// resources are freed first, which needs the platform context to be
    /// alive and current; without it they are only forgotten.
    pub fn dispose(&self, release_resources: bool) {
        #[cfg(feature = "media3d")]
        crate::scene3d::release_gl_context(self.frame_context_id, release_resources);
        if release_resources {
            self.flush();
        } else {
            // Ganesh can flush internally while recording. Losing its context
            // cannot prove that any earlier read completed.
            self.frame_completion.borrow().mark_indeterminate();
        }
        // After the flush: what the context recorded may sample the outputs of the 3D scenes.
        #[cfg(all(feature = "media3d", ferro_skia_vulkan))]
        crate::scene3d::release_vulkan_context(self.frame_context_id, release_resources);
        #[cfg(ferro_memory_diagnostics)]
        crate::memory_counters::remove_ganesh(self.frame_context_id);
        if let Some(mut context) = self.context.borrow_mut().take() {
            if release_resources {
                context.release_resources_and_abandon();
            } else {
                context.abandon();
            }
        }
    }

    /// Whether the context has been disposed.
    pub fn is_disposed(&self) -> bool {
        self.context.borrow().is_none()
    }
}

impl ISkiaGrContext for GaneshGrContext {
    fn frame_context_id(&self) -> Option<u64> {
        Some(self.frame_context_id)
    }
    fn retain_frame(&self, frame: FrameLease) -> Result<(), FrameError> {
        if self.frame_completion_handler.borrow().is_none() {
            return Err(FrameError::MissingSynchronization);
        }
        if self.is_disposed() {
            return Err(FrameError::StaleGeneration);
        }
        self.frame_completion.borrow().retain(frame)
    }
    fn backend(&self) -> SkiaGpuBackend {
        SkiaGpuBackend::Ganesh
    }

    fn create_surface(
        &self,
        image_info: &ImageInfo,
        surface_props: &SurfaceProps,
    ) -> Option<Surface> {
        self.with_context(|context| {
            gpu::surfaces::render_target(
                context,
                Budgeted::Yes,
                image_info,
                None,
                SurfaceOrigin::BottomLeft,
                Some(surface_props),
                false,
                None,
            )
        })
    }

    fn max_render_target_size(&self) -> Option<i32> {
        Some(self.with_context(|context| context.max_render_target_size()))
    }

    fn flush(&self) {
        if let Some(context) = self.context.borrow_mut().as_mut() {
            context.flush_and_submit();
            Self::purge_if_images_retired(context, &self.last_retired_generation);
            #[cfg(ferro_memory_diagnostics)]
            self.report_memory(context);
        }
        self.note_surface_flush();
        self.finish_frame_submission();
    }

    fn reset_context(&self) {
        if let Some(context) = self.context.borrow_mut().as_mut() {
            context.reset(None);
        }
    }

    fn set_resource_cache_limit(&self, max_resource_bytes: i64) {
        if let Some(context) = self.context.borrow_mut().as_mut() {
            context.set_resource_cache_limit(max_resource_bytes.max(0) as usize);
        }
    }

    fn snapshot_to_raster(&self, surface: &mut Surface) -> Option<Image> {
        let image = self.with_context(|context| {
            surface
                .image_snapshot()
                .make_raster_image(context, CachingHint::Disallow)
        });
        // Native readback can submit internally without an on-screen session.
        // Close our tracked submission too, so its leased inputs retire even
        // when the window becomes idle immediately after the snapshot.
        self.flush();
        image
    }

    fn is_lost(&self) -> bool {
        self.context
            .borrow_mut()
            .as_mut()
            .is_none_or(|context| context.abandoned())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn trim_memory(&self, level: ferroui_base::platform::MemoryTrimLevel) {
        use ferroui_base::platform::MemoryTrimLevel;
        if let Some(context) = self.context.borrow_mut().as_mut() {
            match level {
                MemoryTrimLevel::Idle => {
                    context.purge_unlocked_resources(gpu::PurgeResourceOptions::ScratchResourcesOnly);
                }
                MemoryTrimLevel::Background => {
                    context.purge_unlocked_resources(gpu::PurgeResourceOptions::AllResources);
                }
                MemoryTrimLevel::Critical => {
                    context.flush_and_submit();
                    context.free_gpu_resources();
                }
            }
        }
    }
}
