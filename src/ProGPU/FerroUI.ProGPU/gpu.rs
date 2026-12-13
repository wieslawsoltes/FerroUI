//! The GPU objects the parts of a backend context share: the device, the engine of the offscreen
//! targets, the textures and the rendering of a recorded scene.

use crate::device::{ExternalImage, ProGpuDevice, ProGpuEngine, TargetFormat};
use crate::effects::LayerEffects;
#[cfg(any(target_os = "macos", target_os = "ios", test))]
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

/// A texture of `RGBA8Unorm` of the device (premultiplied content) with its view: the content of
/// a layer or of an offscreen frame. Scenes of the same device sample it as an external image.
pub(crate) struct GpuTexture {
    id: u64,
    device: Rc<ProGpuDevice>,
    texture: WGPUTexture,
    view: WGPUTextureView,
    width: u32,
    height: u32,
    #[cfg(target_os = "emscripten")]
    format: WGPUTextureFormat,
    version: Cell<u64>,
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
            #[cfg(target_os = "emscripten")]
            format: WGPUTextureFormat_RGBA8Unorm,
            version: Cell::new(1),
        })
    }

    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "emscripten"))]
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
            #[cfg(target_os = "emscripten")]
            format,
            version: Cell::new(1),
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
            #[cfg(target_os = "emscripten")]
            format: WGPUTextureFormat_RGBA8Unorm,
            version: Cell::new(1),
        })
    }

    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "emscripten", test))]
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
}

impl Drop for GpuTexture {
    fn drop(&mut self) {
        // SAFETY: the texture and its view were made on `device` for this value, which owns them
        // and is dropped here.
        unsafe { self.device.release_texture(self.texture, self.view) };
    }
}

/// A texture a recorded scene samples: the identity of its resource in the scene and the texture,
/// kept alive until the frame is rendered.
pub(crate) struct SampledTexture {
    pub(crate) texture: Rc<GpuTexture>,
    pub(crate) resource_id: u64,
    pub(crate) generation: u64,
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) type RenderAndCopyCallback =
    Box<dyn FnOnce(WGPUTexture, Option<WGPUTextureView>, u32, u32) -> Box<dyn FnOnce()>>;

/// Direct present strategy passed from `ProGpuPipelinedLayer::blit_replacing` into `MetalRenderTarget`.
#[cfg(any(target_os = "macos", target_os = "ios"))]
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
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    pub(crate) groups: Option<GroupFrame>,
    /// Full-viewport clear colour when the first command cleared the entire target, allowing the
    /// render pass to use `WGPULoadOp_Clear` instead of a fullscreen clear draw.
    pub(crate) frame_clear: Option<progpu_native_sys::progpu::progpu_native_color>,
    /// True when the recorded scene uses spatial layer effects or non-SourceOver compositing
    /// blends that cannot be split independently across horizontal parallel render bands.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub(crate) has_effects: bool,
    /// Direct layer-to-drawable present blit requested by `ProGpuPipelinedLayer::blit_replacing`.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub(crate) present_blit: Option<PresentBlit>,
    /// Direct layer-to-swapchain present blit requested by `ProGpuLayer::blit_replacing`
    /// on browser WebGPU targets whose backing layer matches the swapchain format.
    #[cfg(target_os = "emscripten")]
    pub(crate) browser_present_copy: Option<BrowserPresentBlit>,
}

