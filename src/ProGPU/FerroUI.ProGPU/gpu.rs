//! The GPU objects the parts of a backend context share: the device, the engine of the offscreen
//! targets, the textures and the rendering of a recorded scene.

use crate::device::{ProGpuDevice, ProGpuEngine, TargetFormat};
use crate::effects::LayerEffects;
#[cfg(any(not(target_os = "emscripten"), test))]
use crate::groups::{GroupFrame, GroupTree};
use crate::notes;
use crate::scene::{SceneBuildError, SceneBuilder};
use progpu_native_sys::webgpu::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static NEXT_GPU_TEXTURE_ID: AtomicU64 = AtomicU64::new(1);

/// A texture of the device (premultiplied content, planar media plane, or HDR intermediate) with
/// its view. Scenes of the same device sample it as an external image.
pub(crate) struct GpuTexture {
    id: u64,
    device: Rc<ProGpuDevice>,
    texture: WGPUTexture,
    view: WGPUTextureView,
    width: u32,
    height: u32,
    format: WGPUTextureFormat,
    version: Cell<u64>,
    owned: bool,
    /// Optional parent texture holding the underlying `WGPUTexture` alive when this `GpuTexture`
    /// only owns a per-plane `WGPUTextureView` (such as DX12 single-handle NV12/P010 planes).
    _parent: Option<Rc<GpuTexture>>,
}

impl GpuTexture {
    pub(crate) fn new(device: &Rc<ProGpuDevice>, width: u32, height: u32) -> Rc<Self> {
        let (width, height) = (width.max(1), height.max(1));
        let (texture, view) = device.create_target(width, height);
        Rc::new(Self {
            id: NEXT_GPU_TEXTURE_ID.fetch_add(1, Ordering::Relaxed),
            device: device.clone(),
            texture,
            view,
            width,
            height,
            format: WGPUTextureFormat_RGBA8Unorm,
            version: Cell::new(1),
            owned: true,
            _parent: None,
        })
    }

    /// Creates a sampled-only `RGBA8Unorm` image texture (no `RENDER_ATTACHMENT` usage).
    pub(crate) fn new_image(device: &Rc<ProGpuDevice>, width: u32, height: u32) -> Rc<Self> {
        let (width, height) = (width.max(1), height.max(1));
        let (texture, view) = device.create_image_texture(width, height);
        Rc::new(Self {
            id: NEXT_GPU_TEXTURE_ID.fetch_add(1, Ordering::Relaxed),
            device: device.clone(),
            texture,
            view,
            width,
            height,
            format: WGPUTextureFormat_RGBA8Unorm,
            version: Cell::new(1),
            owned: true,
            _parent: None,
        })
    }

    pub(crate) fn new_with_format(device: &Rc<ProGpuDevice>, width: u32, height: u32, format: WGPUTextureFormat) -> Rc<Self> {
        let (width, height) = (width.max(1), height.max(1));
        let (texture, view) = device.create_target_with_format(width, height, format);
        Rc::new(Self {
            id: NEXT_GPU_TEXTURE_ID.fetch_add(1, Ordering::Relaxed),
            device: device.clone(),
            texture,
            view,
            width,
            height,
            format,
            version: Cell::new(1),
            owned: true,
            _parent: None,
        })
    }

    /// Wraps an already-created external `WGPUTexture` and its default `WGPUTextureView` belonging
    /// to `device` (such as an imported IOSurface, DXGI shared handle, DMA-BUF plane, or GLES
    /// texture). Dropping releases the WebGPU wrapper handles.
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn from_external(
        device: &Rc<ProGpuDevice>,
        texture: WGPUTexture,
        view: WGPUTextureView,
        width: u32,
        height: u32,
    ) -> Rc<Self> {
        Rc::new(Self {
            id: NEXT_GPU_TEXTURE_ID.fetch_add(1, Ordering::Relaxed),
            device: device.clone(),
            texture,
            view,
            width: width.max(1),
            height: height.max(1),
            format: WGPUTextureFormat_RGBA8Unorm,
            version: Cell::new(1),
            owned: false,
            _parent: None,
        })
    }

    /// Wraps a secondary plane `WGPUTextureView` belonging to `parent`'s underlying `WGPUTexture`
    /// (for example `Plane1Only` of a single opened DX12 planar NV12/P010 texture). Dropping
    /// releases only `view` before dropping the strong reference to `parent`.
    #[cfg(windows)]
    pub(crate) fn from_external_plane_view(
        parent: Rc<GpuTexture>,
        view: WGPUTextureView,
        width: u32,
        height: u32,
    ) -> Rc<Self> {
        Rc::new(Self {
            id: NEXT_GPU_TEXTURE_ID.fetch_add(1, Ordering::Relaxed),
            device: parent.device.clone(),
            texture: parent.texture,
            view,
            width: width.max(1),
            height: height.max(1),
            format: parent.format,
            version: Cell::new(1),
            owned: false,
            _parent: Some(parent),
        })
    }

    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    pub(crate) fn raw(&self) -> WGPUTexture {
        self.texture
    }

    pub(crate) fn device(&self) -> &Rc<ProGpuDevice> {
        &self.device
    }

    pub(crate) fn view(&self) -> WGPUTextureView {
        self.view
    }

    pub(crate) fn width(&self) -> u32 {
        self.width
    }

    pub(crate) fn height(&self) -> u32 {
        self.height
    }

