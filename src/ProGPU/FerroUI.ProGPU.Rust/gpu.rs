//! Shared GPU objects for the pure-Rust ProGPU backend: `GpuTexture` (`wgpu::Texture` +
//! `wgpu::TextureView`), `Recording`, texture pool, and zero-copy borrowed scene submission.

use crate::device::{ExternalImage, ProGpuDevice, ProGpuEngine, TargetFormat};
use crate::effects::LayerEffects;
#[cfg(any(not(target_os = "emscripten"), test))]
use crate::groups::{GroupFrame, GroupTree};
use crate::native_abi::progpu::progpu_native_color;
use crate::notes;
use crate::scene::{SceneBuildError, SceneBuilder};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

/// An owned GPU texture with its default view and content version counter.
pub(crate) struct GpuTexture {
    device: Rc<ProGpuDevice>,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    version: Cell<u64>,
}

impl GpuTexture {
    pub(crate) fn new(device: &Rc<ProGpuDevice>, width: u32, height: u32) -> Rc<Self> {
        let (width, height) = (width.max(1), height.max(1));
        let (texture, view) = device.create_target(width, height);
        Rc::new(Self {
            device: device.clone(),
            texture,
            view,
            width,
            height,
            format: wgpu::TextureFormat::Rgba8Unorm,
            version: Cell::new(1),
        })
    }

    pub(crate) fn new_image(device: &Rc<ProGpuDevice>, width: u32, height: u32) -> Rc<Self> {
        let (width, height) = (width.max(1), height.max(1));
        let (texture, view) = device.create_image_texture(width, height);
        Rc::new(Self {
            device: device.clone(),
            texture,
            view,
            width,
            height,
            format: wgpu::TextureFormat::Rgba8Unorm,
            version: Cell::new(1),
        })
    }

    #[cfg(not(target_os = "emscripten"))]
    pub(crate) fn new_with_format(
        device: &Rc<ProGpuDevice>,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> Rc<Self> {
        let (width, height) = (width.max(1), height.max(1));
        let (texture, view) = device.create_target_with_format(width, height, format);
        Rc::new(Self {
            device: device.clone(),
            texture,
            view,
            width,
            height,
            format,
            version: Cell::new(1),
        })
    }

    pub(crate) fn raw(&self) -> &wgpu::Texture {
        &self.texture
    }

    pub(crate) fn device(&self) -> &Rc<ProGpuDevice> {
        &self.device
    }

    pub(crate) fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub(crate) fn width(&self) -> u32 {
        self.width
    }

    pub(crate) fn height(&self) -> u32 {
        self.height
    }

    pub(crate) fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    pub(crate) fn version(&self) -> u64 {
        self.version.get()
    }

    pub(crate) fn changed(&self) {
        self.version.set(self.version.get() + 1);
    }

    pub(crate) fn read(&self) -> Vec<u8> {
        self.device.read_rgba8(&self.texture, self.width, self.height)
    }

    pub(crate) fn write(&self, pixels: &[u8]) {
        self.device
            .write_rgba8(&self.texture, self.width, self.height, pixels);
        self.changed();
    }

    pub(crate) fn write_region(
        &self,
        origin_x: u32,
        origin_y: u32,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) {
        self.device
            .write_rgba8_region(&self.texture, origin_x, origin_y, width, height, pixels);
    }
}

impl Drop for GpuTexture {
    fn drop(&mut self) {
        self.texture.destroy();
    }
}

/// Backing storage for a [`SampledTexture`]: either a backend-owned [`GpuTexture`] or a zero-copy
/// same-device external texture lease.
pub(crate) enum SampledTextureBacking {
    Owned(Rc<GpuTexture>),
    External(std::sync::Arc<crate::external_objects::ProGpuRustSameDeviceTexture>),
}

/// A texture sampled by a recorded scene as an external same-device image, with optional
/// atlas-tile pins protecting slots referenced by retained `GroupContent` fragments.
pub(crate) struct SampledTexture {
    pub(crate) backing: SampledTextureBacking,
    pub(crate) resource_id: u64,
    pub(crate) generation: u64,
    pub(crate) tile_pins: Vec<Rc<()>>,
}

impl SampledTexture {
    pub(crate) fn owned(
        texture: Rc<GpuTexture>,
        resource_id: u64,
        generation: u64,
        tile_pins: Vec<Rc<()>>,
    ) -> Self {
        Self {
            backing: SampledTextureBacking::Owned(texture),
            resource_id,
            generation,
            tile_pins,
        }
    }

