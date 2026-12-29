use ferroui_skia_core::gpu::{
    collect_retired_image_ids, next_frame_context_id, retired_image_generation, ISkiaGrContext,
    SkiaGpuBackend,
};
use ferroui_skia_core::image_memory::{effective_inactive_caps, VtS3FifoPolicy};
use ferroui_rendering_contracts::rendering::composition::frames::{FrameError, FrameLease, GpuCompletion};
use skia_safe::gpu::{self, Budgeted, DirectContext, Mipmapped, SurfaceOrigin};
use skia_safe::image::CachingHint;
use skia_safe::{Image, ImageInfo, Surface, SurfaceProps};
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Weak};

struct GaneshUploadedImage {
    source: Weak<()>,
    texture: Image,
    is_mipmapped: bool,
    bytes: usize,
}

struct GaneshImageCache {
    uploaded_images: HashMap<u32, GaneshUploadedImage>,
    uploaded_image_bytes: usize,
    policy: VtS3FifoPolicy,
    last_retired_generation: u64,
    retired_scratch: Vec<u32>,
    evict_scratch: Vec<u32>,
}

impl GaneshImageCache {
    fn new(max_gpu_bytes: usize) -> Self {
        let (small_cap, main_cap) = effective_inactive_caps(max_gpu_bytes);
        Self {
            uploaded_images: HashMap::new(),
            uploaded_image_bytes: 0,
            policy: VtS3FifoPolicy::new(small_cap, main_cap),
            last_retired_generation: retired_image_generation(),
            retired_scratch: Vec::new(),
            evict_scratch: Vec::new(),
        }
    }

    fn clear(&mut self) {
        self.uploaded_images.clear();
        self.uploaded_image_bytes = 0;
        self.policy.clear();
    }

    fn reclaim_retired_and_evict(&mut self, flush: u64, protect_flush: Option<u64>) -> usize {
        let mut freed = 0usize;
        self.retired_scratch.clear();
        let overflowed = collect_retired_image_ids(
            &mut self.last_retired_generation,
            &mut self.retired_scratch,
        );
        if overflowed {
            self.uploaded_images.retain(|&id, entry| {
                if entry.source.strong_count() > 0 {
                    true
                } else {
                    freed = freed.saturating_add(entry.bytes);
                    self.uploaded_image_bytes = self.uploaded_image_bytes.saturating_sub(entry.bytes);
                    self.policy.remove(id);
                    false
                }
            });
        } else if !self.retired_scratch.is_empty() {
            for id in self.retired_scratch.drain(..) {
                let dead = self
                    .uploaded_images
                    .get(&id)
                    .is_some_and(|e| e.source.strong_count() == 0);
                if dead {
                    if let Some(removed) = self.uploaded_images.remove(&id) {
                        freed = freed.saturating_add(removed.bytes);
                        self.uploaded_image_bytes =
                            self.uploaded_image_bytes.saturating_sub(removed.bytes);
                        self.policy.remove(id);
                    }
                }
            }
        }

        self.evict_scratch.clear();
        self.policy
            .end_flush_and_collect_evictions(flush, protect_flush, &mut self.evict_scratch);
        for id in self.evict_scratch.drain(..) {
            if let Some(removed) = self.uploaded_images.remove(&id) {
                freed = freed.saturating_add(removed.bytes);
                self.uploaded_image_bytes = self.uploaded_image_bytes.saturating_sub(removed.bytes);
            }
        }
        freed
    }
}