    pub(crate) fn format(&self) -> WGPUTextureFormat {
        self.format
    }

    /// The version of the content: it advances with every frame rendered into the texture.
    pub(crate) fn version(&self) -> u64 {
        self.version.get()
    }

    pub(crate) fn changed(&self) {
        self.version.set(self.version.get() + 1);
    }

    /// The content, read back: premultiplied `RGBA`, row by row without padding.
    pub(crate) fn read(&self) -> Vec<u8> {
        self.device.read_rgba8(self.texture, self.width, self.height)
    }

    /// Replaces the content with `pixels` (`RGBA`, row by row without padding, the size of the
    /// texture) and advances the version.
    pub(crate) fn write(&self, pixels: &[u8]) {
        self.device.write_rgba8(self.texture, self.width, self.height, pixels);
        self.changed();
    }

    /// Writes `pixels` (`RGBA`, rows of `width * 4` bytes) into a sub-rectangle at
    /// `(origin_x, origin_y)` of an atlas page texture without invalidating unrelated tiles.
    pub(crate) fn write_region(&self, origin_x: u32, origin_y: u32, width: u32, height: u32, pixels: &[u8]) {
        self.device
            .write_rgba8_region(self.texture, origin_x, origin_y, width, height, pixels);
    }
}

impl Drop for GpuTexture {
    fn drop(&mut self) {
        // SAFETY: the texture and/or view were created on `device` for this value. When `_parent`
        // is `Some`, only `self.view` is owned here; `self.texture` is released when `_parent` drops.
        unsafe {
            if self._parent.is_some() {
                self.device.release_texture_view_only(self.view);
            } else if self.owned {
                self.device.destroy_and_release_texture(self.texture, self.view);
            } else {
                self.device.release_texture(self.texture, self.view);
            }
        }
    }
}

/// A texture a recorded scene samples: the identity of its resource in the scene, the texture
/// kept alive until the frame is rendered, optional secondary chroma plane (`NV12`/`P010` UV),
/// optional native platform import owner, and optional atlas-tile lease tokens pinning any
/// sub-rectangles referenced by retained `GroupContent` fragments.
pub(crate) struct SampledTexture {
    pub(crate) texture: Rc<GpuTexture>,
    pub(crate) chroma: Option<Rc<GpuTexture>>,
    pub(crate) _owner: Option<Rc<dyn std::any::Any>>,
    pub(crate) frame_lease:
        RefCell<Option<ferroui_rendering_contracts::rendering::composition::frames::FrameLease>>,
    pub(crate) resource_id: u64,
    pub(crate) generation: u64,
    pub(crate) tile_pins: Vec<Rc<()>>,
}

impl SampledTexture {
    /// Takes the retained producer media frame lease, if any, for async GPU completion retirement.
    pub(crate) fn take_frame_lease(
        &self,
    ) -> Option<ferroui_rendering_contracts::rendering::composition::frames::FrameLease> {
        self.frame_lease.borrow_mut().take()
    }

    /// Appends `PRIMARY` (and `CHROMA` for dual-plane planar YUV) native scene external-image
    /// bindings for this sampled texture.
    pub(crate) fn push_native_bindings(
        &self,
        out: &mut Vec<progpu_native_sys::progpu::progpu_native_scene_external_image_binding>,
    ) {
        use progpu_native_sys::progpu::{
            progpu_native_scene_external_image_binding, PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_CHROMA,
            PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_PRIMARY,
        };
        out.push(progpu_native_scene_external_image_binding {
            struct_size: std::mem::size_of::<progpu_native_scene_external_image_binding>() as u32,
            flags: PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_PRIMARY,
            resource_id: self.resource_id,
            generation: self.generation,
            texture_view: self.texture.view() as usize,
            width: self.texture.width(),
            height: self.texture.height(),
            reserved0: 0,
            reserved1: 0,
        });
        if let Some(chroma) = &self.chroma {
            out.push(progpu_native_scene_external_image_binding {
                struct_size: std::mem::size_of::<progpu_native_scene_external_image_binding>() as u32,
                flags: PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_CHROMA,
                resource_id: self.resource_id,
                generation: self.generation,
                texture_view: chroma.view() as usize,
                width: chroma.width(),
                height: chroma.height(),
                reserved0: 0,
                reserved1: 0,
            });
        }
    }
}

#[cfg(not(target_os = "emscripten"))]
pub(crate) type RenderAndCopyCallback =
    Box<dyn FnOnce(WGPUTexture, Option<WGPUTextureView>, u32, u32) -> Box<dyn FnOnce()>>;

/// Direct present strategy passed from `ProGpuPipelinedLayer::blit_replacing` into `MetalRenderTarget`.
#[cfg(not(target_os = "emscripten"))]
pub(crate) enum PresentBlit {
    /// Already rendered into `texture`; copy to drawable, invoke `post_blit()` before waiting on
    /// the GPU, then invoke `on_present_done()` after `session.dispose()` finishes waiting.
    Copy(Rc<GpuTexture>, Box<dyn FnOnce()>, Box<dyn FnOnce()>),
    /// Direct-mode deferred recording; renders into the backing layer (`src_width` x `src_height`)
    /// and copies to the drawable inside a single WebGPU submission via
    /// `progpu_native_engine_set_present_copy` when sizes match (or clears uncovered drawable texels
    /// via `dst_view` before copying when the drawable is larger), returning a completion callback
    /// invoked after `session.dispose()` finishes waiting on the GPU.
    RenderAndCopy(u32, u32, RenderAndCopyCallback),
}