    pub(crate) fn external(
        views: std::sync::Arc<crate::external_objects::ProGpuRustSameDeviceTexture>,
        resource_id: u64,
        generation: u64,
    ) -> Self {
        Self {
            backing: SampledTextureBacking::External(views),
            resource_id,
            generation,
            tile_pins: Vec::new(),
        }
    }

    pub(crate) fn view(&self) -> &wgpu::TextureView {
        match &self.backing {
            SampledTextureBacking::Owned(texture) => texture.view(),
            SampledTextureBacking::External(views) => &views.primary,
        }
    }

    pub(crate) fn width(&self) -> u32 {
        match &self.backing {
            SampledTextureBacking::Owned(texture) => texture.width(),
            SampledTextureBacking::External(views) => views.width,
        }
    }

    pub(crate) fn height(&self) -> u32 {
        match &self.backing {
            SampledTextureBacking::Owned(texture) => texture.height(),
            SampledTextureBacking::External(views) => views.height,
        }
    }

    pub(crate) fn matches_owned(&self, texture: &Rc<GpuTexture>) -> bool {
        matches!(&self.backing, SampledTextureBacking::Owned(own) if Rc::ptr_eq(own, texture))
    }

    pub(crate) fn matches_external(
        &self,
        views: &std::sync::Arc<crate::external_objects::ProGpuRustSameDeviceTexture>,
    ) -> bool {
        matches!(&self.backing, SampledTextureBacking::External(own) if std::sync::Arc::ptr_eq(own, views))
    }
}

#[cfg(not(target_os = "emscripten"))]
pub(crate) type RenderAndCopyCallback =
    Box<dyn FnOnce(wgpu::Texture, Option<wgpu::TextureView>, u32, u32) -> Box<dyn FnOnce()>>;

/// Direct present strategy passed from `ProGpuPipelinedLayer::blit_replacing` into `MetalRenderTarget`.
#[cfg(not(target_os = "emscripten"))]
pub(crate) enum PresentBlit {
    Copy(Rc<GpuTexture>, Box<dyn FnOnce()>, Box<dyn FnOnce()>),
    RenderAndCopy(u32, u32, RenderAndCopyCallback),
}

/// Recorded scene ready to execute on `ProGpuEngine`.
pub(crate) struct Recording {
    pub(crate) scene: SceneBuilder,
    pub(crate) error: Option<SceneBuildError>,
    pub(crate) images: Vec<SampledTexture>,
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) groups: Option<GroupFrame>,
    pub(crate) frame_clear: Option<progpu_native_color>,
    #[cfg(not(target_os = "emscripten"))]
    pub(crate) has_effects: bool,
    #[cfg(not(target_os = "emscripten"))]
    pub(crate) present_blit: Option<PresentBlit>,
}

impl Recording {
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn render_whole(
        &mut self,
        engine: &ProGpuEngine,
        view: &wgpu::TextureView,
        texture: Option<&wgpu::Texture>,
        width: u32,
        height: u32,
        tree: &mut GroupTree,
    ) -> Result<(), String> {
        let Some(frame) = &self.groups else {
            tree.not_drawn();
            return self.render(engine, view, texture, width, height, false);
        };
        if let Some(error) = self.error {
            tree.not_drawn();
            return Err(error.to_string());
        }
        if frame.unsupported {
            crate::perf::groups_drawn_apart();
            return crate::groups::render_pieces(tree, frame, engine, view, texture, width, height);
        }
        let started = crate::perf::enabled().then(Instant::now);
        let counts = crate::groups::render_groups(tree, frame, engine, view, texture, width, height)?;
        if let Some(started) = started {
            crate::perf::groups(&counts, started.elapsed());
        }
        Ok(())
    }