fn estimate_ganesh_image_bytes(image: &Image, mipmapped: bool) -> usize {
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

/// A Ganesh direct context.
///
/// Ganesh keeps a shadow copy of the state of the graphics API, so code that
/// uses the API directly has to call
/// [`reset_context`](ISkiaGrContext::reset_context) before Skia draws again.
pub struct GaneshGrContext {
    image_cache: RefCell<GaneshImageCache>,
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
    /// The frames that are drawn on surfaces of the context ([`ISkiaGrContext::open_frames`]).
    open_frames: std::cell::Cell<usize>,
}
impl Drop for GaneshGrContext {
    fn drop(&mut self) {
        self.image_cache.get_mut().clear();
        #[cfg(ferro_memory_diagnostics)]
        ferroui_skia_core::memory_counters::remove_ganesh(self.frame_context_id);
        self.frame_completion.get_mut().mark_indeterminate();
    }
}

impl GaneshGrContext {
    /// Wraps a direct context.
    pub fn new(context: DirectContext) -> Self {
        let limit = context.resource_cache_limit();
        let budget = if limit > 0 {
            limit
        } else {
            ferroui_skia_core::DEFAULT_MAX_GPU_RESOURCE_SIZE_BYTES as usize
        };
        Self {
            image_cache: RefCell::new(GaneshImageCache::new(budget)),
            context: RefCell::new(Some(context)),
            frame_context_id: next_frame_context_id(),
            frame_completion: RefCell::new(GpuCompletion::new()),
            frame_completion_handler: RefCell::new(None),
            flushes: std::cell::Cell::new(0),
            last_retired_generation: std::cell::Cell::new(retired_image_generation()),
            last_gl_target_id: std::cell::Cell::new(0),
            open_frames: std::cell::Cell::new(0),
        }
    }

    /// Resolves a Ganesh GPU texture for `(cache_id, token)` without invoking `materialize` on a
    /// cache hit, tracking it under VT-S3-FIFO so inactive GPU memory stays strictly bounded.
    pub(crate) fn drawable_image_with_token(
        &self,
        cache_id: u32,
        token: &Arc<()>,
        mipmapped: bool,
        materialize: impl FnOnce() -> Image,
    ) -> (Image, bool) {
        let current_flush = self.flushes.get().wrapping_add(1);
        {
            let mut cache = self.image_cache.borrow_mut();
            if let Some(entry) = cache.uploaded_images.get(&cache_id) {
                if entry.source.strong_count() > 0 && (!mipmapped || entry.is_mipmapped) {
                    let tex = entry.texture.clone();
                    let bytes = entry.bytes;
                    cache.policy.touch_active(cache_id, bytes, current_flush);
                    return (tex, false);
                }
            }
        }

        let image = materialize();
        if image.is_texture_backed() {
            return (image, false);
        }

        let uploaded = {
            let mut ctx_guard = self.context.borrow_mut();
            let Some(context) = ctx_guard.as_mut() else {
                return (image, false);
            };
            let mip = if mipmapped { Mipmapped::Yes } else { Mipmapped::No };
            gpu::ganesh::images::texture_from_image(context, &image, mip, Budgeted::Yes)
        };

        let Some(texture) = uploaded else {
            return (image, false);
        };

        let bytes = estimate_ganesh_image_bytes(&image, mipmapped);
        {
            let mut cache = self.image_cache.borrow_mut();
            if let Some(prev) = cache.uploaded_images.insert(
                cache_id,
                GaneshUploadedImage {
                    source: Arc::downgrade(token),
                    texture: texture.clone(),
                    is_mipmapped: mipmapped,
                    bytes,
                },
            ) {
                cache.uploaded_image_bytes = cache.uploaded_image_bytes.saturating_sub(prev.bytes);
            }
            cache.uploaded_image_bytes = cache.uploaded_image_bytes.saturating_add(bytes);
            cache.policy.touch_active(cache_id, bytes, current_flush);
        }
        (texture, true)
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn uploaded_image_count(&self) -> usize {
        self.image_cache.borrow().uploaded_images.len()
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn uploaded_image_bytes(&self) -> usize {
        self.image_cache.borrow().uploaded_image_bytes
    }

    /// Records the `GlRenderTarget` drawing this frame and returns whether it matches the previous
    /// GL render target drawn on this context.
    #[cfg_attr(not(feature = "gl"), allow(dead_code))]
    pub(crate) fn note_gl_target_frame(&self, target_id: u64) -> bool {
        let prev = self.last_gl_target_id.replace(target_id);
        prev != 0 && prev == target_id
    }

    /// Resets only the specified `GrGLBackendState` bitmask on Ganesh so unchanged GL pipeline
    /// state (programs, VAOs, textures, blend/stencil) remains cached across consecutive frames.
    #[cfg_attr(not(feature = "gl"), allow(dead_code))]
    pub(crate) fn reset_gl_state(&self, backend_state: u32) {
        if let Some(context) = self.context.borrow_mut().as_mut() {
            context.reset(Some(backend_state));
        }
    }

    #[cfg(ferro_memory_diagnostics)]
    fn report_memory(&self, context: &DirectContext) {
        let usage = context.resource_cache_usage();
        ferroui_skia_core::memory_counters::report_ganesh(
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
    #[cfg_attr(not(feature = "gl"), allow(dead_code))]
    pub(crate) fn flush_surface(&self, surface: &mut Surface) {
        let flush = self.flushes.get().wrapping_add(1);
        if let Some(context) = self.context.borrow_mut().as_mut() {
            context.flush_and_submit_surface(surface, None);
            context.check_async_work_completion();
            let evicted = self
                .image_cache
                .borrow_mut()
                .reclaim_retired_and_evict(flush, Some(flush));
            Self::purge_if_images_retired(context, &self.last_retired_generation, evicted > 0);
            #[cfg(ferro_memory_diagnostics)]
            self.report_memory(context);
        }
        self.note_surface_flush();
        self.finish_frame_submission();
    }

    fn purge_if_images_retired(
        context: &mut DirectContext,
        last_retired: &std::cell::Cell<u64>,
        evicted_textures: bool,
    ) {
        let current = retired_image_generation();
        let retired = current != last_retired.get();
        if retired {
            last_retired.set(current);
        }
        if evicted_textures {
            context.purge_unlocked_resources(gpu::PurgeResourceOptions::AllResources);
        } else if retired {
            // Scratch-only purge releases disposed raster image upload textures without evicting
            // live visible cached textures.
            context.purge_unlocked_resources(gpu::PurgeResourceOptions::ScratchResourcesOnly);
        }
    }
    #[cfg_attr(not(any(feature = "gl", feature = "metal", feature = "vulkan")), allow(dead_code))]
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
    #[cfg_attr(not(any(feature = "media3d", all(feature = "vulkan", target_os = "linux"))), allow(dead_code))]
    pub(crate) fn flush_count(&self) -> u64 {
        self.flushes.get()
    }

    /// Records a surface flush and periodically reclaims stale GPU cache resources across desktop,
    /// mobile, and browser targets so long-running sessions do not accumulate unused scratch tiles.
    pub(crate) fn note_surface_flush(&self) {
        let count = self.flushes.get().wrapping_add(1);
        self.flushes.set(count);
        #[cfg(any(target_os = "emscripten", target_os = "android", target_os = "ios"))]
        const CLEANUP_INTERVAL: u64 = 60;
        #[cfg(any(target_os = "emscripten", target_os = "android", target_os = "ios"))]
        const CLEANUP_AGE_SECS: u64 = 2;
        #[cfg(not(any(target_os = "emscripten", target_os = "android", target_os = "ios")))]
        const CLEANUP_INTERVAL: u64 = 120;
        #[cfg(not(any(target_os = "emscripten", target_os = "android", target_os = "ios")))]
        const CLEANUP_AGE_SECS: u64 = 3;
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
        ferroui_skia_core::scene3d::release_gl_context(self.frame_context_id, release_resources);
        self.image_cache.borrow_mut().clear();
        if release_resources {
            self.flush();
        } else {
            // Ganesh can flush internally while recording. Losing its context
            // cannot prove that any earlier read completed.
            self.frame_completion.borrow().mark_indeterminate();
        }
        // After the flush: what the context recorded may sample the outputs of the 3D scenes.
        #[cfg(feature = "media3d")]
        ferroui_skia_core::scene3d::release_vulkan_context(self.frame_context_id, release_resources);
        #[cfg(ferro_memory_diagnostics)]
        ferroui_skia_core::memory_counters::remove_ganesh(self.frame_context_id);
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

    fn open_frames(&self) -> Option<&std::cell::Cell<usize>> {
        Some(&self.open_frames)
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
        let flush = self.flushes.get().wrapping_add(1);
        if let Some(context) = self.context.borrow_mut().as_mut() {
            context.flush_and_submit();
            context.check_async_work_completion();
            let evicted = self
                .image_cache
                .borrow_mut()
                .reclaim_retired_and_evict(flush, Some(flush));
            Self::purge_if_images_retired(context, &self.last_retired_generation, evicted > 0);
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
        let budget = max_resource_bytes.max(0) as usize;
        let (small_cap, main_cap) = effective_inactive_caps(budget);
        let flush = self.flushes.get();
        let evicted = {
            let mut cache = self.image_cache.borrow_mut();
            cache.policy.set_caps(small_cap, main_cap);
            cache.reclaim_retired_and_evict(flush, None)
        };
        if let Some(context) = self.context.borrow_mut().as_mut() {
            context.set_resource_cache_limit(budget);
            if evicted > 0 {
                context.purge_unlocked_resources(gpu::PurgeResourceOptions::AllResources);
            }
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

    fn drawable_image_with_token(
        &self,
        cache_id: u32,
        token: &Arc<()>,
        mipmapped: bool,
        materialize: &mut dyn FnMut() -> Image,
    ) -> (Image, bool) {
        GaneshGrContext::drawable_image_with_token(self, cache_id, token, mipmapped, materialize)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn trim_memory(&self, level: ferroui_rendering_contracts::platform::MemoryTrimLevel) {
        use ferroui_rendering_contracts::platform::MemoryTrimLevel;
        let flush = self.flushes.get();
        match level {
            MemoryTrimLevel::Idle => {
                let evicted = self.image_cache.borrow_mut().reclaim_retired_and_evict(flush, Some(flush));
                if let Some(context) = self.context.borrow_mut().as_mut() {
                    context.check_async_work_completion();
                    if evicted > 0 {
                        context.purge_unlocked_resources(gpu::PurgeResourceOptions::AllResources);
                    } else {
                        context.purge_unlocked_resources(gpu::PurgeResourceOptions::ScratchResourcesOnly);
                    }
                }
            }
            MemoryTrimLevel::Background => {
                self.image_cache.borrow_mut().clear();
                if let Some(context) = self.context.borrow_mut().as_mut() {
                    context.check_async_work_completion();
                    context.purge_unlocked_resources(gpu::PurgeResourceOptions::AllResources);
                }
            }
            MemoryTrimLevel::Critical => {
                self.image_cache.borrow_mut().clear();
                if let Some(context) = self.context.borrow_mut().as_mut() {
                    context.flush_and_submit();
                    context.check_async_work_completion();
                    context.free_gpu_resources();
                }
            }
        }
    }
}