/// Direct present strategy passed from `ProGpuLayer::blit_replacing` into `BrowserWebGpuRenderTarget`.
#[cfg(target_os = "emscripten")]
pub(crate) enum BrowserPresentBlit {
    /// Already rendered into `texture`; copy to swapchain.
    Copy(Rc<GpuTexture>),
    /// Deferred layer recording: renders into the backing texture and copies to the swapchain
    /// inside ONE WebGPU command encoder + `wgpuQueueSubmit` via `progpu_native_engine_set_present_copy`
    /// when sizes match (or clears uncovered swapchain texels via `dst_view` before copying on resize).
    RenderAndCopy(Rc<GpuTexture>, Box<dyn FnOnce(WGPUTexture, WGPUTextureView, u32, u32)>),
}

/// What a drawing context recorded: the scene, the first error of the recording and the textures
/// the scene samples.
pub(crate) struct Recording {
    pub(crate) scene: SceneBuilder,
    pub(crate) error: Option<SceneBuildError>,
    pub(crate) images: Vec<SampledTexture>,
    /// The frame recorded as groups, for a context of a target that draws its whole frame
    /// (`groups.rs`): `scene` then holds nothing.
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) groups: Option<GroupFrame>,
    /// Full-viewport clear colour when the first command cleared the entire target, allowing the
    /// render pass to use `WGPULoadOp_Clear` instead of a fullscreen clear draw.
    pub(crate) frame_clear: Option<progpu_native_sys::progpu::progpu_native_color>,
    /// True when an earlier mid-frame flush (for example a live backdrop capture for Acrylic or
    /// Liquid Glass) already rendered prior commands into the target texture, so the remaining
    /// commands must composite over it with `preserve = true` rather than clearing the target.
    pub(crate) preserve_target: bool,
    /// True when the recorded scene uses spatial layer effects or non-SourceOver compositing
    /// blends that cannot be split independently across horizontal parallel render bands.
    #[cfg(not(target_os = "emscripten"))]
    pub(crate) has_effects: bool,
    /// Direct layer-to-drawable present blit requested by `ProGpuPipelinedLayer::blit_replacing`.
    #[cfg(not(target_os = "emscripten"))]
    pub(crate) present_blit: Option<PresentBlit>,
    /// Direct layer-to-swapchain present blit requested by `ProGpuLayer::blit_replacing`
    /// on browser WebGPU targets whose backing layer matches the swapchain format.
    #[cfg(target_os = "emscripten")]
    pub(crate) browser_present_copy: Option<BrowserPresentBlit>,
}