impl Recording {
    /// Renders the recording into `view` from the groups of `tree` when it was recorded as
    /// groups, the whole scene otherwise (as [`render`](Self::render), without `preserve`).
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    pub(crate) fn render_whole(&mut self, engine: &ProGpuEngine, view: WGPUTextureView, width: u32, height: u32, tree: &mut GroupTree) -> Result<(), String> {
        let Some(frame) = &self.groups else {
            tree.not_drawn();
            return self.render(engine, view, width, height, false);
        };
        if let Some(error) = self.error {
            tree.not_drawn();
            return Err(error.to_string());
        }
        if frame.unsupported {
            crate::perf::groups_drawn_apart();
            return crate::groups::render_pieces(tree, frame, engine, view, width, height);
        }
        let started = crate::perf::enabled().then(Instant::now);
        let counts = crate::groups::render_groups(tree, frame, engine, view, width, height)?;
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
        let (scene_id, generation) = (self.scene.scene_id(), self.scene.generation());
        let stream = self.scene.build().map_err(|error| error.to_string())?;
        let stream_bytes = stream.len();
        let started = crate::perf::enabled().then(Instant::now);
        // The table of the engine is ordered by the identifiers of the resources.
        let mut images: Vec<ExternalImage> = self
            .images
            .iter()
            .map(|image| ExternalImage {
                resource_id: image.resource_id,
                generation: image.generation,
                view: image.texture.view(),
                width: image.texture.width(),
                height: image.texture.height(),
            })
            .collect();
        images.sort_by_key(|image| image.resource_id);
        engine.bind_external_images(&images)?;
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

/// Maximum cached GPU textures for immutable/versioned `ProGpuBitmap` instances.
const CACHED_BITMAP_TEXTURES: usize = 128;

/// The device of a backend context and the engine of its offscreen targets (layers, offscreen
/// frames, the content of effects): one engine renders them all, a scene at a time.
pub(crate) struct Gpu {
    device: Rc<ProGpuDevice>,
    /// The layer effects of the offscreen engine (declared first: dropped before the engine,
    /// which it also holds).
    effects: OnceCell<Option<Rc<LayerEffects>>>,
    offscreen: OnceCell<Option<Rc<ProGpuEngine>>>,
    /// Shared `BGRA8Unorm` engine reused across window targets and backing layers so resizing a
    /// window or opening the first Metal/swapchain target reuses prewarmed pipelines and glyph
    /// outlines.
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android", target_os = "emscripten"))]
    bgra_layer: OnceCell<Option<Rc<ProGpuEngine>>>,
    /// The textures of the effects, reused once nothing draws with them.
    textures: RefCell<Vec<Rc<GpuTexture>>>,
    /// Uploaded `ProGpuBitmap` GPU textures cached by `(bitmap_id, version)` so bitmaps are
    /// sampled as zero-copy external images instead of re-copied into every scene stream.
    bitmap_textures: RefCell<HashMap<u64, (i32, Rc<GpuTexture>)>>,
    /// The builders of the scenes of the content of effects, reused frame after frame (each
    /// keeps its scene on the engine).
    scenes: RefCell<Vec<SceneBuilder>>,
    /// GPU 3D scene pass cache (`Viewport3D`).
    scenes_3d: crate::scene3d::Scene3DPasses,
}

impl Gpu {
    pub(crate) fn new(device: ProGpuDevice) -> Rc<Self> {
        Rc::new(Self {
            device: Rc::new(device),
            effects: OnceCell::new(),
            offscreen: OnceCell::new(),
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows, target_os = "android", target_os = "emscripten"))]
            bgra_layer: OnceCell::new(),
            textures: RefCell::new(Vec::new()),
            bitmap_textures: RefCell::new(HashMap::new()),
            scenes: RefCell::new(Vec::new()),
            scenes_3d: crate::scene3d::Scene3DPasses::default(),
        })
    }

    /// The GPU 3D scene pass cache of this device (`Viewport3D`).
    pub(crate) fn scenes_3d(&self) -> &crate::scene3d::Scene3DPasses {
        &self.scenes_3d
    }

    /// Returns a cached GPU texture for `(bitmap_id, version)`, uploading pixels on first use or
    /// after the bitmap version changes.
    pub(crate) fn cached_bitmap_texture(
        &self,
        bitmap_id: u64,
        version: i32,
        width: u32,
        height: u32,
        bgra: bool,
        with_pixels: impl FnOnce(&mut dyn FnMut(&[u8])),
    ) -> Rc<GpuTexture> {
        let mut reused: Option<Rc<GpuTexture>> = None;
        {
            let cache = self.bitmap_textures.borrow();
            if let Some((cached_ver, tex)) = cache.get(&bitmap_id) {
                if tex.width() == width && tex.height() == height {
                    if *cached_ver == version {
                        return tex.clone();
                    }
                    if Rc::strong_count(tex) == 1 {
                        reused = Some(tex.clone());
                    }
                }
            }
        }
        let tex = reused.unwrap_or_else(|| GpuTexture::new(&self.device, width, height));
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
        let mut cache = self.bitmap_textures.borrow_mut();
        if cache.len() >= CACHED_BITMAP_TEXTURES && !cache.contains_key(&bitmap_id) {
            cache.retain(|_, (_, existing)| Rc::strong_count(existing) > 1);
            if cache.len() >= CACHED_BITMAP_TEXTURES {
                cache.clear();
            }
        }
        cache.insert(bitmap_id, (version, tex.clone()));
        tex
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
        let effects = self.effects()?;
        let output = self.texture_of_size(source.width(), source.height());
        if !effects.frame_conversion(&output, source, source.width(), source.height(), rec709, bottom_up, opaque) {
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
        let effects = self.effects()?;
        let output = self.texture_of_size(luma.width(), luma.height());
        if !effects.nv12_conversion(&output, luma, chroma, luma.width(), luma.height(), limited_range, bottom_up) {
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

    /// A texture of the pool of exactly `width` by `height` pixels that nothing draws with.
    pub(crate) fn texture_of_size(&self, width: u32, height: u32) -> Rc<GpuTexture> {
        #[cfg(target_os = "emscripten")]
        {
            self.texture_of_size_with_format(width, height, TargetFormat::Rgba8)
        }
        #[cfg(not(target_os = "emscripten"))]
        {
            let mut textures = self.textures.borrow_mut();
            let free = |texture: &Rc<GpuTexture>| Rc::strong_count(texture) == 1;
            if let Some(texture) = textures.iter().find(|texture| free(texture) && texture.width() == width && texture.height() == height) {
                return texture.clone();
            }
            let tex_bytes = |texture: &Rc<GpuTexture>| u64::from(texture.width()) * u64::from(texture.height()) * 4;
            let new_bytes = u64::from(width.max(1)) * u64::from(height.max(1)) * 4;
            let mut total_bytes: u64 = textures.iter().map(tex_bytes).sum();
            // Textures of other sizes nothing draws with make room, the oldest first.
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
    }

    /// A texture of the pool of exact `width` by `height` and `format` (`BGRA8` or `RGBA8`).
    #[cfg(target_os = "emscripten")]
    pub(crate) fn texture_of_size_with_format(&self, width: u32, height: u32, format: TargetFormat) -> Rc<GpuTexture> {
        let wgpu_format = match format {
            TargetFormat::Rgba8 => WGPUTextureFormat_RGBA8Unorm,
            TargetFormat::Bgra8 => WGPUTextureFormat_BGRA8Unorm,
        };
        let mut textures = self.textures.borrow_mut();
        let free = |texture: &Rc<GpuTexture>| Rc::strong_count(texture) == 1;
        if let Some(texture) = textures
            .iter()
            .find(|texture| free(texture) && texture.format == wgpu_format && texture.width() == width && texture.height() == height)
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

    /// Shared engine for `format` (`offscreen()` for `RGBA8`, `bgra_layer()` for `BGRA8`).
    #[cfg(target_os = "emscripten")]
    pub(crate) fn engine_for_format(&self, format: TargetFormat) -> Option<&Rc<ProGpuEngine>> {
        match format {
            TargetFormat::Rgba8 => self.offscreen(),
            TargetFormat::Bgra8 => self.bgra_layer(),
        }
    }
}

ferroui_base::ferro_thread_local! {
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