    /// Renders this recording zero-copy directly through `NativeEngine::render_scene_borrowed`!
    pub(crate) fn render(
        &mut self,
        engine: &ProGpuEngine,
        view: &wgpu::TextureView,
        texture: Option<&wgpu::Texture>,
        width: u32,
        height: u32,
        preserve: bool,
    ) -> Result<(), String> {
        if let Some(error) = self.error {
            return Err(error.to_string());
        }
        let stream = self.scene.build().map_err(|error| error.to_string())?;
        let stream_bytes = stream.len();
        let started = crate::perf::enabled().then(Instant::now);
        let mut images: Vec<ExternalImage> = self
            .images
            .iter()
            .map(|image| ExternalImage {
                resource_id: image.resource_id,
                generation: image.generation,
                view: image.view().clone(),
                width: image.width(),
                height: image.height(),
            })
            .collect();
        images.sort_by_key(|image| image.resource_id);
        engine.bind_external_images(&images)?;
        let rendering = started.map(|_| Instant::now());
        let (use_preserve, clear_color) = match self.frame_clear {
            Some(clear) => (
                false,
                Some(progpu_native_color {
                    r: clear.r * clear.a,
                    g: clear.g * clear.a,
                    b: clear.b * clear.a,
                    a: clear.a,
                }),
            ),
            None => (preserve, None),
        };
        let frame_metrics = engine.render_scene_borrowed(
            stream,
            view,
            texture,
            width,
            height,
            use_preserve,
            clear_color,
        )?;
        if let (Some(started), Some(rendering)) = (started, rendering) {
            let scene_metrics: crate::native_abi::progpu::progpu_native_scene_metrics =
                unsafe { std::mem::zeroed() };
            crate::perf::scene(
                stream_bytes,
                rendering - started,
                &scene_metrics,
                rendering.elapsed(),
                &frame_metrics,
            );
            if let Some(layers) = engine.layer_metrics() {
                crate::perf::layers(&layers);
            }
            if let Some(counters) = engine.read_frame_counters() {
                crate::perf::frame_counters(&counters);
            }
        }
        Ok(())
    }
}

const POOLED_TEXTURES: usize = 32;
const POOLED_TEXTURE_MAX_BYTES: u64 = 48 * 1024 * 1024;
const POOLED_SCENES: usize = 16;

/// Maximum aggregate inactive GPU bytes retained in the uploaded `ProGpuBitmap` VT-S3-FIFO cache
/// (strictly below GPUI's 64 MiB LRU pool on every platform: 32 MiB desktop / 16 MiB mobile /
/// 12 MiB browser, with one-hit forward scans capped at 25% = 8 / 4 / 3 MiB).
const BITMAP_CACHE_MAX_BYTES: u64 = crate::image_memory::INACTIVE_TOTAL_MAX_BYTES;

pub(crate) struct CachedBitmapImage {
    pub(crate) texture: Rc<GpuTexture>,
    pub(crate) atlas_x: u32,
    pub(crate) atlas_y: u32,
    pub(crate) pin: Option<Rc<()>>,
    pub(crate) freshly_uploaded: bool,
}

enum CachedBacking {
    Atlas {
        slot: crate::image_memory::AtlasSlot,
        texture: Rc<GpuTexture>,
        pin: Rc<()>,
    },
    Dedicated {
        texture: Rc<GpuTexture>,
    },
}

struct CachedBitmap {
    version: i32,
    width: u32,
    height: u32,
    bytes: u64,
    backing: CachedBacking,
}

impl CachedBitmap {
    fn is_pinned(&self) -> bool {
        match &self.backing {
            CachedBacking::Atlas { pin, .. } => Rc::strong_count(pin) > 1,
            CachedBacking::Dedicated { texture } => Rc::strong_count(texture) > 1,
        }
    }

    fn as_cached_image(&self, freshly_uploaded: bool) -> CachedBitmapImage {
        match &self.backing {
            CachedBacking::Atlas { slot, texture, pin } => CachedBitmapImage {
                texture: texture.clone(),
                atlas_x: u32::from(slot.content_x),
                atlas_y: u32::from(slot.content_y),
                pin: Some(pin.clone()),
                freshly_uploaded,
            },
            CachedBacking::Dedicated { texture } => CachedBitmapImage {
                texture: texture.clone(),
                atlas_x: 0,
                atlas_y: 0,
                pin: None,
                freshly_uploaded,
            },
        }
    }
}

struct BitmapCache {
    entries: HashMap<u64, CachedBitmap>,
    atlas: crate::image_memory::ShelfAtlas<Rc<GpuTexture>>,
    policy: crate::image_memory::VtS3FifoPolicy,
    dedicated_bytes: u64,
    upload_scratch: Vec<u8>,
    evict_scratch: Vec<u64>,
}