impl Recording {
    /// Schedules non-blocking GPU completion retirement for any direct zero-copy external media
    /// frame leases sampled during this recording.
    fn release_frame_leases<'a>(
        engine: &ProGpuEngine,
        images: impl IntoIterator<Item = &'a SampledTexture>,
    ) {
        let mut completion: Option<
            ferroui_rendering_contracts::rendering::composition::frames::GpuCompletion,
        > = None;
        for image in images {
            if let Some(lease) = image.take_frame_lease() {
                let c = completion.get_or_insert_with(
                    ferroui_rendering_contracts::rendering::composition::frames::GpuCompletion::new,
                );
                if c.retain(lease).is_err() {
                    c.mark_indeterminate();
                }
            }
        }
        if let Some(completion) = completion {
            engine.device().release_frames_after_submitted_work(completion);
        }
    }

    /// Renders the recording into `view` from the groups of `tree` when it was recorded as
    /// groups, the whole scene otherwise (as [`render`](Self::render), without `preserve`).
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn render_whole(&mut self, engine: &ProGpuEngine, view: WGPUTextureView, width: u32, height: u32, tree: &mut GroupTree) -> Result<(), String> {
        let Some(frame) = &self.groups else {
            tree.not_drawn();
            return self.render(engine, view, width, height, self.preserve_target);
        };
        if let Some(error) = self.error {
            tree.not_drawn();
            return Err(error.to_string());
        }
        if frame.unsupported {
            crate::perf::groups_drawn_apart();
            let res = crate::groups::render_pieces(tree, frame, engine, view, width, height);
            Self::release_frame_leases(engine, frame.images().into_iter().chain(self.images.iter()));
            return res;
        }
        let started = crate::perf::enabled().then(Instant::now);
        let counts = crate::groups::render_groups(tree, frame, engine, view, width, height)?;
        Self::release_frame_leases(engine, frame.images().into_iter().chain(self.images.iter()));
        if let Some(started) = started {
            crate::perf::groups(&counts, started.elapsed());
        }
        Ok(())
    }

    /// Sends the recorded scene to `engine` and renders it into `view` (a view of the engine's
    /// format of `width` by `height` pixels), over the content of the target with `preserve`.
    pub(crate) fn render(&mut self, engine: &ProGpuEngine, view: WGPUTextureView, width: u32, height: u32, preserve: bool) -> Result<(), String> {
        if let Some(error) = self.error {
            return Err(error.to_string());
        }
        let preserve = preserve || self.preserve_target;
        let (scene_id, generation) = (self.scene.scene_id(), self.scene.generation());
        let stream = self.scene.build().map_err(|error| error.to_string())?;
        let stream_bytes = stream.len();
        let started = crate::perf::enabled().then(Instant::now);
        // The table of the engine is ordered strictly ascending by `(resource_id, role)`.
        let mut bindings = Vec::with_capacity(self.images.len());
        for image in &self.images {
            image.push_native_bindings(&mut bindings);
        }
        bindings.sort_by_key(|binding| (binding.resource_id, binding.flags));
        bindings.dedup_by_key(|binding| (binding.resource_id, binding.flags));
        engine.bind_external_image_bindings(&bindings)?;
        let rendering = started.map(|_| Instant::now());
        let (effective_preserve, clear) = match self.frame_clear {
            Some(clear) => (
                false,
                progpu_native_sys::progpu::progpu_native_color {
                    r: clear.r * clear.a,
                    g: clear.g * clear.a,
                    b: clear.b * clear.a,
                    a: clear.a,
                },
            ),
            None => (preserve, progpu_native_sys::progpu::progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }),
        };
        let frame_metrics = engine.render_scene_borrowed(
            scene_id,
            generation,
            stream,
            view,
            width,
            height,
            effective_preserve,
            clear,
        )?;
        Self::release_frame_leases(engine, self.images.iter());
        if let (Some(started), Some(rendering)) = (started, rendering) {
            let scene_metrics: progpu_native_sys::progpu::progpu_native_scene_metrics = unsafe { std::mem::zeroed() };
            crate::perf::scene(stream_bytes, rendering - started, &scene_metrics, rendering.elapsed(), &frame_metrics);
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

/// The most textures the pool of a device keeps that nothing draws with.
const POOLED_TEXTURES: usize = 32;

/// Maximum aggregate pixel bytes kept in the pooled effect texture cache before evicting idle textures.
#[cfg(target_os = "emscripten")]
const POOLED_TEXTURE_MAX_BYTES: u64 = 32 * 1024 * 1024;
#[cfg(not(target_os = "emscripten"))]
const POOLED_TEXTURE_MAX_BYTES: u64 = 48 * 1024 * 1024;

/// The most scene builders the pool of a device keeps.
#[cfg(target_os = "emscripten")]
const POOLED_SCENES: usize = 2;
#[cfg(not(target_os = "emscripten"))]
const POOLED_SCENES: usize = 16;

/// Maximum aggregate inactive GPU bytes retained in the uploaded `ProGpuBitmap` VT-S3-FIFO cache
/// (strictly below GPUI's 64 MiB LRU pool on every platform: 32 MiB desktop / 16 MiB mobile /
/// 12 MiB browser, with one-hit forward scans capped at 25% = 8 / 4 / 3 MiB).
const BITMAP_CACHE_MAX_BYTES: u64 = crate::image_memory::INACTIVE_TOTAL_MAX_BYTES;

/// Cached GPU backing returned for a drawn `ProGpuBitmap`: either a packed sub-rectangle inside a
/// shared 2D shelf atlas page or a dedicated exact-size texture.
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

    /// Removes `id` from entries and policy, returning `true` if a GPU texture (dedicated texture
    /// or emptied atlas page) was destroyed.
    fn remove_entry(&mut self, id: u64) -> bool {
        self.policy.remove(id);
        let Some(entry) = self.entries.remove(&id) else {
            return false;
        };
        match entry.backing {
            CachedBacking::Atlas { slot, texture: _, pin: _ } => self.atlas.free(slot).is_some(),
            CachedBacking::Dedicated { texture: _ } => {
                self.dedicated_bytes = self.dedicated_bytes.saturating_sub(entry.bytes);
                true
            }
        }
    }

    /// Total live GPU bytes currently allocated for bitmap images (atlas pages + dedicated textures).
    #[allow(dead_code)]
    fn total_gpu_bytes(&self) -> u64 {
        self.atlas.total_bytes().saturating_add(self.dedicated_bytes)
    }
}

/// Cached exact-size standalone GPU textures for bitmaps sampled directly by WGSL effect graphs
/// (which require `[0, 1]^2` UV coordinates without atlas sub-rect offsets), keyed by `bitmap_id`.
struct EffectGraphBitmapEntry {
    version: i32,
    width: u32,
    height: u32,
    texture: Rc<GpuTexture>,
    last_used: u64,
}

/// The device of a backend context and the engine of its offscreen targets (layers, offscreen
/// frames, the content of effects): one engine renders them all, a scene at a time.
pub(crate) struct Gpu {
    device: Rc<ProGpuDevice>,
    /// The layer effects of the offscreen engine (declared first: dropped before the engine,
    /// which it also holds).
    effects: OnceCell<Option<Rc<LayerEffects>>>,
    /// LRU cache of compiled native WGSL effect graphs, cleared in `Drop` before `offscreen` so
    /// native handles are destroyed while the owning engine is still alive.
    effect_graphs: RefCell<crate::effect_graph::ProGpuEffectGraphCache>,
    offscreen: OnceCell<Option<Rc<ProGpuEngine>>>,
    /// Shared `BGRA8Unorm` engine reused across window targets and backing layers so resizing a
    /// window or opening the first Metal/swapchain target reuses prewarmed pipelines and glyph
    /// outlines.
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android", target_os = "emscripten"))]
    bgra_layer: OnceCell<Option<Rc<ProGpuEngine>>>,
    /// The textures of the effects, reused once nothing draws with them.
    textures: RefCell<Vec<Rc<GpuTexture>>>,
    /// Uploaded `ProGpuBitmap` GPU textures managed by 2D shelf atlas + VT-S3-FIFO eviction
    /// and deterministic 0-lag retirement on bitmap dispose/drop.
    bitmap_cache: RefCell<BitmapCache>,
    /// Standalone exact-size cached textures for WGSL effect graph bitmap inputs, keyed by
    /// `bitmap_id` and validated by `(version, width, height)`.
    effect_graph_bitmaps: RefCell<HashMap<u64, EffectGraphBitmapEntry>>,
    effect_graph_bitmap_tick: Cell<u64>,
    frame_index: Cell<u64>,
    frame_depth: Cell<u32>,
    pending_reclaim_polls: Cell<u8>,
    last_retired_bitmap_gen: Cell<u64>,
    /// The builders of the scenes of the content of effects, reused frame after frame (each
    /// keeps its scene on the engine).
    scenes: RefCell<Vec<SceneBuilder>>,
    /// GPU 3D scene pass cache (`Viewport3D`).
    scenes_3d: crate::scene3d::Scene3DPasses,
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // Destroy compiled native effect graphs while the offscreen engine and WebGPU device are
        // still alive.
        self.effect_graphs.get_mut().clear();
    }
}

