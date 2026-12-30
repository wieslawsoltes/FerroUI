use crate::scene::VelloScenePixelRect;
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context, Poll, Waker};

/// Why the GPU modes have no device to draw with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VelloWgpuDeviceError {
    /// What failed, in the words of `wgpu`.
    pub reason: String,
}

impl std::fmt::Display for VelloWgpuDeviceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "No graphics device for the GPU modes of the Vello backend: {}", self.reason)
    }
}

impl std::error::Error for VelloWgpuDeviceError {}

/// The `wgpu` device and queue the hybrid and the GPU mode draw with, and
/// what the renderers keep on that device between frames.
///
/// A device is either made by `wgpu` itself, without a surface
/// ([`VelloWgpuDevice::headless`]: tests, render target bitmaps and layers
/// of an application without a window on the GPU), or over the graphics
/// device of the platform (`gpu/metal`: the window of a desktop).
///
/// `wgpu::Device` and `wgpu::Queue` are `Send + Sync` on native targets, and
/// so is this type: the state of the renderers is behind a lock that is
/// held for the length of a render, so that two threads that render in turn
/// (the UI thread and the render thread under the compositor lock) or at
/// once (tests) use a renderer one after the other.
pub struct VelloWgpuDevice {
    adapter_info: wgpu::AdapterInfo,
    device: wgpu::Device,
    queue: wgpu::Queue,
    supports_compute: bool,
    lost: Arc<AtomicBool>,
    /// What a renderer keeps on this device (its pipelines, its atlases,
    /// the textures of images), by the type of the state.
    renderer_states: Mutex<HashMap<TypeId, Box<dyn Any + Send>>>,
    /// The completions of the frames of producers (video, cameras) that work submitted to the
    /// queue reads: each is completed by the queue once that work is done
    /// ([`release_frames_after_submitted_work`](Self::release_frames_after_submitted_work)).
    frame_reads: Mutex<Vec<ferroui_rendering_contracts::rendering::composition::frames::GpuCompletion>>,
    /// Reusable `MAP_READ | COPY_DST` staging buffer for [`read_texture`](Self::read_texture)
    /// so repeated GPU readbacks avoid per-call staging buffer allocation and driver teardown.
    readback_buffer: Mutex<Option<(wgpu::Buffer, u64)>>,
    /// Persistent `wgpu::PipelineCache` (Vulkan / DX12) backed by disk storage so repeated
    /// startups reuse compiled effect/blur/blit shader binaries without driver recompilation.
    pipeline_cache: Option<wgpu::PipelineCache>,
    #[cfg(not(target_arch = "wasm32"))]
    pipeline_cache_path: Option<std::path::PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    reclaim_generation: std::sync::atomic::AtomicU64,
    #[cfg(not(target_arch = "wasm32"))]
    reclaim_scheduled: AtomicBool,
}

#[cfg(not(target_arch = "wasm32"))]
fn pipeline_cache_path(info: &wgpu::AdapterInfo) -> Option<std::path::PathBuf> {
    let root = if let Some(dir) = std::env::var_os("FERROUI_SHADER_CACHE_DIR").filter(|v| !v.is_empty()) {
        std::path::PathBuf::from(dir)
    } else if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .map(|p| p.join("FerroUI").join("VelloPipelineCache"))?
    } else if cfg!(target_vendor = "apple") {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .map(|p| p.join("Library").join("Caches").join("FerroUI").join("VelloPipelineCache"))?
    } else if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        std::path::PathBuf::from(xdg).join("FerroUI").join("vello-pipeline-cache")
    } else {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .map(|p| p.join(".cache").join("FerroUI").join("vello-pipeline-cache"))?
    };
    let sanitize = |s: &str| -> String {
        s.chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .take(48)
            .collect()
    };
    let filename = format!(
        "vello_{:?}_{:04x}_{:04x}_{}.bin",
        info.backend,
        info.vendor,
        info.device,
        sanitize(&info.driver_info)
    );
    Some(root.join(filename))
}

#[cfg(not(target_arch = "wasm32"))]
fn open_pipeline_cache(
    device: &wgpu::Device,
    info: &wgpu::AdapterInfo,
) -> (Option<wgpu::PipelineCache>, Option<std::path::PathBuf>) {
    if !device.features().contains(wgpu::Features::PIPELINE_CACHE) {
        return (None, None);
    }
    let path = pipeline_cache_path(info);
    let data = path.as_ref().and_then(|p| std::fs::read(p).ok());
    // SAFETY: `wgpu` validates the serialized header/UUID against the current adapter and driver
    // and ignores corrupt or mismatched cache payloads when `fallback: true`.
    let cache = unsafe {
        device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
            label: Some("FerroUI Vello pipeline cache"),
            data: data.as_deref(),
            fallback: true,
        })
    };
    (Some(cache), path)
}

