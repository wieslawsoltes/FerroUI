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
}

impl Drop for GpuTexture {
    fn drop(&mut self) {
        self.texture.destroy();
    }
}

/// A texture sampled by a recorded scene as an external same-device image.
pub(crate) struct SampledTexture {
    pub(crate) texture: Rc<GpuTexture>,
    pub(crate) resource_id: u64,
    pub(crate) generation: u64,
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
                view: image.texture.view().clone(),
                width: image.texture.width(),
                height: image.texture.height(),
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

const BITMAP_CACHE_MAX_BYTES: u64 = crate::cache_budget::MAX_INACTIVE_IMAGE_ATLAS_BYTES;

struct CachedBitmap {
    version: i32,
    texture: Rc<GpuTexture>,
    bytes: u64,
    last_used_tick: u64,
    standalone: bool,
}

/// Device, shared engines, texture pool, bitmap texture cache, layer effects, and 3D passes.
pub(crate) struct Gpu {
    device: Rc<ProGpuDevice>,
    effects: OnceCell<Option<Rc<LayerEffects>>>,
    offscreen: OnceCell<Option<Rc<ProGpuEngine>>>,
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android"))]
    bgra_layer: OnceCell<Option<Rc<ProGpuEngine>>>,
    textures: RefCell<Vec<Rc<GpuTexture>>>,
    bitmap_textures: RefCell<HashMap<u64, CachedBitmap>>,
    bitmap_cache_bytes: Cell<u64>,
    bitmap_cache_tick: Cell<u64>,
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
            bitmap_textures: RefCell::new(HashMap::new()),
            bitmap_cache_bytes: Cell::new(0),
            bitmap_cache_tick: Cell::new(0),
            last_retired_bitmap_gen: Cell::new(crate::bitmap::retired_bitmap_generation()),
            scenes: RefCell::new(Vec::new()),
            scenes_3d: crate::scene3d::Scene3DPasses::default(),
        })
    }

    pub(crate) fn scenes_3d(&self) -> &crate::scene3d::Scene3DPasses {
        &self.scenes_3d
    }

    pub(crate) fn reclaim_retired_bitmaps(&self) {
        let mut last = self.last_retired_bitmap_gen.get();
        let mut retired = Vec::new();
        let overflowed = crate::bitmap::collect_retired_bitmap_ids(&mut last, &mut retired);
        self.last_retired_bitmap_gen.set(last);
        if !overflowed && retired.is_empty() {
            return;
        }
        let mut freed_any = false;
        {
            let mut cache = self.bitmap_textures.borrow_mut();
            if overflowed {
                cache.retain(|_, entry| {
                    if Rc::strong_count(&entry.texture) > 1 {
                        true
                    } else {
                        self.bitmap_cache_bytes
                            .set(self.bitmap_cache_bytes.get().saturating_sub(entry.bytes));
                        freed_any = true;
                        false
                    }
                });
            } else {
                for id in retired {
                    if let Some(entry) = cache.remove(&id) {
                        self.bitmap_cache_bytes
                            .set(self.bitmap_cache_bytes.get().saturating_sub(entry.bytes));
                        freed_any = true;
                    }
                }
            }
        }
        if freed_any {
            self.device.poll_nonblocking();
        }
    }

    fn evict_bitmap_cache_over_budget(&self, incoming_bytes: u64) {
        let mut total = self.bitmap_cache_bytes.get();
        if total.saturating_add(incoming_bytes) <= BITMAP_CACHE_MAX_BYTES {
            return;
        }
        let mut cache = self.bitmap_textures.borrow_mut();
        let mut idle: Vec<(u64, u64)> = cache
            .iter()
            .filter(|(_, entry)| Rc::strong_count(&entry.texture) == 1)
            .map(|(&id, entry)| (entry.last_used_tick, id))
            .collect();
        idle.sort_unstable_by_key(|&(tick, _)| tick);
        for (_, id) in idle {
            if total.saturating_add(incoming_bytes) <= BITMAP_CACHE_MAX_BYTES {
                break;
            }
            if let Some(removed) = cache.remove(&id) {
                total = total.saturating_sub(removed.bytes);
            }
        }
        self.bitmap_cache_bytes.set(total);
    }

    pub(crate) fn trim_memory(&self, level: ferroui_base::platform::MemoryTrimLevel) {
        use ferroui_base::platform::MemoryTrimLevel;
        self.reclaim_retired_bitmaps();
        match level {
            MemoryTrimLevel::Idle => {
                let now_tick = self.bitmap_cache_tick.get();
                {
                    let mut cache = self.bitmap_textures.borrow_mut();
                    cache.retain(|_, entry| {
                        let inactive = Rc::strong_count(&entry.texture) == 1;
                        let evict_standalone = entry.standalone
                            && inactive
                            && now_tick.saturating_sub(entry.last_used_tick)
                                >= crate::cache_budget::IDLE_STANDALONE_AGE_TICKS;
                        if evict_standalone {
                            self.bitmap_cache_bytes
                                .set(self.bitmap_cache_bytes.get().saturating_sub(entry.bytes));
                            false
                        } else {
                            true
                        }
                    });
                }
                self.evict_bitmap_cache_over_budget(0);
                {
                    let mut scenes = self.scenes.borrow_mut();
                    if scenes.len() > crate::cache_budget::IDLE_KEPT_SCENES {
                        scenes.truncate(crate::cache_budget::IDLE_KEPT_SCENES);
                        scenes.shrink_to_fit();
                    }
                }
                if let Some(Some(effects)) = self.effects.get() {
                    effects.trim_images(false);
                }
            }
            MemoryTrimLevel::Background | MemoryTrimLevel::Critical => {
                {
                    let mut cache = self.bitmap_textures.borrow_mut();
                    cache.retain(|_, entry| {
                        if Rc::strong_count(&entry.texture) > 1 {
                            true
                        } else {
                            self.bitmap_cache_bytes
                                .set(self.bitmap_cache_bytes.get().saturating_sub(entry.bytes));
                            false
                        }
                    });
                }
                self.textures.borrow_mut().retain(|texture| Rc::strong_count(texture) > 1);
                self.scenes.borrow_mut().clear();
                self.scenes.borrow_mut().shrink_to_fit();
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
            }
        }
        self.device.poll_nonblocking();
    }

    pub(crate) fn cached_bitmap_texture(
        &self,
        bitmap_id: u64,
        version: i32,
        width: u32,
        height: u32,
        bgra: bool,
        with_pixels: impl FnOnce(&mut dyn FnMut(&[u8])),
    ) -> Rc<GpuTexture> {
        self.reclaim_retired_bitmaps();
        let tick = self.bitmap_cache_tick.get().wrapping_add(1);
        self.bitmap_cache_tick.set(tick);
        let mut reused: Option<Rc<GpuTexture>> = None;
        {
            let mut cache = self.bitmap_textures.borrow_mut();
            if let Some(entry) = cache.get_mut(&bitmap_id) {
                if entry.texture.width() == width && entry.texture.height() == height {
                    if entry.version == version {
                        entry.last_used_tick = tick;
                        return entry.texture.clone();
                    }
                    if Rc::strong_count(&entry.texture) == 1 {
                        reused = Some(entry.texture.clone());
                    }
                }
            }
        }
        let bytes = u64::from(width.max(1)) * u64::from(height.max(1)) * 4;
        if reused.is_none() {
            self.evict_bitmap_cache_over_budget(bytes);
        }
        let tex = reused.unwrap_or_else(|| GpuTexture::new_image(&self.device, width, height));
        with_pixels(&mut |pixels| {
            if bgra {
                let mut rgba = vec![0u8; pixels.len()];
                for (dst, src) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(pixels.as_chunks::<4>().0.iter()) {
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                    dst[3] = src[3];
                }
                tex.write(&rgba);
            } else {
                tex.write(pixels);
            }
        });
        let standalone = crate::cache_budget::is_standalone_image(width, height);
        let mut cache = self.bitmap_textures.borrow_mut();
        if let Some(old) = cache.insert(
            bitmap_id,
            CachedBitmap {
                version,
                texture: tex.clone(),
                bytes,
                last_used_tick: tick,
                standalone,
            },
        ) {
            self.bitmap_cache_bytes
                .set(self.bitmap_cache_bytes.get().saturating_sub(old.bytes));
        }
        self.bitmap_cache_bytes
            .set(self.bitmap_cache_bytes.get().saturating_add(bytes));
        tex
    }

    pub(crate) fn effects(&self) -> Option<&Rc<LayerEffects>> {
        self.effects
            .get_or_init(|| Some(Rc::new(LayerEffects::new(self.device.clone()))))
            .as_ref()
    }

    pub(crate) fn pooled_texture(&self, width: u32, height: u32) -> Rc<GpuTexture> {
        let (width, height) = (
            width.max(1).div_ceil(32) * 32,
            height.max(1).div_ceil(32) * 32,
        );
        self.texture_of_size(width, height)
    }

    pub(crate) fn texture_of_size(&self, width: u32, height: u32) -> Rc<GpuTexture> {
        let mut textures = self.textures.borrow_mut();
        let free = |texture: &Rc<GpuTexture>| Rc::strong_count(texture) == 1;
        if let Some(texture) = textures
            .iter()
            .find(|texture| free(texture) && texture.width() == width && texture.height() == height)
        {
            return texture.clone();
        }
        let tex_bytes = |texture: &Rc<GpuTexture>| u64::from(texture.width()) * u64::from(texture.height()) * 4;
        let new_bytes = u64::from(width.max(1)) * u64::from(height.max(1)) * 4;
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

ferroui_base::ferro_thread_local! {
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