impl BitmapCache {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            atlas: crate::image_memory::ShelfAtlas::new(),
            policy: crate::image_memory::VtS3FifoPolicy::with_default_budgets(),
            dedicated_bytes: 0,
            upload_scratch: Vec::new(),
            evict_scratch: Vec::new(),
        }
    }

    fn remove_entry(&mut self, id: u64) -> bool {
        self.policy.remove(id);
        let Some(entry) = self.entries.remove(&id) else {
            return false;
        };
        match entry.backing {
            CachedBacking::Atlas { slot, .. } => self.atlas.free(slot).is_some(),
            CachedBacking::Dedicated { .. } => {
                self.dedicated_bytes = self.dedicated_bytes.saturating_sub(entry.bytes);
                true
            }
        }
    }

    #[allow(dead_code)]
    fn total_gpu_bytes(&self) -> u64 {
        self.atlas.total_bytes().saturating_add(self.dedicated_bytes)
    }
}

struct StandaloneBitmapEntry {
    version: i32,
    width: u32,
    height: u32,
    last_used: u64,
    texture: Rc<GpuTexture>,
}

const STANDALONE_BITMAP_CACHE_CAPACITY: usize = 32;

/// Device, shared engines, texture pool, bitmap texture cache, layer effects, and 3D passes.
pub(crate) struct Gpu {
    device: Rc<ProGpuDevice>,
    effects: OnceCell<Option<Rc<LayerEffects>>>,
    offscreen: OnceCell<Option<Rc<ProGpuEngine>>>,
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android"))]
    bgra_layer: OnceCell<Option<Rc<ProGpuEngine>>>,
    textures: RefCell<Vec<Rc<GpuTexture>>>,
    bitmap_cache: RefCell<BitmapCache>,
    standalone_bitmaps: RefCell<HashMap<u64, StandaloneBitmapEntry>>,
    standalone_bitmap_tick: Cell<u64>,
    frame_index: Cell<u64>,
    frame_depth: Cell<u32>,
    pending_reclaim_polls: Cell<u8>,
    last_retired_bitmap_gen: Cell<u64>,
    scenes: RefCell<Vec<SceneBuilder>>,
    scenes_3d: crate::scene3d::Scene3DPasses,
}

impl Gpu {
    pub(crate) fn new(device: ProGpuDevice) -> Rc<Self> {
        Rc::new(Self {
            device: Rc::new(device),
            effects: OnceCell::new(),
            offscreen: OnceCell::new(),
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android"))]
            bgra_layer: OnceCell::new(),
            textures: RefCell::new(Vec::new()),
            bitmap_cache: RefCell::new(BitmapCache::new()),
            standalone_bitmaps: RefCell::new(HashMap::new()),
            standalone_bitmap_tick: Cell::new(0),
            frame_index: Cell::new(0),
            frame_depth: Cell::new(0),
            pending_reclaim_polls: Cell::new(0),
            last_retired_bitmap_gen: Cell::new(crate::bitmap::retired_bitmap_generation()),
            scenes: RefCell::new(Vec::new()),
            scenes_3d: crate::scene3d::Scene3DPasses::default(),
        })
    }

    pub(crate) fn scenes_3d(&self) -> &crate::scene3d::Scene3DPasses {
        &self.scenes_3d
    }

    pub(crate) fn begin_frame(&self) {
        let depth = self.frame_depth.get();
        if depth == 0 {
            self.frame_index.set(self.frame_index.get().wrapping_add(1));
        }
        self.frame_depth.set(depth.saturating_add(1));
        self.reclaim_retired_bitmaps();
    }