#[cfg(not(target_arch = "wasm32"))]
impl VelloWgpuDevice {
    /// Persists the adapter's compiled `wgpu::PipelineCache` binary archive atomically to disk
    /// so subsequent launches skip cold shader compilation (`#1667`).
    pub(crate) fn persist_pipeline_cache(&self) {
        if let (Some(cache), Some(path)) = (&self.pipeline_cache, &self.pipeline_cache_path) {
            if !self.is_lost() {
                if let Some(bytes) = cache.get_data() {
                    if bytes.is_empty() {
                        return;
                    }
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let tmp = path.with_extension(format!("bin.tmp.{}", std::process::id()));
                    if std::fs::write(&tmp, &bytes).is_ok() {
                        let _ = std::fs::rename(&tmp, path);
                    }
                }
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for VelloWgpuDevice {
    fn drop(&mut self) {
        self.persist_pipeline_cache();
    }
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<VelloWgpuDevice>();
};

/// The device made without a surface, once it was asked for, or why there
/// is none.
static HEADLESS: Mutex<Option<Result<Arc<VelloWgpuDevice>, VelloWgpuDeviceError>>> = Mutex::new(None);

/// The device of the platform graphics context that was created last: what
/// is drawn into memory (layers, render target bitmaps) while a window is
/// drawn on a device is drawn on the same device.
static PREFERRED: Mutex<Weak<VelloWgpuDevice>> = Mutex::new(Weak::new());

impl VelloWgpuDevice {
    /// Wraps a device and its queue.
    pub fn new(adapter: &wgpu::Adapter, device: wgpu::Device, queue: wgpu::Queue) -> Arc<Self> {
        #[cfg(target_vendor = "apple")]
        {
            let _ = ferroui_metal::install_default_metal_libraries();
        }
        let lost = Arc::new(AtomicBool::new(false));
        let flag = lost.clone();
        device.set_device_lost_callback(move |_reason, _message| flag.store(true, Ordering::SeqCst));

        // `vello` 0.11.0's full-compute pipeline (`VelloRenderingMode::Gpu`) binds up to 8 storage
        // buffers in a single compute stage. Software Vulkan 1.4 ICDs with
        // `maxFragmentCombinedOutputResources = 16` (Google VROOOM 0.1.0 under wgpu-hal 30) cap
        // `max_storage_buffers_per_shader_stage` at 6; guarding here keeps `VelloRenderingMode::Hybrid`
        // (`vello_gpu` 0.3.0) running cleanly on VROOOM without panicking in `vello::wgpu_engine`.
        let supports_compute =
            adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
                && device.limits().max_storage_buffers_per_shader_stage >= 8;
        let adapter_info = adapter.get_info();
        #[cfg(not(target_arch = "wasm32"))]
        let (pipeline_cache, pipeline_cache_path) = open_pipeline_cache(&device, &adapter_info);
        #[cfg(target_arch = "wasm32")]
        let pipeline_cache = None;

        Arc::new(Self {
            adapter_info,
            device,
            queue,
            supports_compute,
            lost,
            renderer_states: Mutex::new(HashMap::new()),
            frame_reads: Mutex::new(Vec::new()),
            readback_buffer: Mutex::new(None),
            pipeline_cache,
            #[cfg(not(target_arch = "wasm32"))]
            pipeline_cache_path,
            #[cfg(not(target_arch = "wasm32"))]
            reclaim_generation: std::sync::atomic::AtomicU64::new(0),
            #[cfg(not(target_arch = "wasm32"))]
            reclaim_scheduled: AtomicBool::new(false),
        })
    }

    /// The device `wgpu` makes on the default adapter of the machine,
    /// without a surface: one for the process, created when it is first
    /// asked for. A device that was lost is replaced.
    pub fn headless() -> Result<Arc<Self>, VelloWgpuDeviceError> {
        let mut headless = HEADLESS.lock().unwrap_or_else(|e| e.into_inner());

        match &*headless {
            Some(Ok(device)) if !device.is_lost() => return Ok(device.clone()),
            Some(Err(error)) => return Err(error.clone()),
            _ => {}
        }

        let created = Self::create_headless();
        *headless = Some(created.clone());
        created
    }

    fn create_headless() -> Result<Arc<Self>, VelloWgpuDeviceError> {
        #[cfg(target_vendor = "apple")]
        {
            let _ = ferroui_metal::install_default_metal_libraries();
        }
        let flags = if cfg!(target_vendor = "apple") {
            wgpu::InstanceFlags::STRICT_WEBGPU_COMPLIANCE
                | wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER
        } else {
            wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER
        };
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            flags,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        let adapters = block_on(instance.enumerate_adapters(wgpu::Backends::all()));
        let adapter = adapters
            .into_iter()
            .filter_map(|adapter| {
                let info = adapter.get_info();
                let key = rank_vello_wgpu_adapter(info.device_type, info.backend, &info.name, true)?;
                Some((key, adapter))
            })
            .min_by_key(|(key, _)| *key)
            .map(|(_, adapter)| adapter)
            .ok_or_else(|| VelloWgpuDeviceError { reason: "no adapter".to_string() })?;

        let (device, queue) = block_on(adapter.request_device(&device_descriptor(&adapter)))
            .map_err(|error| VelloWgpuDeviceError { reason: format!("the adapter gave no device ({error})") })?;

        Ok(Self::new(&adapter, device, queue))
    }

    /// The device scenes are drawn into memory with: the device of the
    /// platform graphics context when there is one, the headless device
    /// otherwise.
    pub fn shared() -> Result<Arc<Self>, VelloWgpuDeviceError> {
        let preferred = PREFERRED.lock().unwrap_or_else(|e| e.into_inner()).upgrade();

        match preferred {
            Some(device) if !device.is_lost() => Ok(device),
            _ => Self::headless(),
        }
    }

    /// Makes this device the one scenes are drawn into memory with, for as
    /// long as it lives.
    pub fn prefer(self: &Arc<Self>) {
        *PREFERRED.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(self);
    }

    /// The device.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Persistent pipeline cache of the device, when the adapter supports `PIPELINE_CACHE`.
    pub(crate) fn pipeline_cache(&self) -> Option<&wgpu::PipelineCache> {
        self.pipeline_cache.as_ref()
    }

    /// The queue of the device.
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// The adapter of the device: its name and its graphics API.
    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }

    /// Whether the device runs compute shaders, which the GPU mode needs
    /// and the hybrid mode does not.
    pub fn supports_compute(&self) -> bool {
        self.supports_compute
    }

    /// Whether the device was lost. A lost device draws nothing: its
    /// context is recreated by the compositor.
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::SeqCst)
    }

    /// Marks the device as lost; what `wgpu` itself reports arrives through
    /// its callback.
    pub fn mark_lost(&self) {
        self.lost.store(true, Ordering::SeqCst);
    }

    /// Completes `completion` (which retains the frames of producers that the work submitted
    /// last reads) once the queue has done the work submitted to it so far: the producers get
    /// their storage back then, and not before. Nothing waits: the callback of the queue runs
    /// when the device is polled ([`poll_frame_reads`](Self::poll_frame_reads)) or submits again.
    pub fn release_frames_after_submitted_work(
        &self,
        completion: ferroui_rendering_contracts::rendering::composition::frames::GpuCompletion,
    ) {
        if completion.retained_frames() == 0 {
            completion.complete();
            return;
        }
        if self.is_lost() {
            // Whether a lost device ran the work is not known: the frames stay charged.
            completion.mark_indeterminate();
            return;
        }
        self.frame_reads.lock().unwrap_or_else(|e| e.into_inner()).push(completion.clone());
        self.queue.on_submitted_work_done(move || completion.complete());
    }

    /// Advances the completions of the frames the device reads without waiting: polls the
    /// device, which runs the callbacks of the work it has done. Returns whether frames are still
    /// read by submitted work. On a lost device every frame still read is marked indeterminate
    /// (its storage stays charged, as nothing proves the device stopped reading it).
    pub fn poll_frame_reads(&self) -> bool {
        use ferroui_rendering_contracts::rendering::composition::frames::GpuCompletionStatus;
        let mut reads = self.frame_reads.lock().unwrap_or_else(|e| e.into_inner());
        if reads.is_empty() {
            return false;
        }
        // A poll that fails is not a lost device: `wgpu` reports a loss through the callback of
        // `new` (see `wait_until`).
        if !self.is_lost() {
            let _ = self.device.poll(wgpu::PollType::Poll);
        }
        if self.is_lost() {
            for completion in reads.drain(..) {
                completion.mark_indeterminate();
            }
            return false;
        }
        reads.retain(|completion| completion.status() == GpuCompletionStatus::Pending);
        !reads.is_empty()
    }

    /// Runs `f` with the state a renderer keeps on this device, which is
    /// created by `create` the first time. The lock of the states is held
    /// while `f` runs: `f` must not ask for a state itself.
    pub fn with_renderer_state<S: Any + Send, R>(
        &self,
        create: impl FnOnce(&Self) -> S,
        f: impl FnOnce(&Self, &mut S) -> R,
    ) -> R {
        let mut states = self.renderer_states.lock().unwrap_or_else(|e| e.into_inner());
        let state = states.entry(TypeId::of::<S>()).or_insert_with(|| Box::new(create(self)));
        let state = state.downcast_mut::<S>().unwrap_or_else(|| panic!("A renderer state is of the type it is kept under"));

        crate::gpu::with_autorelease_pool(|| f(self, state))
    }

    /// Runs `f` with an existing renderer state of type `S` on this device,
    /// returning `None` if that renderer has never been initialized on this device.
    pub fn try_with_renderer_state<S: Any + Send, R>(
        &self,
        f: impl FnOnce(&Self, &mut S) -> R,
    ) -> Option<R> {
        let mut states = self.renderer_states.lock().unwrap_or_else(|e| e.into_inner());
        let state = states.get_mut(&TypeId::of::<S>())?;
        let state = state.downcast_mut::<S>().unwrap_or_else(|| panic!("A renderer state is of the type it is kept under"));

        Some(crate::gpu::with_autorelease_pool(|| f(self, state)))
    }

    /// Waits until the device has drawn everything that was submitted to
    /// it. Returns `false` when the device is lost.
    ///
    /// Not for the path of a frame: for what measures or reads a frame
    /// (a benchmark that times the work of the device, a test).
    pub fn wait_for_submitted_work(&self) -> bool {
        let done = Arc::new(AtomicBool::new(false));
        let flag = done.clone();
        self.queue.on_submitted_work_done(move || flag.store(true, Ordering::SeqCst));
        self.wait_until(|| done.load(Ordering::SeqCst))
    }

    /// Polls the device without blocking until `done` holds, giving the processor up between
    /// polls: it yields for the first two milliseconds, then sleeps a tenth of a millisecond at a
    /// time. Returns `false` when the device is lost, and on a browser when nothing is done after
    /// five seconds (a browser's device runs its callbacks from the event loop, which a wait does
    /// not reach).
    ///
    /// Not `PollType::Wait` (#983): on Metal, `wgpu`'s blocking wait (wgpu-hal 30,
    /// `metal::Device::wait`) finds no command buffer for the value it waits for when another
    /// thread's poll or submission retired that buffer between its completion and its completion
    /// handler, and reports the device lost ("No active command buffers for fence value"). The
    /// loss is permanent: every texture pool and renderer state of the device is thrown away and
    /// it draws nothing from then on. Threads that poll and submit on one device while another
    /// waits (the GPU tests running in parallel on the headless device, a reader of frames beside
    /// the render thread) hit it at random. A poll that does not block never reaches that code.
    /// Nor is a poll that fails, or a wait that takes long, a lost device: `wgpu` reports a loss
    /// through the callback of [`new`](Self::new) alone.
    fn wait_until(&self, done: impl Fn() -> bool) -> bool {
        // On non-Apple native backends (Windows DX12/Vulkan, Linux Vulkan/GL), use a bounded
        // blocking wait so the thread wakes immediately on fence signal without hitting Windows's
        // 15.625 ms sleep quantum AND can never deadlock if the queue/device reports an error or
        // stalls during shutdown.
        #[cfg(not(any(target_vendor = "apple", target_arch = "wasm32")))]
        {
            let started = std::time::Instant::now();
            loop {
                if self.is_lost() {
                    return false;
                }
                if done() {
                    return !self.is_lost();
                }
                match self.device.poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(std::time::Duration::from_millis(50)),
                }) {
                    Ok(_) => {}
                    Err(wgpu::PollError::Timeout) => {}
                    Err(_) => {
                        if self.is_lost() {
                            return false;
                        }
                        if done() {
                            return !self.is_lost();
                        }
                        std::thread::yield_now();
                    }
                }
                if done() {
                    return !self.is_lost();
                }
                if started.elapsed() > std::time::Duration::from_secs(5) {
                    return false;
                }
            }
        }
        #[cfg(any(target_vendor = "apple", target_arch = "wasm32"))]
        {
            let started = std::time::Instant::now();
            loop {
                if self.is_lost() {
                    return false;
                }
                let _ = self.device.poll(wgpu::PollType::Poll);
                if done() {
                    return !self.is_lost();
                }
                let waited = started.elapsed();
                if cfg!(target_arch = "wasm32") && waited > std::time::Duration::from_secs(5) {
                    return false;
                }
                if waited < std::time::Duration::from_millis(2) {
                    std::thread::yield_now();
                } else {
                    std::thread::sleep(std::time::Duration::from_micros(100));
                }
            }
        }
    }

    /// [`wait_for_submitted_work`](Self::wait_for_submitted_work) of the
    /// device scenes are drawn with ([`shared`](Self::shared)), when there
    /// is one.
    pub fn wait_for_shared_device() {
        let preferred = PREFERRED.lock().unwrap_or_else(|e| e.into_inner()).upgrade();
        if let Some(device) = preferred {
            device.wait_for_submitted_work();
        }
    }

    /// Creates a texture of premultiplied RGBA pixels a scene is rendered
    /// into and read back from. `usage` is added to what reading back
    /// needs.
    pub fn create_rgba_texture(&self, width: u32, height: u32, usage: wgpu::TextureUsages) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("FerroUI Vello target"),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: usage | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    /// Copies a rectangle of `size` pixels of a texture at `from` into
    /// another of the same format at `to`, as they are.
    pub fn copy_texture_region(
        &self,
        source: &wgpu::Texture,
        from: (u32, u32),
        target: &wgpu::Texture,
        to: (u32, u32),
        size: (u32, u32),
    ) {
        let _perf = crate::perf::scope(crate::perf::Phase::TextureCopy, u64::from(size.0) * u64::from(size.1) * 4);
        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("FerroUI Vello region") });
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: source,
                mip_level: 0,
                origin: wgpu::Origin3d { x: from.0, y: from.1, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d { x: to.0, y: to.1, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        );
        crate::gpu::with_autorelease_pool(|| {
            self.queue.submit([encoder.finish()]);
        });
    }

    /// Creates a texture that holds the given RGBA pixels, to be sampled.
    pub fn create_image_texture(&self, width: u32, height: u32, rgba: &[u8]) -> wgpu::Texture {
        let _perf = crate::perf::scope(crate::perf::Phase::Upload, rgba.len() as u64);
        crate::gpu::with_autorelease_pool(|| self.create_texture_of_pixels(width, height, rgba))
    }

    fn create_texture_of_pixels(&self, width: u32, height: u32, rgba: &[u8]) -> wgpu::Texture {
        let size = wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("FerroUI Vello image"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });

        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * size.width), rows_per_image: Some(size.height) },
            size,
        );

        texture
    }

    /// Creates an empty square `dim x dim` `Rgba8Unorm` atlas page texture.
    #[allow(dead_code)]
    pub(crate) fn create_atlas_page_texture(&self, dim: u32) -> wgpu::Texture {
        let size = wgpu::Extent3d { width: dim.max(1), height: dim.max(1), depth_or_array_layers: 1 };
        crate::gpu::with_autorelease_pool(|| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("FerroUI Vello image atlas page"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        })
    }

    /// Uploads a `w x h` RGBA8 tile at inner origin `(x, y)` inside `page` together with a 1px
    /// extruded border halo on all 4 sides (`[x-1..x+w+1) x [y-1..y+h+1)`), without copying the
    /// full tile pixels into a temporary CPU buffer (allocates at most `max(w+2, h) * 4` bytes).
    #[allow(dead_code)]
    pub(crate) fn write_atlas_tile_with_halo(
        &self,
        page: &wgpu::Texture,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) {
        if w == 0 || h == 0 {
            return;
        }
        let row_bytes = (w as usize) * 4;
        if rgba.len() < row_bytes * (h as usize) {
            return;
        }
        let _perf = crate::perf::scope(crate::perf::Phase::Upload, u64::from(w + 2) * u64::from(h + 2) * 4);
        crate::gpu::with_autorelease_pool(|| {
            // 1. Main interior `w x h` directly from `rgba` (zero copy).
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: page,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &rgba[..row_bytes * (h as usize)],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * w),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );

            // 2. Top extruded row `(x-1, y-1, w+2, 1)` and bottom extruded row `(x-1, y+h, w+2, 1)`.
            let mut row_strip = Vec::with_capacity((w as usize + 2) * 4);
            let first_row = &rgba[..row_bytes];
            row_strip.extend_from_slice(&first_row[..4]);
            row_strip.extend_from_slice(first_row);
            row_strip.extend_from_slice(&first_row[row_bytes - 4..row_bytes]);
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: page,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: x - 1, y: y - 1, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &row_strip,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * (w + 2)),
                    rows_per_image: Some(1),
                },
                wgpu::Extent3d { width: w + 2, height: 1, depth_or_array_layers: 1 },
            );

            let last_row = &rgba[(h as usize - 1) * row_bytes..h as usize * row_bytes];
            row_strip.clear();
            row_strip.extend_from_slice(&last_row[..4]);
            row_strip.extend_from_slice(last_row);
            row_strip.extend_from_slice(&last_row[row_bytes - 4..row_bytes]);
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: page,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: x - 1, y: y + h, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &row_strip,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * (w + 2)),
                    rows_per_image: Some(1),
                },
                wgpu::Extent3d { width: w + 2, height: 1, depth_or_array_layers: 1 },
            );

            // 3. Left extruded column `(x-1, y, 1, h)` and right extruded column `(x+w, y, 1, h)`.
            let mut col_strip = Vec::with_capacity((h as usize) * 4);
            for row in 0..h as usize {
                let off = row * row_bytes;
                col_strip.extend_from_slice(&rgba[off..off + 4]);
            }
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: page,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: x - 1, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &col_strip,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d { width: 1, height: h, depth_or_array_layers: 1 },
            );

            col_strip.clear();
            for row in 0..h as usize {
                let off = (row + 1) * row_bytes - 4;
                col_strip.extend_from_slice(&rgba[off..off + 4]);
            }
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: page,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: x + w, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &col_strip,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d { width: 1, height: h, depth_or_array_layers: 1 },
            );
        });
    }

    /// Creates a dedicated `(pad_w, pad_h)` texture for a `w x h` premultiplied RGBA8 image with
    /// optional +1 duplicated right column and bottom row (#2323), uploading `rgba` directly
    /// with zero full-image CPU copy.
    #[allow(dead_code)]
    pub(crate) fn create_padded_image_texture(
        &self,
        w: u32,
        h: u32,
        pad_w: u32,
        pad_h: u32,
        rgba: &[u8],
    ) -> wgpu::Texture {
        if pad_w == w && pad_h == h {
            return self.create_image_texture(w, h, rgba);
        }
        let _perf = crate::perf::scope(crate::perf::Phase::Upload, u64::from(pad_w) * u64::from(pad_h) * 4);
        crate::gpu::with_autorelease_pool(|| {
            let size = wgpu::Extent3d { width: pad_w.max(1), height: pad_h.max(1), depth_or_array_layers: 1 };
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("FerroUI Vello image"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let row_bytes = (w as usize) * 4;
            if w > 0 && h > 0 && rgba.len() >= row_bytes * (h as usize) {
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &rgba[..row_bytes * (h as usize)],
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4 * w),
                        rows_per_image: Some(h),
                    },
                    wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                );
                if pad_w > w {
                    let mut right_col = Vec::with_capacity((h as usize) * 4);
                    for row in 0..h as usize {
                        let off = (row + 1) * row_bytes - 4;
                        right_col.extend_from_slice(&rgba[off..off + 4]);
                    }
                    self.queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d { x: w, y: 0, z: 0 },
                            aspect: wgpu::TextureAspect::All,
                        },
                        &right_col,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(4),
                            rows_per_image: Some(h),
                        },
                        wgpu::Extent3d { width: 1, height: h, depth_or_array_layers: 1 },
                    );
                }
                if pad_h > h {
                    let last_row = &rgba[(h as usize - 1) * row_bytes..h as usize * row_bytes];
                    let mut bottom_row = Vec::with_capacity((pad_w as usize) * 4);
                    bottom_row.extend_from_slice(last_row);
                    if pad_w > w {
                        bottom_row.extend_from_slice(&last_row[row_bytes - 4..row_bytes]);
                    }
                    self.queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d { x: 0, y: h, z: 0 },
                            aspect: wgpu::TextureAspect::All,
                        },
                        &bottom_row,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(4 * pad_w),
                            rows_per_image: Some(1),
                        },
                        wgpu::Extent3d { width: pad_w, height: 1, depth_or_array_layers: 1 },
                    );
                }
            }
            texture
        })
    }

    /// Schedules a debounced background poll so destroyed GPU textures are reclaimed by `wgpu`
    /// even after a sudden scroll stop with zero subsequent frames.
    #[allow(dead_code)]
    pub(crate) fn schedule_idle_reclaim(self: &Arc<Self>) {
        if self.is_lost() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.reclaim_generation.fetch_add(1, Ordering::Release);
            if self
                .reclaim_scheduled
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return;
            }
            let weak = Arc::downgrade(self);
            let _ = std::thread::Builder::new()
                .name("ferroui-vello-reclaim".to_string())
                .spawn(move || loop {
                    let Some(dev) = weak.upgrade() else {
                        return;
                    };
                    let seen = dev.reclaim_generation.load(Ordering::Acquire);
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    if dev.reclaim_generation.load(Ordering::Acquire) != seen {
                        continue;
                    }
                    if !dev.is_lost() {
                        for _ in 0..8 {
                            match dev.device.poll(wgpu::PollType::Poll) {
                                Ok(wgpu::PollStatus::QueueEmpty) | Err(_) => break,
                                Ok(_) => std::thread::sleep(std::time::Duration::from_millis(25)),
                            }
                            if dev.is_lost() {
                                break;
                            }
                        }
                    }
                    dev.reclaim_scheduled.store(false, Ordering::Release);
                    if dev.reclaim_generation.load(Ordering::Acquire) != seen
                        && dev
                            .reclaim_scheduled
                            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                            .is_ok()
                    {
                        continue;
                    }
                    return;
                });
        }
    }

    /// Copies premultiplied RGBA pixels (`width * 4` bytes a row) into a
    /// texture that can be rendered to, whatever its format of four 8 bit
    /// channels: how a scene of the CPU mode reaches the texture of a
    /// window.
    /// Creates a texture of pixels that are written to part by part
    /// ([`write_pixels_to_texture`](Self::write_pixels_to_texture)) and
    /// copied from: the copy on the device of a frame in memory.
    pub fn create_pixel_texture(&self, width: u32, height: u32) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("FerroUI Vello frame"),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    /// Writes the pixels of a rectangle of RGBA pixels, `width` a row, into
    /// the same rectangle of a texture of their size.
    pub fn write_pixels_to_texture(&self, rgba: &[u8], width: u32, rect: VelloScenePixelRect, target: &wgpu::Texture) {
        let (x0, y0) = (u32::from(rect.x0).min(target.width()), u32::from(rect.y0).min(target.height()));
        let (x1, y1) = (u32::from(rect.x1).min(target.width()), u32::from(rect.y1).min(target.height()));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let offset = (u64::from(y0) * u64::from(width) + u64::from(x0)) * 4;
        let _perf = crate::perf::scope(crate::perf::Phase::Upload, u64::from(x1 - x0) * u64::from(y1 - y0) * 4);
        crate::gpu::with_autorelease_pool(|| {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: target,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: x0, y: y0, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &rgba[offset as usize..],
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * width), rows_per_image: None },
                wgpu::Extent3d { width: x1 - x0, height: y1 - y0, depth_or_array_layers: 1 },
            );
        });
    }

    pub fn copy_pixels_to_texture(&self, rgba: &[u8], width: u32, height: u32, target: &wgpu::Texture) {
        let source = self.create_image_texture(width, height, rgba);
        let source_view = source.create_view(&wgpu::TextureViewDescriptor::default());
        self.copy_texture_to_texture(&source_view, target, false);
    }

    /// Copies `source` into `target` using a direct GPU texture-to-texture DMA copy whenever the
    /// format, dimensions, and `COPY_DST` usage allow it without premultiplication; otherwise falls
    /// back to the render-pass `TextureBlitter`.
    pub fn copy_texture_to_target(
        &self,
        source: &wgpu::Texture,
        source_view: &wgpu::TextureView,
        target: &wgpu::Texture,
        premultiply: bool,
    ) {
        if !premultiply
            && source.format() == target.format()
            && source.width() == target.width()
            && source.height() == target.height()
            && source.usage().contains(wgpu::TextureUsages::COPY_SRC)
            && target.usage().contains(wgpu::TextureUsages::COPY_DST)
        {
            self.copy_texture_region(source, (0, 0), target, (0, 0), (target.width(), target.height()));
            return;
        }
        self.copy_texture_to_texture(source_view, target, premultiply);
    }

    /// Copies a texture into a texture that can be rendered to, pixel on
    /// pixel, whatever the format of four 8 bit channels of the target is:
    /// how what a scene was rendered into reaches the texture of a window.
    /// With `premultiply` the colors of the source are multiplied by its
    /// alpha on the way: the source holds colors that are not
    /// premultiplied (what the renderer of the GPU mode writes), and the
    /// target takes premultiplied ones.
    pub fn copy_texture_to_texture(&self, source: &wgpu::TextureView, target: &wgpu::Texture, premultiply: bool) {
        /// What copies a texture into a target of a format.
        struct TextureCopyState {
            blitters: HashMap<(wgpu::TextureFormat, bool), wgpu::util::TextureBlitter>,
        }

        let _perf = crate::perf::scope(
            crate::perf::Phase::TextureCopy,
            u64::from(target.width()) * u64::from(target.height()) * 4,
        );
        let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let format = target.format();

        self.with_renderer_state(
            |_| TextureCopyState { blitters: HashMap::new() },
            |device, state| {
                let blitter = state.blitters.entry((format, premultiply)).or_insert_with(|| {
                    let builder = wgpu::util::TextureBlitterBuilder::new(&device.device, format)
                        .sample_type(wgpu::FilterMode::Nearest);
                    match premultiply {
                        true => {
                            let replace_by = |factor| wgpu::BlendComponent {
                                src_factor: factor,
                                dst_factor: wgpu::BlendFactor::Zero,
                                operation: wgpu::BlendOperation::Add,
                            };
                            builder
                                .blend_state(wgpu::BlendState {
                                    color: replace_by(wgpu::BlendFactor::SrcAlpha),
                                    alpha: replace_by(wgpu::BlendFactor::One),
                                })
                                .build()
                        }
                        false => builder.build(),
                    }
                });

                let mut encoder = device
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("FerroUI Vello copy") });
                blitter.copy(&device.device, &mut encoder, source, &target_view);
                device.queue.submit([encoder.finish()]);
            },
        );
    }

    /// Reads the pixels of a texture of four bytes a pixel that can be
    /// copied from, into `pixels`: `width * 4` bytes a row without padding.
    /// Waits for the device to finish what was submitted.
    ///
    /// Returns `false` when the device could not hand the pixels over (it
    /// was lost): `pixels` are left as they were.
    pub fn read_texture(&self, texture: &wgpu::Texture, pixels: &mut [u8]) -> bool {
        let (width, height) = (texture.width(), texture.height());
        assert_eq!(
            pixels.len(),
            width as usize * height as usize * 4,
            "The pixels of the target do not have the size of the scene"
        );

        let _perf = crate::perf::scope(crate::perf::Phase::ReadBack, pixels.len() as u64);
        crate::gpu::with_autorelease_pool(|| self.read_texture_pixels(texture, pixels))
    }

    fn read_texture_pixels(&self, texture: &wgpu::Texture, pixels: &mut [u8]) -> bool {
        const MAX_POOLED_READBACK_BYTES: u64 = 64 * 1024 * 1024;
        let (width, height) = (texture.width(), texture.height());
        let bytes_per_row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let needed = u64::from(bytes_per_row) * u64::from(height);
        let (buffer, capacity) = match self.readback_buffer.lock().unwrap_or_else(|e| e.into_inner()).take() {
            Some((buf, cap)) if cap >= needed => (buf, cap),
            _ => (
                self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("FerroUI Vello read back"),
                    size: needed,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                needed,
            ),
        };

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("FerroUI Vello read back") });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: None },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);

        const PENDING: u8 = 0;
        const MAPPED: u8 = 1;
        const FAILED: u8 = 2;
        let mapped = Arc::new(std::sync::atomic::AtomicU8::new(PENDING));
        let flag = mapped.clone();
        buffer.slice(..needed).map_async(wgpu::MapMode::Read, move |result| {
            flag.store(if result.is_ok() { MAPPED } else { FAILED }, Ordering::SeqCst)
        });

        // The callback runs on the thread whose poll finds the copy done, which may be another
        // thread of this device. A slow device is not a lost one (#983, `wait_until`): this waited
        // five seconds at most and then marked the device lost, for good.
        if !self.wait_until(|| mapped.load(Ordering::SeqCst) != PENDING) {
            return false;
        }
        if mapped.load(Ordering::SeqCst) != MAPPED {
            // The mapping failed: the device can no longer hand memory over.
            self.mark_lost();
            return false;
        }

        {
            let Ok(view) = buffer.slice(..needed).get_mapped_range() else {
                self.mark_lost();
                return false;
            };
            let row = width as usize * 4;
            for (source, target) in view.chunks_exact(bytes_per_row as usize).zip(pixels.chunks_exact_mut(row)) {
                target.copy_from_slice(&source[..row]);
            }
        }
        buffer.unmap();

        if capacity <= MAX_POOLED_READBACK_BYTES && !self.is_lost() {
            let mut slot = self.readback_buffer.lock().unwrap_or_else(|e| e.into_inner());
            if slot.as_ref().is_none_or(|(_, cap)| capacity > *cap) {
                *slot = Some((buffer, capacity));
            }
        }

        true
    }
}