impl Gpu {
    pub(crate) fn new(device: ProGpuDevice) -> Rc<Self> {
        Rc::new(Self {
            device: Rc::new(device),
            effects: OnceCell::new(),
            effect_graphs: RefCell::new(crate::effect_graph::ProGpuEffectGraphCache::default()),
            offscreen: OnceCell::new(),
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android", target_os = "emscripten"))]
            bgra_layer: OnceCell::new(),
            textures: RefCell::new(Vec::new()),
            bitmap_cache: RefCell::new(BitmapCache::new()),
            effect_graph_bitmaps: RefCell::new(HashMap::new()),
            effect_graph_bitmap_tick: Cell::new(0),
            frame_index: Cell::new(0),
            frame_depth: Cell::new(0),
            pending_reclaim_polls: Cell::new(0),
            last_retired_bitmap_gen: Cell::new(crate::bitmap::retired_bitmap_generation()),
            scenes: RefCell::new(Vec::new()),
            scenes_3d: crate::scene3d::Scene3DPasses::default(),
        })
    }

    /// LRU cache of compiled native WGSL effect graphs bound to this device's offscreen engine.
    pub(crate) fn effect_graphs(&self) -> &RefCell<crate::effect_graph::ProGpuEffectGraphCache> {
        &self.effect_graphs
    }

    /// The GPU 3D scene pass cache of this device (`Viewport3D`).
    pub(crate) fn scenes_3d(&self) -> &crate::scene3d::Scene3DPasses {
        &self.scenes_3d
    }

    /// Marks the beginning of a top-level (or nested) drawing context frame.
    pub(crate) fn begin_frame(&self) {
        let depth = self.frame_depth.get();
        if depth == 0 {
            self.frame_index.set(self.frame_index.get().wrapping_add(1));
        }
        self.frame_depth.set(depth.saturating_add(1));
        self.reclaim_retired_bitmaps();
    }