    pub(crate) fn end_frame(&self) {
        let depth = self.frame_depth.get().saturating_sub(1);
        self.frame_depth.set(depth);
        if depth > 0 {
            return;
        }
        self.reclaim_retired_bitmaps();
        let current_frame = self.frame_index.get();
        let mut destroyed_any = false;
        {
            let mut cache = self.bitmap_cache.borrow_mut();
            let BitmapCache {
                entries,
                atlas,
                policy,
                dedicated_bytes,
                evict_scratch,
                ..
            } = &mut *cache;
            evict_scratch.clear();
            policy.end_frame(
                current_frame,
                |id| entries.get(&id).is_some_and(CachedBitmap::is_pinned),
                evict_scratch,
            );
            for id in evict_scratch.drain(..) {
                if let Some(entry) = entries.remove(&id) {
                    match entry.backing {
                        CachedBacking::Atlas { slot, .. } => {
                            if atlas.free(slot).is_some() {
                                destroyed_any = true;
                            }
                        }
                        CachedBacking::Dedicated { .. } => {
                            *dedicated_bytes = dedicated_bytes.saturating_sub(entry.bytes);
                            destroyed_any = true;
                        }
                    }
                }
            }
        }
        if destroyed_any {
            self.note_gpu_reclaim();
        }
    }

    fn note_gpu_reclaim(&self) {
        self.pending_reclaim_polls.set(self.pending_reclaim_polls.get().max(4));
        self.device.poll_reclaim();
    }

    pub(crate) fn poll_pending_reclaim(&self) -> bool {
        let remaining = self.pending_reclaim_polls.get();
        if remaining == 0 {
            return false;
        }
        self.pending_reclaim_polls.set(remaining - 1);
        self.device.poll_nonblocking();
        remaining > 1
    }

    pub(crate) fn reclaim_retired_bitmaps(&self) {
        let mut last = self.last_retired_bitmap_gen.get();
        let mut retired = Vec::new();
        let overflowed = crate::bitmap::collect_retired_bitmap_ids(&mut last, &mut retired);
        self.last_retired_bitmap_gen.set(last);
        if !overflowed && retired.is_empty() {
            return;
        }
        let mut destroyed_any = false;
        {
            let mut cache = self.bitmap_cache.borrow_mut();
            if overflowed {
                let unpinned: Vec<u64> = cache
                    .entries
                    .iter()
                    .filter(|(_, entry)| !entry.is_pinned())
                    .map(|(&id, _)| id)
                    .collect();
                for id in unpinned {
                    destroyed_any |= cache.remove_entry(id);
                }
            } else {
                for &id in &retired {
                    if cache.entries.get(&id).is_some_and(|e| !e.is_pinned()) {
                        destroyed_any |= cache.remove_entry(id);
                    }
                }
            }
        }
        {
            let mut standalone = self.standalone_bitmaps.borrow_mut();
            if overflowed {
                let before = standalone.len();
                standalone.retain(|_, entry| Rc::strong_count(&entry.texture) > 1);
                destroyed_any |= standalone.len() < before;
            } else {
                for &id in &retired {
                    if standalone
                        .get(&id)
                        .is_some_and(|e| Rc::strong_count(&e.texture) == 1)
                    {
                        standalone.remove(&id);
                        destroyed_any = true;
                    }
                }
            }
        }
        if destroyed_any {
            self.note_gpu_reclaim();
        }
    }