/// Deterministic adapter ranking for `ferroui-vello` GPU and Hybrid modes (#2484).
///
/// Hardware GPUs (`DiscreteGpu < IntegratedGpu < VirtualGpu < Other`) strictly outrank
/// `Cpu` software Vulkan ICDs so `VK_ADD_DRIVER_FILES` never overrides a hardware GPU.
/// Among `Cpu` software ICDs when `allow_software` is `true`, Google VROOOM ranks ahead of
/// Mesa Lavapipe (`llvmpipe` / `lavapipe`) to eliminate Lavapipe SIGSEGV CI flakes (#2296).
pub fn rank_vello_wgpu_adapter(
    device_type: wgpu::DeviceType,
    backend: wgpu::Backend,
    adapter_name: &str,
    allow_software: bool,
) -> Option<(u8, u8, u8)> {
    let software_pref = std::env::var("FERROUI_VULKAN_SOFTWARE_DRIVER")
        .ok()
        .map(|v| v.trim().to_ascii_lowercase());
    let disallow_sw = matches!(
        software_pref.as_deref(),
        Some("disallow" | "disallow-software" | "none" | "hardware" | "hardware-only" | "hw")
    );
    if device_type == wgpu::DeviceType::Cpu && (!allow_software || disallow_sw) {
        return None;
    }
    let prefer_lavapipe = matches!(
        software_pref.as_deref(),
        Some("lavapipe" | "llvmpipe" | "mesa" | "mesa-lavapipe")
    );
    let device_rank = match device_type {
        wgpu::DeviceType::DiscreteGpu => 0u8,
        wgpu::DeviceType::IntegratedGpu => 1,
        wgpu::DeviceType::VirtualGpu => 2,
        wgpu::DeviceType::Other => 3,
        wgpu::DeviceType::Cpu => 4,
    };
    let software_rank = if device_type == wgpu::DeviceType::Cpu {
        let lower = adapter_name.to_ascii_lowercase();
        let is_vrooom = lower.contains("vrooom");
        let is_lavapipe = lower.contains("llvmpipe") || lower.contains("lavapipe");
        if prefer_lavapipe {
            if is_lavapipe { 0u8 } else if is_vrooom { 1 } else { 2 }
        } else if is_vrooom {
            0u8
        } else if is_lavapipe {
            1
        } else {
            2
        }
    } else {
        0u8
    };
    let api_rank = match backend {
        #[cfg(windows)]
        wgpu::Backend::Dx12 => 0u8,
        #[cfg(windows)]
        wgpu::Backend::Vulkan => 1,
        #[cfg(not(windows))]
        wgpu::Backend::Vulkan => 0u8,
        #[cfg(not(windows))]
        wgpu::Backend::Dx12 => 1,
        _ => 2,
    };
    Some((device_rank, software_rank, api_rank))
}