    /// Marks the end of a drawing context frame, enforcing active-protected VT-S3-FIFO eviction
    /// once the outermost frame completes and its `Recording` has dropped its texture refs.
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
        } else {
            self.device.poll_nonblocking();
        }
    }

    fn note_gpu_reclaim(&self) {
        self.pending_reclaim_polls.set(self.pending_reclaim_polls.get().max(4));
        self.device.poll_nonblocking();
    }

    /// Advances deferred non-blocking WebGPU polls after texture destruction so VRAM returns to
    /// the OS promptly even when the UI becomes idle immediately after scrolling.
    pub(crate) fn poll_pending_reclaim(&self) -> bool {
        let remaining = self.pending_reclaim_polls.get();
        if remaining == 0 {
            return false;
        }
        self.pending_reclaim_polls.set(remaining - 1);
        self.device.poll_nonblocking();
        remaining > 1
    }

    /// Deterministically evicts GPU textures belonging to `ProGpuBitmap` instances that have been
    /// disposed or dropped since the last check.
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
                // Ring overflowed past our cursor: drop all unpinned entries so retired bitmaps
                // cannot remain pinned indefinitely.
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
                for id in &retired {
                    if cache.entries.get(id).is_some_and(|e| !e.is_pinned()) {
                        destroyed_any |= cache.remove_entry(*id);
                    }
                }
            }
        }
        {
            let mut eg = self.effect_graph_bitmaps.borrow_mut();
            if overflowed {
                let before = eg.len();
                eg.retain(|_, entry| Rc::strong_count(&entry.texture) > 1);
                destroyed_any |= eg.len() < before;
            } else {
                for id in retired {
                    if eg.get(&id).is_some_and(|e| Rc::strong_count(&e.texture) == 1) {
                        eg.remove(&id);
                        destroyed_any = true;
                    }
                }
            }
        }
        if destroyed_any {
            self.note_gpu_reclaim();
        }
    }

    /// Trims cached GPU textures, pools, and engine scratch buffers at `level`.
    pub(crate) fn trim_memory(&self, level: ferroui_rendering_contracts::platform::MemoryTrimLevel) {
        use ferroui_rendering_contracts::platform::MemoryTrimLevel;
        self.reclaim_retired_bitmaps();
        crate::shared_frame::release_retired();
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
                // Release retained engine texture-view bindings first so destroyed textures can
                // reclaim VRAM immediately on the next poll.
                if let Some(Some(engine)) = self.offscreen.get() {
                    let _ = engine.bind_external_images(&[]);
                }
                #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android", target_os = "emscripten"))]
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
                self.effect_graph_bitmaps
                    .borrow_mut()
                    .retain(|_, entry| Rc::strong_count(&entry.texture) > 1);
                self.textures.borrow_mut().retain(|texture| Rc::strong_count(texture) > 1);
                self.scenes.borrow_mut().clear();
                crate::font::FontCatalog::trim_cached_glyphs();
                if let Some(Some(effects)) = self.effects.get() {
                    effects.trim_images(true);
                }
                if matches!(level, MemoryTrimLevel::Critical) {
                    self.effect_graphs.borrow_mut().clear();
                }
                if let Some(Some(engine)) = self.offscreen.get() {
                    engine.trim_memory();
                }
                #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android", target_os = "emscripten"))]
                if let Some(Some(engine)) = self.bgra_layer.get() {
                    engine.trim_memory();
                }
                self.device.trim_readback_staging();
                self.note_gpu_reclaim();
            }
        }
        self.device.poll_nonblocking();
    }

    /// Returns a standalone exact-size GPU texture cached by `(bitmap_id, version)` for WGSL
    /// effect graph inputs (avoiding per-frame re-uploads while keeping full `[0, 1]^2` UVs).
    pub(crate) fn cached_effect_graph_bitmap_texture(
        &self,
        bitmap_id: u64,
        version: i32,
        width: u32,
        height: u32,
        bgra: bool,
        with_pixels: impl FnOnce(&mut dyn FnMut(&[u8])),
    ) -> Rc<GpuTexture> {
        const MAX_EG_BITMAPS: usize = 64;
        self.reclaim_retired_bitmaps();
        let tick = self.effect_graph_bitmap_tick.get().wrapping_add(1);
        self.effect_graph_bitmap_tick.set(tick);
        let mut reuse_tex: Option<Rc<GpuTexture>> = None;
        {
            let mut map = self.effect_graph_bitmaps.borrow_mut();
            if let Some(entry) = map.get_mut(&bitmap_id) {
                if entry.version == version && entry.width == width && entry.height == height {
                    entry.last_used = tick;
                    return entry.texture.clone();
                }
                if entry.width == width
                    && entry.height == height
                    && Rc::strong_count(&entry.texture) == 1
                {
                    reuse_tex = Some(entry.texture.clone());
                }
            }
        }
        let tex = reuse_tex.unwrap_or_else(|| GpuTexture::new_with_format(&self.device, width, height, WGPUTextureFormat_RGBA8Unorm));
        {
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
        }
        let mut map = self.effect_graph_bitmaps.borrow_mut();
        while map.len() >= MAX_EG_BITMAPS {
            let victim = map
                .iter()
                .filter(|(_, e)| Rc::strong_count(&e.texture) == 1)
                .min_by_key(|(_, e)| e.last_used)
                .map(|(&k, _)| k);
            if let Some(k) = victim {
                map.remove(&k);
            } else {
                break;
            }
        }
        map.insert(
            bitmap_id,
            EffectGraphBitmapEntry {
                version,
                width,
                height,
                texture: tex.clone(),
                last_used: tick,
            },
        );
        tex
    }

    /// Returns a cached GPU image backing (atlas tile or dedicated texture) for
    /// `(bitmap_id, version)`, uploading pixels on first use or after the bitmap version changes.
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
            // For a mutated dedicated texture of unchanged dimensions that nothing else pins,
            // reuse the existing GPU texture allocation in place.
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
            // Evict any stale previous version of this bitmap before allocating a new slot.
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

        // Dedicated exact-size texture (> 512px or mutable WriteableBitmap).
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

    /// Snapshot of currently allocated bitmap GPU memory bytes (atlas pages + dedicated textures)
    /// for diagnostics and benchmarks.
    #[cfg(test)]
    pub(crate) fn bitmap_cache_gpu_bytes(&self) -> u64 {
        self.bitmap_cache.borrow().total_gpu_bytes()
    }

    /// Number of resident cached bitmap entries on this GPU.
    #[cfg(test)]
    pub(crate) fn bitmap_cache_entry_count(&self) -> usize {
        self.bitmap_cache.borrow().entries.len()
    }

    /// Converts an external single-plane media frame texture (BGRA8 or RGBA8) into a pooled
    /// premultiplied `RGBA8Unorm` texture of exact size `(source.width(), source.height())` via a
    /// single GPU pass (handling Rec.709→sRGB, bottom-up flip, and opaque alpha).
    pub(crate) fn convert_frame_texture(
        &self,
        source: &GpuTexture,
        rec709: bool,
        bottom_up: bool,
        opaque: bool,
    ) -> Option<Rc<GpuTexture>> {
        self.convert_frame_texture_oriented(
            source,
            source.width(),
            source.height(),
            [0.0, 0.0, source.width() as f32, source.height() as f32],
            rec709,
            bottom_up,
            opaque,
            0,
        )
    }

    /// Converts a single-plane media frame texture honoring visible crop, rotation, mirror, and flip.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn convert_frame_texture_oriented(
        &self,
        source: &GpuTexture,
        out_width: u32,
        out_height: u32,
        visible: [f32; 4],
        rec709: bool,
        bottom_up: bool,
        opaque: bool,
        orient_packed: u32,
    ) -> Option<Rc<GpuTexture>> {
        let effects = self.effects()?;
        let output = self.texture_of_size(out_width.max(1), out_height.max(1));
        if !effects.frame_conversion_oriented(
            &output,
            source,
            out_width.max(1),
            out_height.max(1),
            visible,
            rec709,
            bottom_up,
            opaque,
            orient_packed,
        ) {
            return None;
        }
        output.changed();
        Some(output)
    }

    /// Converts a two-plane NV12 media frame (`luma` `R8Unorm` + `chroma` `RG8Unorm`) into a
    /// pooled opaque `RGBA8Unorm` texture via a single GPU pass (BT.709 full or limited range,
    /// bottom-up flip, BT.1886 Rec.709→sRGB).
    #[allow(dead_code)]
    pub(crate) fn convert_nv12_texture(
        &self,
        luma: &GpuTexture,
        chroma: &GpuTexture,
        limited_range: bool,
        bottom_up: bool,
    ) -> Option<Rc<GpuTexture>> {
        self.convert_nv12_texture_oriented(
            luma,
            chroma,
            luma.width(),
            luma.height(),
            [0.0, 0.0, luma.width() as f32, luma.height() as f32],
            limited_range,
            bottom_up,
            0,
        )
    }

    /// Converts a two-plane NV12 media frame honoring visible crop, rotation, mirror, and flip.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn convert_nv12_texture_oriented(
        &self,
        luma: &GpuTexture,
        chroma: &GpuTexture,
        out_width: u32,
        out_height: u32,
        visible: [f32; 4],
        limited_range: bool,
        bottom_up: bool,
        orient_packed: u32,
    ) -> Option<Rc<GpuTexture>> {
        let effects = self.effects()?;
        let output = self.texture_of_size(out_width.max(1), out_height.max(1));
        if !effects.nv12_conversion_oriented(
            &output,
            luma,
            chroma,
            out_width.max(1),
            out_height.max(1),
            visible,
            limited_range,
            bottom_up,
            orient_packed,
        ) {
            return None;
        }
        output.changed();
        Some(output)
    }

    /// Converts a two-plane 10-bit P010 media frame (`luma` `R16Unorm` + `chroma` `RG16Unorm`)
    /// into a pooled opaque `RGBA8Unorm` texture using true 10-bit P010 constants and BT.2020
    /// ST.2084 PQ tone mapping (or BT.709).
    #[allow(dead_code)]
    pub(crate) fn convert_p010_texture(
        &self,
        luma: &GpuTexture,
        chroma: &GpuTexture,
        limited_range: bool,
        bt2020_pq: bool,
        bottom_up: bool,
    ) -> Option<Rc<GpuTexture>> {
        self.convert_p010_texture_oriented(
            luma,
            chroma,
            luma.width(),
            luma.height(),
            [0.0, 0.0, luma.width() as f32, luma.height() as f32],
            limited_range,
            bt2020_pq,
            bottom_up,
            0,
            0.0,
        )
    }

    /// Converts a two-plane 10-bit P010 media frame honoring visible crop, rotation, mirror, flip,
    /// BT.2020 PQ tone mapping, and optional HDR mastering MaxCLL nits.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn convert_p010_texture_oriented(
        &self,
        luma: &GpuTexture,
        chroma: &GpuTexture,
        out_width: u32,
        out_height: u32,
        visible: [f32; 4],
        limited_range: bool,
        bt2020_pq: bool,
        bottom_up: bool,
        orient_packed: u32,
        max_cll_nits: f32,
    ) -> Option<Rc<GpuTexture>> {
        let effects = self.effects()?;
        let output = self.texture_of_size(out_width.max(1), out_height.max(1));
        if !effects.p010_conversion_oriented(
            &output,
            luma,
            chroma,
            out_width.max(1),
            out_height.max(1),
            visible,
            limited_range,
            bt2020_pq,
            bottom_up,
            orient_packed,
            max_cll_nits,
        ) {
            return None;
        }
        output.changed();
        Some(output)
    }

    /// The layer effects of the offscreen engine, made at the first use.
    pub(crate) fn effects(&self) -> Option<&Rc<LayerEffects>> {
        self.effects.get_or_init(|| self.offscreen().cloned().and_then(LayerEffects::new).map(Rc::new)).as_ref()
    }

    /// A texture of the pool of at least `width` by `height` pixels (rounded up to multiples of
    /// 32, so that an area that moves by a pixel takes the same texture) that nothing draws
    /// with. It goes back to the pool when its last holder drops it.
    pub(crate) fn pooled_texture(&self, width: u32, height: u32) -> Rc<GpuTexture> {
        let (width, height) = (width.max(1).div_ceil(32) * 32, height.max(1).div_ceil(32) * 32);
        self.texture_of_size(width, height)
    }

    /// A texture of the pool matching `format` (`BGRA8` or `RGBA8`) rounded up to 32-px multiples.
    #[cfg(target_os = "emscripten")]
    pub(crate) fn pooled_texture_with_format(&self, width: u32, height: u32, format: TargetFormat) -> Rc<GpuTexture> {
        let (width, height) = (width.max(1).div_ceil(32) * 32, height.max(1).div_ceil(32) * 32);
        self.texture_of_size_with_format(width, height, format)
    }

    /// A texture of the pool of exactly `width` by `height` pixels (`RGBA8Unorm`) that nothing draws with.
    pub(crate) fn texture_of_size(&self, width: u32, height: u32) -> Rc<GpuTexture> {
        self.texture_of_size_with_wgpu_format(width, height, WGPUTextureFormat_RGBA8Unorm)
    }

    /// A texture of the pool of exact `width` by `height` and [`TargetFormat`].
    #[cfg(target_os = "emscripten")]
    pub(crate) fn texture_of_size_with_format(&self, width: u32, height: u32, format: TargetFormat) -> Rc<GpuTexture> {
        self.texture_of_size_with_wgpu_format(width, height, format.texture_format())
    }

    /// A texture of the pool of exact `width` by `height` and `WGPUTextureFormat` (`RGBA8Unorm`,
    /// `BGRA8Unorm`, `RGBA16Float`, `RGB10A2Unorm`, etc.).
    pub(crate) fn texture_of_size_with_wgpu_format(
        &self,
        width: u32,
        height: u32,
        wgpu_format: WGPUTextureFormat,
    ) -> Rc<GpuTexture> {
        let (width, height) = (width.max(1), height.max(1));
        let bpp = |fmt: WGPUTextureFormat| -> u64 {
            if fmt == WGPUTextureFormat_RGBA16Float { 8 } else { 4 }
        };
        let mut textures = self.textures.borrow_mut();
        let free = |texture: &Rc<GpuTexture>| Rc::strong_count(texture) == 1;
        if let Some(texture) = textures.iter().find(|texture| {
            free(texture)
                && texture.format == wgpu_format
                && texture.width() == width
                && texture.height() == height
        }) {
            return texture.clone();
        }
        let tex_bytes = |texture: &Rc<GpuTexture>| {
            u64::from(texture.width()) * u64::from(texture.height()) * bpp(texture.format)
        };
        let new_bytes = u64::from(width) * u64::from(height) * bpp(wgpu_format);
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
        let texture = GpuTexture::new_with_format(&self.device, width, height, wgpu_format);
        textures.push(texture.clone());
        texture
    }

    /// A scene builder of the pool, or a new one.
    pub(crate) fn take_scene(&self) -> SceneBuilder {
        self.scenes.borrow_mut().pop().unwrap_or_default()
    }

    /// Gives a scene builder back to the pool.
    pub(crate) fn return_scene(&self, mut scene: SceneBuilder) {
        let mut scenes = self.scenes.borrow_mut();
        if scenes.len() < POOLED_SCENES {
            #[cfg(target_os = "emscripten")]
            scene.trim_pooled();
            let _ = &mut scene;
            scenes.push(scene);
        }
    }

    pub(crate) fn device(&self) -> &Rc<ProGpuDevice> {
        &self.device
    }

    /// An engine of the device for targets of `format`, or `None` (with a logged failure) when
    /// the engine refuses the device.
    pub(crate) fn engine(&self, format: TargetFormat) -> Option<Rc<ProGpuEngine>> {
        match ProGpuEngine::new(&self.device, format) {
            Ok(engine) => Some(Rc::new(engine)),
            Err(error) => {
                notes::failure(&format!("no engine for the targets of {format:?}: {error}"));
                None
            }
        }
    }

    /// The engine of the offscreen targets (`RGBA8Unorm`), created at the first use.
    pub(crate) fn offscreen(&self) -> Option<&Rc<ProGpuEngine>> {
        self.offscreen.get_or_init(|| self.engine(TargetFormat::Rgba8)).as_ref()
    }

    /// True when the `RGBA8Unorm` offscreen engine has already been lazily created.
    #[cfg(target_os = "emscripten")]
    pub(crate) fn has_offscreen(&self) -> bool {
        self.offscreen.get().is_some_and(Option::is_some)
    }

    /// The shared `BGRA8Unorm` engine for window targets and backing layers, created once per
    /// device so prewarmed pipelines and registered glyph outlines are reused across resizes.
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android", target_os = "emscripten"))]
    pub(crate) fn bgra_layer(&self) -> Option<&Rc<ProGpuEngine>> {
        self.bgra_layer.get_or_init(|| self.engine(TargetFormat::Bgra8)).as_ref()
    }

    /// Shared engine for `format` (`offscreen()` for `RGBA8`/HDR, `bgra_layer()` for `BGRA8`).
    #[cfg(target_os = "emscripten")]
    pub(crate) fn engine_for_format(&self, format: TargetFormat) -> Option<&Rc<ProGpuEngine>> {
        match format {
            TargetFormat::Rgba8 | TargetFormat::Rgba16Float | TargetFormat::Rgb10A2Unorm => self.offscreen(),
            TargetFormat::Bgra8 => self.bgra_layer(),
        }
    }
}

ferroui_rendering_contracts::ferro_thread_local! {
    static DEFAULT: RefCell<Option<Option<Rc<Gpu>>>> = const { RefCell::new(None) };
}

/// The device on the default adapter for the calling thread: what renders the bitmaps that are
/// drawn into outside a backend context (render-target bitmaps keep their pixels in memory, so
/// their device is of no consequence to who reads them).
pub(crate) fn default_gpu() -> Option<Rc<Gpu>> {
    DEFAULT.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| match ProGpuDevice::new() {
                Ok(device) => Some(Gpu::new(device)),
                Err(error) => {
                    notes::note_once("no-device", &format!("no WebGPU device, nothing is drawn: {error}"));
                    None
                }
            })
            .clone()
    })
}