    pub(crate) fn trim_memory(&self, level: ferroui_rendering_contracts::platform::MemoryTrimLevel) {
        use ferroui_rendering_contracts::platform::MemoryTrimLevel;
        self.reclaim_retired_bitmaps();
        match level {
            MemoryTrimLevel::Idle => {
                if let Some(Some(effects)) = self.effects.get() {
                    effects.trim_images(false);
                }
                let mut cache = self.bitmap_cache.borrow_mut();
                if cache.upload_scratch.capacity() > 512 * 1024 {
                    cache.upload_scratch.clear();
                    cache.upload_scratch.shrink_to_fit();
                }
                drop(cache);
                {
                    let mut scenes = self.scenes.borrow_mut();
                    if scenes.len() > crate::cache_budget::IDLE_KEPT_SCENES {
                        scenes.truncate(crate::cache_budget::IDLE_KEPT_SCENES);
                        scenes.shrink_to_fit();
                    }
                }
                crate::font::FontCatalog::trim_cached_glyphs();
            }
            MemoryTrimLevel::Background | MemoryTrimLevel::Critical => {
                if let Some(Some(engine)) = self.offscreen.get() {
                    let _ = engine.bind_external_images(&[]);
                }
                #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android"))]
                if let Some(Some(engine)) = self.bgra_layer.get() {
                    let _ = engine.bind_external_images(&[]);
                }
                {
                    let mut cache = self.bitmap_cache.borrow_mut();
                    let unpinned: Vec<u64> = cache
                        .entries
                        .iter()
                        .filter(|(_, entry)| !entry.is_pinned())
                        .map(|(&id, _)| id)
                        .collect();
                    for id in unpinned {
                        cache.remove_entry(id);
                    }
                    let BitmapCache {
                        entries,
                        policy,
                        evict_scratch,
                        ..
                    } = &mut *cache;
                    evict_scratch.clear();
                    policy.evict_all_inactive(
                        |id| entries.get(&id).is_some_and(CachedBitmap::is_pinned),
                        evict_scratch,
                    );
                    cache.upload_scratch.clear();
                    cache.upload_scratch.shrink_to_fit();
                }
                self.standalone_bitmaps
                    .borrow_mut()
                    .retain(|_, entry| Rc::strong_count(&entry.texture) > 1);
                self.textures.borrow_mut().retain(|texture| Rc::strong_count(texture) > 1);
                self.scenes.borrow_mut().clear();
                crate::font::FontCatalog::trim_cached_glyphs();
                if let Some(Some(effects)) = self.effects.get() {
                    effects.trim_images(true);
                }
                if let Some(Some(engine)) = self.offscreen.get() {
                    engine.trim_memory();
                }
                #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android"))]
                if let Some(Some(engine)) = self.bgra_layer.get() {
                    engine.trim_memory();
                }
                self.device.persist_pipeline_cache_async();
                self.note_gpu_reclaim();
            }
        }
        self.device.poll_nonblocking();
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cached_bitmap_texture(
        &self,
        bitmap_id: u64,
        version: i32,
        width: u32,
        height: u32,
        bgra: bool,
        mutable: bool,
        with_pixels: impl FnOnce(&mut dyn FnMut(&[u8])),
    ) -> CachedBitmapImage {
        self.reclaim_retired_bitmaps();
        let current_frame = self.frame_index.get().max(1);
        let mut reused_dedicated: Option<Rc<GpuTexture>> = None;

        {
            let mut cache = self.bitmap_cache.borrow_mut();
            let hit = cache.entries.get(&bitmap_id).and_then(|entry| {
                if entry.width == width && entry.height == height && entry.version == version {
                    Some(entry.as_cached_image(false))
                } else {
                    None
                }
            });
            if let Some(img) = hit {
                cache.policy.touch(bitmap_id, current_frame);
                return img;
            }
            if let Some(entry) = cache.entries.get(&bitmap_id) {
                if entry.width == width && entry.height == height {
                    if let CachedBacking::Dedicated { texture } = &entry.backing {
                        if Rc::strong_count(texture) == 1 {
                            reused_dedicated = Some(texture.clone());
                        }
                    }
                }
            }
        }

        let bytes = u64::from(width.max(1)) * u64::from(height.max(1)) * 4;
        let use_atlas = !mutable
            && reused_dedicated.is_none()
            && crate::image_memory::ShelfAtlas::<Rc<GpuTexture>>::can_pack(width, height);

        if use_atlas {
            let mut cache = self.bitmap_cache.borrow_mut();
            cache.remove_entry(bitmap_id);
            let device = &self.device;
            let (slot, page_tex) = cache.atlas.allocate(width, height, |dim| GpuTexture::new_image(device, dim, dim));
            let page_tex = page_tex.clone();
            let scratch = &mut cache.upload_scratch;
            with_pixels(&mut |pixels| {
                let (pad_w, pad_h) = crate::image_memory::build_extruded_rgba8(pixels, width, height, bgra, scratch);
                page_tex.write_region(u32::from(slot.slot_x), u32::from(slot.slot_y), pad_w, pad_h, scratch);
            });
            let pin = Rc::new(());
            let padded_bytes = u64::from(slot.slot_w) * u64::from(slot.slot_h) * 4;
            let result = CachedBitmapImage {
                texture: page_tex.clone(),
                atlas_x: u32::from(slot.content_x),
                atlas_y: u32::from(slot.content_y),
                pin: Some(pin.clone()),
                freshly_uploaded: true,
            };
            cache.entries.insert(
                bitmap_id,
                CachedBitmap {
                    version,
                    width,
                    height,
                    bytes: padded_bytes,
                    backing: CachedBacking::Atlas {
                        slot,
                        texture: page_tex,
                        pin,
                    },
                },
            );
            cache.policy.insert_active(bitmap_id, padded_bytes, current_frame);
            return result;
        }

        let tex = reused_dedicated.unwrap_or_else(|| GpuTexture::new_image(&self.device, width, height));
        let mut cache = self.bitmap_cache.borrow_mut();
        with_pixels(&mut |pixels| {
            if bgra {
                let scratch = &mut cache.upload_scratch;
                scratch.clear();
                scratch.resize(pixels.len(), 0);
                for (dst, src) in scratch
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(pixels.as_chunks::<4>().0.iter())
                {
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                    dst[3] = src[3];
                }
                tex.write(scratch);
            } else {
                tex.write(pixels);
            }
        });
        cache.remove_entry(bitmap_id);
        cache.dedicated_bytes = cache.dedicated_bytes.saturating_add(bytes);
        cache.entries.insert(
            bitmap_id,
            CachedBitmap {
                version,
                width,
                height,
                bytes,
                backing: CachedBacking::Dedicated { texture: tex.clone() },
            },
        );
        cache.policy.insert_active(bitmap_id, bytes, current_frame);
        let _ = BITMAP_CACHE_MAX_BYTES;
        CachedBitmapImage {
            texture: tex,
            atlas_x: 0,
            atlas_y: 0,
            pin: None,
            freshly_uploaded: true,
        }
    }

    #[cfg(test)]
    pub(crate) fn bitmap_cache_gpu_bytes(&self) -> u64 {
        self.bitmap_cache.borrow().total_gpu_bytes()
    }

    #[cfg(test)]
    pub(crate) fn bitmap_cache_entry_count(&self) -> usize {
        self.bitmap_cache.borrow().entries.len()
    }

    pub(crate) fn effects(&self) -> Option<&Rc<LayerEffects>> {
        self.effects
            .get_or_init(|| Some(Rc::new(LayerEffects::new(self.device.clone()))))
            .as_ref()
    }

    /// Caches a standalone exact-size GPU texture for a `ProGpuBitmap` by `(bitmap_id, version)`
    /// so repeated effect-graph frames avoid re-uploading unchanged bitmaps.
    pub(crate) fn cached_standalone_bitmap_texture(
        &self,
        bitmap_id: u64,
        version: i32,
        width: u32,
        height: u32,
        upload: impl FnOnce(&GpuTexture),
    ) -> Rc<GpuTexture> {
        self.reclaim_retired_bitmaps();
        let tick = self.standalone_bitmap_tick.get().wrapping_add(1);
        self.standalone_bitmap_tick.set(tick);
        let mut reused: Option<Rc<GpuTexture>> = None;
        {
            let mut cache = self.standalone_bitmaps.borrow_mut();
            if let Some(entry) = cache.get_mut(&bitmap_id) {
                if entry.version == version && entry.width == width && entry.height == height {
                    entry.last_used = tick;
                    return entry.texture.clone();
                }
                if entry.width == width
                    && entry.height == height
                    && Rc::strong_count(&entry.texture) == 1
                {
                    reused = Some(entry.texture.clone());
                }
            }
        }
        let texture = reused.unwrap_or_else(|| GpuTexture::new_image(&self.device, width, height));
        upload(&texture);
        let mut cache = self.standalone_bitmaps.borrow_mut();
        while cache.len() >= STANDALONE_BITMAP_CACHE_CAPACITY && !cache.contains_key(&bitmap_id) {
            let victim = cache
                .iter()
                .filter(|(_, entry)| Rc::strong_count(&entry.texture) == 1)
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(&id, _)| id);
            match victim {
                Some(id) => {
                    cache.remove(&id);
                }
                None => break,
            }
        }
        cache.insert(
            bitmap_id,
            StandaloneBitmapEntry {
                version,
                width,
                height,
                last_used: tick,
                texture: texture.clone(),
            },
        );
        texture
    }