/// Clamps every upper-bound limit in `desired` to what `supported` advertises so software
/// Vulkan 1.4 ICDs (such as Google VROOOM 0.1.0 with `maxFragmentCombinedOutputResources = 16`,
/// yielding `max_color_attachments = 5` and `max_storage_buffers_per_shader_stage = 6`) succeed
/// without failing `adapter.request_device`.
fn clamp_limits_to_adapter(mut desired: wgpu::Limits, supported: &wgpu::Limits) -> wgpu::Limits {
    desired.max_texture_dimension_1d = desired.max_texture_dimension_1d.min(supported.max_texture_dimension_1d);
    desired.max_texture_dimension_2d = desired.max_texture_dimension_2d.min(supported.max_texture_dimension_2d);
    desired.max_texture_dimension_3d = desired.max_texture_dimension_3d.min(supported.max_texture_dimension_3d);
    desired.max_texture_array_layers = desired.max_texture_array_layers.min(supported.max_texture_array_layers);
    desired.max_bind_groups = desired.max_bind_groups.min(supported.max_bind_groups);
    desired.max_bindings_per_bind_group =
        desired.max_bindings_per_bind_group.min(supported.max_bindings_per_bind_group);
    desired.max_dynamic_uniform_buffers_per_pipeline_layout = desired
        .max_dynamic_uniform_buffers_per_pipeline_layout
        .min(supported.max_dynamic_uniform_buffers_per_pipeline_layout);
    desired.max_dynamic_storage_buffers_per_pipeline_layout = desired
        .max_dynamic_storage_buffers_per_pipeline_layout
        .min(supported.max_dynamic_storage_buffers_per_pipeline_layout);
    desired.max_sampled_textures_per_shader_stage =
        desired.max_sampled_textures_per_shader_stage.min(supported.max_sampled_textures_per_shader_stage);
    desired.max_samplers_per_shader_stage =
        desired.max_samplers_per_shader_stage.min(supported.max_samplers_per_shader_stage);
    desired.max_storage_buffers_per_shader_stage =
        desired.max_storage_buffers_per_shader_stage.min(supported.max_storage_buffers_per_shader_stage);
    desired.max_storage_textures_per_shader_stage =
        desired.max_storage_textures_per_shader_stage.min(supported.max_storage_textures_per_shader_stage);
    desired.max_uniform_buffers_per_shader_stage =
        desired.max_uniform_buffers_per_shader_stage.min(supported.max_uniform_buffers_per_shader_stage);
    desired.max_uniform_buffer_binding_size =
        desired.max_uniform_buffer_binding_size.min(supported.max_uniform_buffer_binding_size);
    desired.max_storage_buffer_binding_size =
        desired.max_storage_buffer_binding_size.min(supported.max_storage_buffer_binding_size);
    desired.max_buffer_size = desired.max_buffer_size.min(supported.max_buffer_size);
    desired.max_vertex_buffers = desired.max_vertex_buffers.min(supported.max_vertex_buffers);
    desired.max_vertex_attributes = desired.max_vertex_attributes.min(supported.max_vertex_attributes);
    desired.max_vertex_buffer_array_stride =
        desired.max_vertex_buffer_array_stride.min(supported.max_vertex_buffer_array_stride);
    desired.max_inter_stage_shader_variables =
        desired.max_inter_stage_shader_variables.min(supported.max_inter_stage_shader_variables);
    desired.max_color_attachments = desired.max_color_attachments.min(supported.max_color_attachments);
    desired.max_color_attachment_bytes_per_sample =
        desired.max_color_attachment_bytes_per_sample.min(supported.max_color_attachment_bytes_per_sample);
    desired.max_compute_workgroup_storage_size =
        desired.max_compute_workgroup_storage_size.min(supported.max_compute_workgroup_storage_size);
    desired.max_compute_invocations_per_workgroup =
        desired.max_compute_invocations_per_workgroup.min(supported.max_compute_invocations_per_workgroup);
    desired.max_compute_workgroup_size_x =
        desired.max_compute_workgroup_size_x.min(supported.max_compute_workgroup_size_x);
    desired.max_compute_workgroup_size_y =
        desired.max_compute_workgroup_size_y.min(supported.max_compute_workgroup_size_y);
    desired.max_compute_workgroup_size_z =
        desired.max_compute_workgroup_size_z.min(supported.max_compute_workgroup_size_z);
    desired.max_compute_workgroups_per_dimension =
        desired.max_compute_workgroups_per_dimension.min(supported.max_compute_workgroups_per_dimension);
    desired.min_uniform_buffer_offset_alignment =
        desired.min_uniform_buffer_offset_alignment.max(supported.min_uniform_buffer_offset_alignment);
    desired.min_storage_buffer_offset_alignment =
        desired.min_storage_buffer_offset_alignment.max(supported.min_storage_buffer_offset_alignment);
    desired
}

/// What the renderers ask of a device: no feature that every adapter does
/// not have, and textures as large as the adapter makes them (a window on
/// a large display at a scaling of two is wider than the 8192 pixels of
/// the default limits).
pub(crate) fn device_descriptor(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    let optional = wgpu::Features::CLEAR_TEXTURE | wgpu::Features::PIPELINE_CACHE;
    let adapter_limits = adapter.limits();
    // An adapter without compute shaders (OpenGL ES 3.0 and the like) has
    // none of their limits: the hybrid mode, which needs none, is asked for
    // the limits of WebGL2, the device it also draws on in a web page.
    let compute = adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS);
    let base = if compute { wgpu::Limits::default() } else { wgpu::Limits::downlevel_webgl2_defaults() };
    let mut required_limits = wgpu::Limits {
        max_texture_dimension_2d: adapter_limits.max_texture_dimension_2d,
        ..base
    };
    if compute {
        required_limits.max_buffer_size = adapter_limits.max_buffer_size;
        required_limits.max_storage_buffer_binding_size = adapter_limits.max_storage_buffer_binding_size;
    }
    required_limits = clamp_limits_to_adapter(required_limits, &adapter_limits);

    wgpu::DeviceDescriptor {
        label: Some("FerroUI Vello"),
        required_features: adapter.features() & optional,
        required_limits,
        ..Default::default()
    }
}

/// Waits for a future of `wgpu`. On native targets these are complete when
/// they are first asked: nothing is waited for.
///
/// # Panics
/// Panics for a future that is not complete after it was asked a number of
/// times: this is not an executor.
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    struct ThreadWaker(std::thread::Thread);
    impl std::task::Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }

    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    let started = std::time::Instant::now();

    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => return output,
            Poll::Pending => {
                if started.elapsed() > std::time::Duration::from_secs(30) {
                    panic!("A future of wgpu did not complete");
                }
                std::thread::park_timeout(std::time::Duration::from_millis(5));
            }
        }
    }
}