    pub(crate) fn pooled_texture(&self, width: u32, height: u32) -> Rc<GpuTexture> {
        let (width, height) = (
            width.max(1).div_ceil(32) * 32,
            height.max(1).div_ceil(32) * 32,
        );
        self.texture_of_size(width, height)
    }

    pub(crate) fn texture_of_size(&self, width: u32, height: u32) -> Rc<GpuTexture> {
        self.texture_of_size_and_format(width, height, wgpu::TextureFormat::Rgba8Unorm)
    }

    pub(crate) fn texture_of_size_and_format(
        &self,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> Rc<GpuTexture> {
        #[cfg(target_os = "emscripten")]
        let format = {
            let _ = format;
            wgpu::TextureFormat::Rgba8Unorm
        };
        let (width, height) = (width.max(1), height.max(1));
        let mut textures = self.textures.borrow_mut();
        let free = |texture: &Rc<GpuTexture>| Rc::strong_count(texture) == 1;
        if let Some(texture) = textures.iter().find(|texture| {
            free(texture)
                && texture.width() == width
                && texture.height() == height
                && texture.format() == format
        }) {
            return texture.clone();
        }
        let bpp = |fmt: wgpu::TextureFormat| -> u64 {
            match fmt {
                wgpu::TextureFormat::Rgba16Float => 8,
                _ => 4,
            }
        };
        let tex_bytes = |texture: &Rc<GpuTexture>| {
            u64::from(texture.width()) * u64::from(texture.height()) * bpp(texture.format())
        };
        let new_bytes = u64::from(width) * u64::from(height) * bpp(format);
        let mut total_bytes: u64 = textures.iter().map(tex_bytes).sum();
        while textures.len() >= POOLED_TEXTURES || total_bytes.saturating_add(new_bytes) > POOLED_TEXTURE_MAX_BYTES {
            match textures.iter().position(free) {
                Some(index) => {
                    let removed = textures.remove(index);
                    total_bytes = total_bytes.saturating_sub(tex_bytes(&removed));
                }
                None => break,
            }
        }
        #[cfg(not(target_os = "emscripten"))]
        let texture = if format == wgpu::TextureFormat::Rgba8Unorm {
            GpuTexture::new(&self.device, width, height)
        } else {
            GpuTexture::new_with_format(&self.device, width, height, format)
        };
        #[cfg(target_os = "emscripten")]
        let texture = GpuTexture::new(&self.device, width, height);
        textures.push(texture.clone());
        texture
    }

    pub(crate) fn take_scene(&self) -> SceneBuilder {
        self.scenes.borrow_mut().pop().unwrap_or_default()
    }

    pub(crate) fn return_scene(&self, scene: SceneBuilder) {
        let mut scenes = self.scenes.borrow_mut();
        if scenes.len() < POOLED_SCENES {
            scenes.push(scene);
        }
    }

    pub(crate) fn device(&self) -> &Rc<ProGpuDevice> {
        &self.device
    }

    pub(crate) fn engine(&self, format: TargetFormat) -> Option<Rc<ProGpuEngine>> {
        match ProGpuEngine::new(&self.device, format) {
            Ok(engine) => Some(Rc::new(engine)),
            Err(error) => {
                notes::failure(&format!("no engine for {format:?}: {error}"));
                None
            }
        }
    }

    pub(crate) fn offscreen(&self) -> Option<&Rc<ProGpuEngine>> {
        self.offscreen
            .get_or_init(|| self.engine(TargetFormat::Rgba8))
            .as_ref()
    }

    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android"))]
    pub(crate) fn bgra_layer(&self) -> Option<&Rc<ProGpuEngine>> {
        self.bgra_layer
            .get_or_init(|| self.engine(TargetFormat::Bgra8))
            .as_ref()
    }
}

ferroui_rendering_contracts::ferro_thread_local! {
    // ManuallyDrop: wgpu-core's internal LockTrace uses its own thread_local; dropping wgpu
    // buffers/textures during TLS teardown can run after wgpu-core's TLS is destroyed and abort.
    static DEFAULT: std::mem::ManuallyDrop<RefCell<Option<Option<Rc<Gpu>>>>> =
        const { std::mem::ManuallyDrop::new(RefCell::new(None)) };
}

pub(crate) fn default_gpu() -> Option<Rc<Gpu>> {
    DEFAULT.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| match ProGpuDevice::new() {
                Ok(device) => Some(Gpu::new(device)),
                Err(error) => {
                    notes::note_once(
                        "no-device",
                        &format!("no WebGPU device, nothing is drawn: {error}"),
                    );
                    None
                }
            })
            .clone()
    })
}
