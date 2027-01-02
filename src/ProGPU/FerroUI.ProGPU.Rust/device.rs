//! Pure-Rust WebGPU device (`wgpu 30`) and `ProGPU.Rust` `NativeEngine` wrapper with zero-copy
//! macOS Metal interop (`wgpu::hal::api::Metal`).

#[cfg(any(not(target_os = "emscripten"), test))]
use crate::native_abi::groups::*;
use crate::native_abi::progpu::*;
use crate::outline_log::{self, Entry};
use progpu::native_scene::engine::{
    NativeEngine, NativeEngineFrame, NativeExternalImageView, NativeFrameCounters,
    SharedPipelineCache,
};
use progpu::native_scene::wire;
use std::cell::{Cell, RefCell};
#[cfg(any(target_os = "macos", target_os = "ios"))]
use std::ffi::c_void;
use std::fmt;
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};

/// Zero-dependency blocking executor for synchronous wgpu adapter/device/readback futures.
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    struct ThreadWaker(Thread);
    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(out) => return out,
            Poll::Pending => thread::park(),
        }
    }
}

/// Why a device could not be created.
#[derive(Debug)]
pub enum ProGpuDeviceError {
    /// No compatible WebGPU adapter was available.
    NoAdapter,
    /// WebGPU device creation failed.
    NoDevice(String),
    /// The `ProGPU.Rust` engine refused the device.
    Engine(String),
}

impl fmt::Display for ProGpuDeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProGpuDeviceError::NoAdapter => write!(f, "wgpu has no adapter"),
            ProGpuDeviceError::NoDevice(msg) => write!(f, "wgpu device creation failed: {msg}"),
            ProGpuDeviceError::Engine(msg) => write!(f, "ProGPU.Rust engine failed: {msg}"),
        }
    }
}

impl std::error::Error for ProGpuDeviceError {}

/// Compatibility helper (wgpu 30 handles thread teardown safely in pure Rust).
#[allow(dead_code)]
pub(crate) fn thread_is_ending() -> bool {
    false
}

/// Target color attachment format of a `ProGpuEngine`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetFormat {
    /// `RGBA8Unorm`: offscreen targets and bitmaps.
    Rgba8,
    /// `BGRA8Unorm`: macOS/desktop window drawables.
    Bgra8,
    /// `RGBA16Float`: linear extended-range scRGB HDR target (`1.0` = 80 nits).
    Rgba16Float,
    /// `RGB10A2Unorm`: 10-bit HDR10 ST.2084 PQ BT.2020 target.
    Rgb10A2Unorm,
}

impl TargetFormat {
    /// Corresponding `wgpu::TextureFormat`.
    pub fn texture_format(self) -> wgpu::TextureFormat {
        match self {
            TargetFormat::Rgba8 => wgpu::TextureFormat::Rgba8Unorm,
            TargetFormat::Bgra8 => wgpu::TextureFormat::Bgra8Unorm,
            TargetFormat::Rgba16Float => wgpu::TextureFormat::Rgba16Float,
            TargetFormat::Rgb10A2Unorm => wgpu::TextureFormat::Rgb10a2Unorm,
        }
    }

    /// True if this target format encodes High Dynamic Range (HDR10 or linear scRGB) content.
    pub const fn is_hdr(self) -> bool {
        matches!(self, TargetFormat::Rgba16Float | TargetFormat::Rgb10A2Unorm)
    }
}

/// A same-device texture view a scene samples as an external image.
#[derive(Clone, Debug)]
pub struct ExternalImage {
    /// Identifier of the image resource in the scene stream.
    pub resource_id: u64,
    /// Generation of the image resource in the scene stream.
    pub generation: u64,
    /// Borrowed/cloned `wgpu::TextureView`.
    pub view: wgpu::TextureView,
    /// Texture width in pixels.
    pub width: u32,
    /// Texture height in pixels.
    pub height: u32,
}

/// Shared `wgpu::Instance`, `wgpu::Adapter`, `wgpu::Device`, `wgpu::Queue`, adapter summary, and
/// `Arc<SharedPipelineCache>`.
pub struct ProGpuDevice {
    #[allow(dead_code)]
    instance: wgpu::Instance,
    #[allow(dead_code)]
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_summary: String,
    is_software_adapter: bool,
    pipelines: Arc<SharedPipelineCache>,
    pipeline_cache: Option<Arc<wgpu::PipelineCache>>,
    pipeline_cache_path: Option<std::path::PathBuf>,
}

fn shader_cache_disabled() -> bool {
    std::env::var("FERROUI_SHADER_CACHE").is_ok_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "off" | "0" | "false" | "no" | "none"
        )
    })
}

fn pipeline_cache_path(info: &wgpu::AdapterInfo) -> Option<std::path::PathBuf> {
    if shader_cache_disabled() {
        return None;
    }
    let root = if let Some(dir) = std::env::var_os("FERROUI_SHADER_CACHE_DIR") {
        std::path::PathBuf::from(dir)
    } else {
        #[cfg(target_vendor = "apple")]
        {
            std::path::PathBuf::from(std::env::var_os("HOME")?).join("Library/Caches")
        }
        #[cfg(windows)]
        {
            std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        }
        #[cfg(not(any(target_vendor = "apple", windows)))]
        {
            if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
                std::path::PathBuf::from(xdg)
            } else {
                std::path::PathBuf::from(std::env::var_os("HOME")?).join(".cache")
            }
        }
    };
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    mix(info.name.as_bytes());
    mix(&info.vendor.to_le_bytes());
    mix(&info.device.to_le_bytes());
    mix(format!("{:?}", info.backend).as_bytes());
    mix(info.driver.as_bytes());
    mix(info.driver_info.as_bytes());
    #[cfg(target_vendor = "apple")]
    {
        if std::env::var_os("FERROUI_SHADER_CACHE_DIR").is_none() {
            let app = std::env::current_exe()
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "ferroui".to_string());
            return Some(
                root.join(app)
                    .join("pipeline-cache")
                    .join(format!("progpu-rust-{hash:016x}.bin")),
            );
        }
    }
    Some(
        root.join("ferroui")
            .join("pipeline-cache")
            .join(format!("progpu-rust-{hash:016x}.bin")),
    )
}

fn open_pipeline_cache(
    device: &wgpu::Device,
    info: &wgpu::AdapterInfo,
) -> (Option<Arc<wgpu::PipelineCache>>, Option<std::path::PathBuf>) {
    if !device.features().contains(wgpu::Features::PIPELINE_CACHE) {
        return (None, None);
    }
    let path = pipeline_cache_path(info);
    let initial = path
        .as_ref()
        .and_then(|p| std::fs::read(p).ok())
        .filter(|bytes| !bytes.is_empty());
    // SAFETY: `fallback: true` guarantees wgpu safely ignores stale/incompatible driver blobs.
    let cache = unsafe {
        device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
            label: Some("FerroUI ProGPU.Rust pipeline cache"),
            data: initial.as_deref(),
            fallback: true,
        })
    };
    (Some(Arc::new(cache)), path)
}

impl ProGpuDevice {
    /// Persists the driver's `wgpu::PipelineCache` asynchronously on a background thread so warm
    /// launches reuse compiled pipelines even if the process exits via signal without running `Drop`.
    pub(crate) fn persist_pipeline_cache_async(&self) {
        if let (Some(cache), Some(path)) = (&self.pipeline_cache, &self.pipeline_cache_path) {
            if let Some(bytes) = cache.get_data() {
                if !bytes.is_empty() {
                    let path = path.clone();
                    let _ = std::thread::Builder::new()
                        .name("ferroui-progpu-rust-pcache".into())
                        .spawn(move || write_bytes_atomic(&path, &bytes));
                }
            }
        }
    }
}

impl Drop for ProGpuDevice {
    fn drop(&mut self) {
        if let (Some(cache), Some(path)) = (&self.pipeline_cache, &self.pipeline_cache_path) {
            if let Some(bytes) = cache.get_data() {
                write_bytes_atomic(path, &bytes);
            }
        }
    }
}

#[cfg(not(target_os = "emscripten"))]
fn pipeline_record_cache_path(format: TargetFormat) -> Option<std::path::PathBuf> {
    if shader_cache_disabled() {
        return None;
    }
    if let Some(raw) = std::env::var_os("FERROUI_PROGPU_PIPELINE_CACHE") {
        let s = raw.to_string_lossy();
        let trimmed = s.trim();
        if trimmed.is_empty()
            || matches!(trimmed.to_ascii_lowercase().as_str(), "off" | "0" | "false" | "no" | "none")
        {
            return None;
        }
        return Some(std::path::PathBuf::from(raw));
    }
    #[cfg(test)]
    std::env::var_os("FERROUI_SHADER_CACHE_DIR")?;
    let root = if let Some(dir) = std::env::var_os("FERROUI_SHADER_CACHE_DIR") {
        std::path::PathBuf::from(dir)
    } else {
        #[cfg(target_vendor = "apple")]
        {
            std::path::PathBuf::from(std::env::var_os("HOME")?).join("Library/Caches")
        }
        #[cfg(windows)]
        {
            std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        }
        #[cfg(not(any(target_vendor = "apple", windows)))]
        {
            if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
                std::path::PathBuf::from(xdg)
            } else {
                std::path::PathBuf::from(std::env::var_os("HOME")?).join(".cache")
            }
        }
    };
    let exe = std::env::current_exe().ok()?;
    let exe_name = exe
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "ferroui".to_string());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in exe_name.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let fmt = match format {
        TargetFormat::Bgra8 => "bgra8",
        TargetFormat::Rgba8 => "rgba8",
        TargetFormat::Rgba16Float => "rgba16f",
        TargetFormat::Rgb10A2Unorm => "rgb10a2",
    };
    #[cfg(target_vendor = "apple")]
    {
        if std::env::var_os("FERROUI_SHADER_CACHE_DIR").is_none() {
            return Some(root.join(&exe_name).join("progpu").join(format!("rust-{fmt}-{hash:016x}.pgpr")));
        }
    }
    Some(root.join("ferroui").join("progpu").join(format!("rust-{fmt}-{hash:016x}.pgpr")))
}

fn write_bytes_atomic(path: &std::path::Path, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    if std::fs::write(&tmp, bytes).is_ok()
        && std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::write(path, bytes);
            let _ = std::fs::remove_file(&tmp);
        }
}

fn device_descriptor(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    // SAFETY: ProGPU.Rust explicitly opts into wgpu 31 experimental ray tracing features
    // (EXPERIMENTAL_RAY_QUERY / EXPERIMENTAL_RAY_TRACING_PIPELINES) only when advertised by
    // the active adapter, falling back cleanly to Compute SAH-BVH when absent.
    let experimental_features = unsafe { wgpu::ExperimentalFeatures::enabled() };
    let mut required_features =
        progpu::ray_tracing::recommended_device_features(adapter, experimental_features);
    if adapter.features().contains(wgpu::Features::PIPELINE_CACHE) {
        required_features |= wgpu::Features::PIPELINE_CACHE;
    }
    if adapter.get_info().backend == wgpu::Backend::Dx12
        && adapter.features().contains(wgpu::Features::PASSTHROUGH_SHADERS)
        && !shader_cache_disabled()
    {
        required_features |= wgpu::Features::PASSTHROUGH_SHADERS;
    }
    let adapter_limits = adapter.limits();
    let mut limits = progpu::ray_tracing::recommended_device_limits(adapter, experimental_features);
    limits.max_buffer_size = limits
        .max_buffer_size
        .max(256 * 1024 * 1024)
        .min(adapter_limits.max_buffer_size);
    if !limits.check_limits(&adapter_limits) {
        limits = adapter_limits;
    }
    wgpu::DeviceDescriptor {
        label: Some("FerroUI ProGPU.Rust device"),
        required_features,
        required_limits: limits,
        experimental_features,
        ..Default::default()
    }
}

impl ProGpuDevice {
    /// Opens a standalone high-performance `wgpu` device using ProGPU 0.8.0's synchronized
    /// adapter selection policy (hardware GPUs strictly above CPU software ICDs, explicit
    /// `PROGPU_WGPU_BACKEND=vulkan`, `PROGPU_SOFTWARE_ADAPTER=1`, and `PROGPU_SOFTWARE_DRIVER` /
    /// `FERROUI_VULKAN_SOFTWARE_DRIVER` support with `[Software: Google VROOOM CPU 0.0.0.0]`
    /// qualification telemetry, #2485).
    pub fn new() -> Result<Self, ProGpuDeviceError> {
        crate::metal_libraries::install();
        let preferred_backends = if cfg!(target_vendor = "apple") {
            wgpu::Backends::METAL
        } else if cfg!(target_os = "windows") {
            wgpu::Backends::DX12 | wgpu::Backends::VULKAN
        } else {
            wgpu::Backends::VULKAN | wgpu::Backends::GL
        };

        let mut policy = progpu::renderer::AdapterSelectionPolicy::from_env().unwrap_or_default();
        if std::env::var_os("PROGPU_WGPU_BACKEND").is_none() {
            policy.backends = preferred_backends;
        }
        if policy.software_driver == progpu::renderer::SoftwareDriverPreference::Auto {
            if let Ok(raw) = std::env::var("FERROUI_VULKAN_SOFTWARE_DRIVER") {
                if let Ok(parsed) = progpu::renderer::parse_software_driver_preference(Some(&raw)) {
                    policy.software_driver = parsed;
                }
            }
        }
        let policy_flags = policy.instance_flags();

        // On macOS, `STRICT_WEBGPU_COMPLIANCE` skips wgpu-hal 31's unconditional Metal ICB
        // startup probe (40-100 ms); on iOS Simulator, Android, Linux software adapters, and older
        // GPUs include `policy.instance_flags()` (`ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER`) so
        // Google VROOOM (`0.0.0.0`) is visible while hardware GPUs still strictly outrank CPU.
        let try_open = |flags: wgpu::InstanceFlags| -> Option<(
            wgpu::Instance,
            wgpu::Adapter,
            progpu::renderer::AdapterSelectionDiagnostics,
        )> {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: policy.backends,
                flags,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            #[cfg(not(target_arch = "wasm32"))]
            let (adapter, diag) =
                block_on(progpu::renderer::select_adapter(&instance, None, policy)).ok()?;
            #[cfg(target_arch = "wasm32")]
            let (adapter, diag) = {
                let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: None,
                    force_fallback_adapter: policy.force_fallback_adapter,
                }))
                .ok()?;
                let diag = progpu::renderer::AdapterSelectionDiagnostics::from_adapter_info(&adapter.get_info());
                (adapter, diag)
            };
            Some((instance, adapter, diag))
        };
        let (instance, adapter, diag) =
            if cfg!(any(target_os = "macos", all(target_os = "ios", not(target_abi = "sim")))) {
                try_open(wgpu::InstanceFlags::STRICT_WEBGPU_COMPLIANCE | policy_flags)
                    .or_else(|| try_open(policy_flags))
            } else {
                try_open(policy_flags)
            }
            .ok_or(ProGpuDeviceError::NoAdapter)?;
        let info = adapter.get_info();
        let base_summary = format!("{} ({:?})", info.name, info.backend);
        let adapter_summary = progpu::renderer::format_observed_presentation_path(
            &base_summary,
            diag.device_type,
            &diag.software_telemetry_tag,
        );
        let is_software_adapter = diag.device_type == wgpu::DeviceType::Cpu;
        let desc = device_descriptor(&adapter);
        let (device, queue) = block_on(adapter.request_device(&desc))
            .map_err(|e| ProGpuDeviceError::NoDevice(e.to_string()))?;
        let (pipeline_cache, pipeline_cache_path) = open_pipeline_cache(&device, &info);
        let pipelines = SharedPipelineCache::with_pipeline_cache(&device, pipeline_cache.clone());
        crate::dxbc_cache::install(&device, &pipelines, &info, shader_cache_disabled());
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            adapter_summary,
            is_software_adapter,
            pipelines,
            pipeline_cache,
            pipeline_cache_path,
        })
    }

    /// Adopts the platform's live `MTLDevice` and `MTLCommandQueue` via `wgpu::hal::api::Metal`
    /// so window drawables render zero-copy on the exact same Metal queue as the compositor!
    ///
    /// # Safety
    /// `mtl_device` and `mtl_queue` must be valid live Objective-C `id<MTLDevice>` and
    /// `id<MTLCommandQueue>` pointers (or null, in which case creation returns an error).
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub unsafe fn from_metal(
        mtl_device: *mut c_void,
        mtl_queue: *mut c_void,
    ) -> Result<Self, ProGpuDeviceError> {
        use objc2::rc::Retained;
        use objc2::runtime::ProtocolObject;
        use objc2_metal::{MTLCommandQueue, MTLDevice};
        use wgpu::hal;
        use wgpu::hal::Adapter as _;

        crate::metal_libraries::install();
        if mtl_device.is_null() || mtl_queue.is_null() {
            return Err(ProGpuDeviceError::NoAdapter);
        }
        // SAFETY: caller guarantees valid live Metal device and command queue pointers.
        let mtl_dev: Retained<ProtocolObject<dyn MTLDevice>> =
            unsafe { Retained::retain(mtl_device.cast()) }.ok_or(ProGpuDeviceError::NoAdapter)?;
        let mtl_q: Retained<ProtocolObject<dyn MTLCommandQueue>> =
            unsafe { Retained::retain(mtl_queue.cast()) }.ok_or(ProGpuDeviceError::NoAdapter)?;

        let registry_id = mtl_dev.registryID();
        let find_metal_adapter = |flags: wgpu::InstanceFlags| -> Option<(wgpu::Instance, wgpu::Adapter)> {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::METAL,
                flags,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let adapters = block_on(instance.enumerate_adapters(wgpu::Backends::METAL));
            let matched = adapters
                .into_iter()
                .find(|adapter| {
                    // SAFETY: only reads the adapter's Metal device registry ID.
                    unsafe { adapter.as_hal::<hal::api::Metal>() }
                        .is_some_and(|a| a.raw_device().registryID() == registry_id)
                })
                .or_else(|| {
                    block_on(instance.enumerate_adapters(wgpu::Backends::METAL))
                        .into_iter()
                        .next()
                })?;
            Some((instance, matched))
        };
        // On macOS, `STRICT_WEBGPU_COMPLIANCE` skips wgpu-hal 31's Metal ICB startup probe
        // (40-100 ms); on iOS Simulator it rejects adapters lacking desktop `CORE_FEATURES_AND_LIMITS`,
        // so fall back to `InstanceFlags::empty()`.
        let (instance, adapter) = if cfg!(any(target_os = "macos", all(target_os = "ios", not(target_abi = "sim")))) {
            find_metal_adapter(wgpu::InstanceFlags::STRICT_WEBGPU_COMPLIANCE)
                .or_else(|| find_metal_adapter(wgpu::InstanceFlags::empty()))
        } else {
            find_metal_adapter(wgpu::InstanceFlags::empty())
        }
        .ok_or(ProGpuDeviceError::NoAdapter)?;

        let info = adapter.get_info();
        let adapter_summary = format!("{} ({:?})", info.name, info.backend);
        let is_software_adapter = info.device_type == wgpu::DeviceType::Cpu;
        let desc = device_descriptor(&adapter);
        let timestamp_period = if info.name.starts_with("Intel") {
            83.333
        } else {
            1.0
        };
        // Open via the HAL adapter (honoring STRICT_WEBGPU_COMPLIANCE so IcbContext::new is
        // skipped), then substitute the compositor's live MTLCommandQueue.
        let hal_device = unsafe {
            let opened = adapter
                .as_hal::<hal::api::Metal>()
                .and_then(|hal_adapter| {
                    hal_adapter
                        .open(desc.required_features, &desc.required_limits, &desc.memory_hints)
                        .ok()
                });
            match opened {
                Some(open) => open.device,
                None => hal::metal::Device::device_from_raw(
                    mtl_dev,
                    desc.required_features,
                    &desc.required_limits,
                ),
            }
        };
        let hal_queue = unsafe { hal::metal::Queue::queue_from_raw(mtl_q, timestamp_period) };
        let (device, queue) = unsafe {
            adapter.create_device_from_hal(
                hal::OpenDevice::<hal::api::Metal> {
                    device: hal_device,
                    queue: hal_queue,
                },
                &desc,
            )
        }
        .map_err(|e| ProGpuDeviceError::NoDevice(e.to_string()))?;

        let (pipeline_cache, pipeline_cache_path) = open_pipeline_cache(&device, &info);
        let pipelines = SharedPipelineCache::with_pipeline_cache(&device, pipeline_cache.clone());
        crate::dxbc_cache::install(&device, &pipelines, &info, shader_cache_disabled());
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            adapter_summary,
            is_software_adapter,
            pipelines,
            pipeline_cache,
            pipeline_cache_path,
        })
    }

    /// Wraps a live `id<MTLTexture>` drawable as a zero-copy `wgpu::Texture` + `wgpu::TextureView`.
    ///
    /// # Safety
    /// `raw_texture` must be a valid `id<MTLTexture>` on the same Metal device with matching size.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub unsafe fn wrap_metal_texture(
        &self,
        raw_texture: *mut c_void,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> Option<(wgpu::Texture, wgpu::TextureView)> {
        let texture = unsafe {
            self.wrap_metal_texture_only(raw_texture, width, height, format, usage)?
        };
        let view = texture.create_view(&Default::default());
        Some((texture, view))
    }

    /// Wraps a live `id<MTLTexture>` drawable as a zero-copy `wgpu::Texture`.
    ///
    /// # Safety
    /// `raw_texture` must be a valid `id<MTLTexture>` on the same Metal device with matching size.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub unsafe fn wrap_metal_texture_only(
        &self,
        raw_texture: *mut c_void,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> Option<wgpu::Texture> {
        use objc2::rc::Retained;
        use objc2::runtime::ProtocolObject;
        use objc2_metal::{MTLTexture, MTLTextureType};
        use wgpu::hal;

        if raw_texture.is_null() || width == 0 || height == 0 {
            return None;
        }
        let mtl_tex: Retained<ProtocolObject<dyn MTLTexture>> =
            unsafe { Retained::retain(raw_texture.cast()) }?;
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let hal_texture = unsafe {
            hal::metal::Device::texture_from_raw(
                mtl_tex,
                format,
                MTLTextureType::Type2D,
                1,
                1,
                hal::CopyExtent {
                    width,
                    height,
                    depth: 1,
                },
                None,
            )
        };
        let desc = wgpu::TextureDescriptor {
            label: Some("FerroUI ProGPU.Rust Metal drawable"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };
        let texture = unsafe {
            self.device.create_texture_from_hal::<hal::api::Metal>(
                hal_texture,
                &desc,
                wgpu::TextureUses::UNINITIALIZED,
                true,
            )
        };
        Some(texture)
    }

    /// Borrows the underlying `wgpu::Instance` (used for native window swapchain surfaces).
    #[cfg(any(target_os = "linux", windows, target_os = "android"))]
    pub(crate) fn instance(&self) -> &wgpu::Instance {
        &self.instance
    }

    /// Borrows the underlying `wgpu::Adapter` (used to query native window surface capabilities).
    #[cfg(any(target_os = "linux", windows, target_os = "android"))]
    pub(crate) fn adapter(&self) -> &wgpu::Adapter {
        &self.adapter
    }

    /// Borrows the underlying `wgpu::Device`.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Borrows the underlying `wgpu::Queue`.
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Imports a Linux PRIME DMA-BUF file descriptor as a zero-copy render-target `wgpu::Texture`
    /// and `wgpu::TextureView` using `wgpu-hal`'s Vulkan (`VK_EXT_external_memory_dma_buf` +
    /// `VK_EXT_image_drm_format_modifier`) or OpenGL ES (`EGL_EXT_image_dma_buf_import`) path.
    ///
    /// Returns `None` when the active adapter lacks external DMA-BUF import support (callers fall
    /// back to mapped KMS scanout cleanly).
    ///
    /// # Safety
    /// `dmabuf_fd` must be a valid open DMA-BUF file descriptor whose backing allocation matches
    /// `(width, height, stride, offset, modifier, drm_format, format)`. The descriptor is
    /// duplicated internally via `try_clone_to_owned`, so the caller retains ownership of
    /// `dmabuf_fd`.
    #[cfg(target_os = "linux")]
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn import_dmabuf_texture(
        &self,
        dmabuf_fd: i32,
        width: u32,
        height: u32,
        stride: u32,
        offset: u32,
        modifier: u64,
        drm_format: u32,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> Option<(wgpu::Texture, wgpu::TextureView)> {
        use std::os::fd::BorrowedFd;
        use wgpu::hal;

        if dmabuf_fd < 0 || width == 0 || height == 0 || stride == 0 {
            return None;
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let hal_desc = hal::TextureDescriptor {
            label: Some("FerroUI ProGPU.Rust DRM DMA-BUF scanout"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUses::COLOR_TARGET
                | wgpu::TextureUses::COPY_SRC
                | wgpu::TextureUses::COPY_DST,
            memory_flags: hal::MemoryFlags::empty(),
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2),
            view_formats: Vec::new(),
        };
        let wgpu_desc = wgpu::TextureDescriptor {
            label: Some("FerroUI ProGPU.Rust DRM DMA-BUF scanout"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };

        // Try Vulkan zero-copy DMA-BUF import first.
        // SAFETY: `self.device` is live; caller guarantees `dmabuf_fd` matches the layout.
        if let Some(hal_dev) = unsafe { self.device.as_hal::<hal::api::Vulkan>() } {
            // Duplicate the borrowed fd because Vulkan takes ownership on success and closes it on failure.
            // SAFETY: caller guarantees `dmabuf_fd` is a valid open file descriptor.
            let owned_fd = unsafe { BorrowedFd::borrow_raw(dmabuf_fd) }.try_clone_to_owned().ok()?;
            // SAFETY: `hal_dev` is live and `owned_fd` matches `hal_desc` and `(modifier, stride, offset)`.
            let hal_texture = unsafe {
                hal_dev
                    .texture_from_dmabuf_fd(
                        owned_fd,
                        &hal_desc,
                        modifier,
                        u64::from(stride),
                        u64::from(offset),
                    )
                    .ok()?
            };
            // SAFETY: `hal_texture` was created on `self.device`'s Vulkan HAL with matching descriptor.
            let texture = unsafe {
                self.device.create_texture_from_hal::<hal::api::Vulkan>(
                    hal_texture,
                    &wgpu_desc,
                    wgpu::TextureUses::UNINITIALIZED,
                    true,
                )
            };
            let view = texture.create_view(&Default::default());
            return Some((texture, view));
        }

        // Fall back to OpenGL ES zero-copy DMA-BUF import for embedded GLES-only SoCs.
        // SAFETY: `self.device` is live; caller guarantees `dmabuf_fd` matches the layout.
        if let Some(hal_dev) = unsafe { self.device.as_hal::<hal::api::Gles>() } {
            // SAFETY: caller guarantees `dmabuf_fd` is a valid open file descriptor.
            let owned_fd = unsafe { BorrowedFd::borrow_raw(dmabuf_fd) }.try_clone_to_owned().ok()?;
            let opt_modifier = (modifier != 0x00ff_ffff_ffff_ffff).then_some(modifier);
            // SAFETY: `hal_dev` is live and `owned_fd` matches `hal_desc`, `drm_format`, and plane geometry.
            let hal_texture = unsafe {
                hal_dev
                    .texture_from_dmabuf_fd(
                        owned_fd,
                        &hal_desc,
                        drm_format,
                        opt_modifier,
                        u64::from(stride),
                        u64::from(offset),
                    )
                    .ok()?
            };
            // SAFETY: `hal_texture` was created on `self.device`'s GLES HAL with matching descriptor.
            let texture = unsafe {
                self.device.create_texture_from_hal::<hal::api::Gles>(
                    hal_texture,
                    &wgpu_desc,
                    wgpu::TextureUses::UNINITIALIZED,
                    true,
                )
            };
            let view = texture.create_view(&Default::default());
            return Some((texture, view));
        }

        None
    }

    /// Waits for submitted GPU work on the primary queue to finish before presenting a zero-copy
    /// DMA-BUF slot to DRM/KMS (guards drivers without implicit dma-buf fence synchronization).
    #[cfg(target_os = "linux")]
    pub(crate) fn wait_for_scanout_completion(&self) {
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(5)),
        });
    }

    /// Borrows the shared `SharedPipelineCache` for sibling engines & band workers.
    pub fn shared_pipelines(&self) -> Arc<SharedPipelineCache> {
        self.pipelines.clone()
    }

    /// Clones the persistent `wgpu::PipelineCache` handle when supported by the adapter.
    pub(crate) fn pipeline_cache(&self) -> Option<wgpu::PipelineCache> {
        self.pipeline_cache.as_deref().cloned()
    }

    /// Queries enabled multi-tier ray tracing capabilities on this device.
    pub fn ray_tracing_capabilities(&self) -> progpu::ray_tracing::RayTracingCapabilities {
        progpu::ray_tracing::RayTracingCapabilities::from_device(
            &self.device,
            self.adapter_summary.clone(),
        )
    }

    /// Creates a [`progpu::ray_tracing::RayTracingRenderer`] sharing this live `wgpu::Device` and `wgpu::Queue`.
    pub fn create_ray_tracing_renderer(
        &self,
    ) -> Result<progpu::ray_tracing::RayTracingRenderer, progpu::ray_tracing::RayTracingError> {
        progpu::ray_tracing::RayTracingRenderer::new(
            self.device.clone(),
            self.queue.clone(),
            self.adapter_summary.clone(),
        )
    }

    /// Creates a sampled-only `RGBA8Unorm` texture (no `RENDER_ATTACHMENT` usage) for uploaded
    /// bitmap images.
    pub fn create_image_texture(&self, width: u32, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("FerroUI ProGPU.Rust image"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        (texture, view)
    }

    /// Drives pending wgpu resource destruction without blocking.
    pub(crate) fn poll_nonblocking(&self) {
        let _ = self.device.poll(wgpu::PollType::Poll);
    }

    /// Creates an `RGBA8Unorm` render-target + sampled texture.
    pub fn create_target(&self, width: u32, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
        self.create_target_with_format(width, height, wgpu::TextureFormat::Rgba8Unorm)
    }

    /// Creates a render-target + sampled + copy texture with `format`.
    pub fn create_target_with_format(
        &self,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("FerroUI ProGPU.Rust target"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        (texture, view)
    }

    /// GPU texture-to-texture copy of `width x height`.
    pub fn copy_texture(
        &self,
        src: &wgpu::Texture,
        dst: &wgpu::Texture,
        width: u32,
        height: u32,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("FerroUI ProGPU.Rust copy"),
            });
        encoder.copy_texture_to_texture(
            src.as_image_copy(),
            dst.as_image_copy(),
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
    }

    /// Clears `dst_view` to transparent black and copies `width x height` from `src` to `dst`.
    pub fn copy_texture_cleared(
        &self,
        src: &wgpu::Texture,
        dst: &wgpu::Texture,
        dst_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("FerroUI ProGPU.Rust clear+copy"),
            });
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("FerroUI ProGPU.Rust clear uncovered drawable"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dst_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
        if width > 0 && height > 0 {
            encoder.copy_texture_to_texture(
                src.as_image_copy(),
                dst.as_image_copy(),
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        self.queue.submit([encoder.finish()]);
    }

    /// Uploads tightly-packed `RGBA8` pixels to `texture`.
    pub fn write_rgba8(&self, texture: &wgpu::Texture, width: u32, height: u32, pixels: &[u8]) {
        self.write_rgba8_region(texture, 0, 0, width, height, pixels);
    }

    /// Uploads tightly-packed `RGBA8` pixels into a sub-rectangle at `(origin_x, origin_y)` of
    /// `texture`.
    pub(crate) fn write_rgba8_region(
        &self,
        texture: &wgpu::Texture,
        origin_x: u32,
        origin_y: u32,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) {
        let byte_len = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        if width == 0 || height == 0 || pixels.len() < byte_len {
            return;
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: origin_x,
                    y: origin_y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &pixels[..byte_len],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Polls `wgpu::Device` non-blockingly and, if the GPU queue still has work referencing
    /// destroyed textures, spawns a single debounced background poller until `QueueEmpty` so
    /// VRAM returns to the OS even when the UI becomes idle immediately after scrolling.
    pub(crate) fn poll_reclaim(&self) {
        let status = self.device.poll(wgpu::PollType::Poll);
        #[cfg(not(target_os = "emscripten"))]
        if matches!(status, Ok(wgpu::PollStatus::Poll)) {
            use std::sync::atomic::{AtomicBool, Ordering};
            static RECLAIM_ACTIVE: AtomicBool = AtomicBool::new(false);
            if !RECLAIM_ACTIVE.swap(true, Ordering::AcqRel) {
                let device = self.device.clone();
                let _ = std::thread::Builder::new()
                    .name("ferroui-progpu-rust-reclaim".into())
                    .spawn(move || {
                        for _ in 0..8 {
                            std::thread::sleep(std::time::Duration::from_millis(16));
                            if !matches!(device.poll(wgpu::PollType::Poll), Ok(wgpu::PollStatus::Poll)) {
                                break;
                            }
                        }
                        RECLAIM_ACTIVE.store(false, Ordering::Release);
                    });
            }
        }
        #[cfg(target_os = "emscripten")]
        let _ = status;
    }

    /// Reads back tightly-packed `RGBA8` pixels from `texture`.
    pub fn read_rgba8(&self, texture: &wgpu::Texture, width: u32, height: u32) -> Vec<u8> {
        if width == 0 || height == 0 {
            return Vec::new();
        }
        let row_bytes = width * 4;
        let pitch = row_bytes.div_ceil(256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("FerroUI ProGPU.Rust readback"),
            size: u64::from(pitch) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("FerroUI ProGPU.Rust readback copy"),
            });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(pitch),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(30)),
        });
        if rx.recv().ok().and_then(|r| r.ok()).is_none() {
            return vec![0u8; (row_bytes * height) as usize];
        }
        let Ok(view) = buf.slice(..).get_mapped_range() else {
            return vec![0u8; (row_bytes * height) as usize];
        };
        let mut out = Vec::with_capacity((row_bytes * height) as usize);
        for row in view.chunks_exact(pitch as usize).take(height as usize) {
            out.extend_from_slice(&row[..row_bytes as usize]);
        }
        drop(view);
        buf.unmap();
        out
    }
}

/// Pure-Rust `ProGPU.Rust` engine wrapper sharing `SharedPipelineCache` on its `ProGpuDevice`.
pub struct ProGpuEngine {
    device: Rc<ProGpuDevice>,
    engine: RefCell<NativeEngine>,
    format: TargetFormat,
    outlines_seen: Cell<u64>,
    gaming: RefCell<crate::gaming::GamingPipelineState>,
    #[cfg(not(target_os = "emscripten"))]
    pipeline_record_path: Option<std::path::PathBuf>,
    #[cfg(not(target_os = "emscripten"))]
    rendered_frames: Cell<u32>,
    #[cfg(not(target_os = "emscripten"))]
    prewarm_started: Cell<bool>,
    #[cfg(not(target_os = "emscripten"))]
    saved_pipeline_keys: Cell<u64>,
}

const REGISTRATION_OUTLINES: usize = 4096;
const REGISTRATION_SEGMENTS: usize = 1 << 18;

fn convert_counters(c: NativeFrameCounters) -> progpu_native_frame_counters {
    progpu_native_frame_counters {
        struct_size: std::mem::size_of::<progpu_native_frame_counters>() as u32,
        reserved: 0,
        frame_index: c.frame_index,
        render_pipelines_created: c.render_pipelines_created,
        compute_pipelines_created: c.compute_pipelines_created,
        pipeline_create_nanoseconds: c.pipeline_create_nanoseconds,
        shader_modules_created: c.shader_modules_created,
        shader_module_create_nanoseconds: c.shader_module_create_nanoseconds,
        render_pipelines_total: c.render_pipelines_total,
        compute_pipelines_total: c.compute_pipelines_total,
        shader_modules_total: c.shader_modules_total,
        buffer_upload_bytes: c.buffer_upload_bytes,
        buffer_write_count: c.buffer_write_count,
        texture_upload_bytes: c.texture_upload_bytes,
        texture_write_count: c.texture_write_count,
        page_shift_bytes: 0,
        render_pass_count: c.render_pass_count,
        compute_pass_count: c.compute_pass_count,
        draw_call_count: c.draw_call_count,
        dispatch_count: c.dispatch_count,
        render_bundles_replayed: 0,
        render_bundles_encoded: 0,
        submit_count: c.submit_count,
        encode_nanoseconds: c.encode_nanoseconds,
        glyphs_rasterized: c.glyphs_rasterized,
        glyph_atlas_pages: c.glyph_atlas_pages,
        glyph_atlas_evictions: c.glyph_atlas_evictions,
        glyph_atlas_growths: c.glyph_atlas_growths,
        groups_reencoded: 0,
        groups_reused: 0,
        groups_removed: 0,
        prewarm_waits: c.prewarm_waits,
        prewarm_wait_nanoseconds: c.prewarm_wait_nanoseconds,
    }
}

impl ProGpuEngine {
    /// Creates a new `NativeEngine` sharing the device's compiled shader & pipeline cache.
    pub fn new(device: &Rc<ProGpuDevice>, format: TargetFormat) -> Result<Self, ProGpuDeviceError> {
        let flags = u64::from(progpu::native_scene::wire::constants::ENGINE_TRUSTED_SCENE_STREAM);
        let engine = NativeEngine::new_shared(
            device.device(),
            device.queue(),
            format.texture_format(),
            flags,
            device.shared_pipelines(),
        )
        .map_err(|e| ProGpuDeviceError::Engine(format!("{e:?}")))?;
        let instance = Self {
            device: device.clone(),
            engine: RefCell::new(engine),
            format,
            outlines_seen: Cell::new(0),
            gaming: RefCell::new(crate::gaming::GamingPipelineState::default()),
            #[cfg(not(target_os = "emscripten"))]
            pipeline_record_path: pipeline_record_cache_path(format),
            #[cfg(not(target_os = "emscripten"))]
            rendered_frames: Cell::new(0),
            #[cfg(not(target_os = "emscripten"))]
            prewarm_started: Cell::new(false),
            #[cfg(not(target_os = "emscripten"))]
            saved_pipeline_keys: Cell::new(0),
        };
        Ok(instance)
    }

    pub(crate) fn gaming_state(&self) -> &RefCell<crate::gaming::GamingPipelineState> {
        &self.gaming
    }

    /// Loads any persisted `PGPR` pipeline record and starts background worker-thread prewarming
    /// after Frame 1 has been presented so startup never contends with shader compilation.
    #[cfg(not(target_os = "emscripten"))]
    fn maybe_prewarm_from_env(&self) {
        if !self.should_auto_prewarm() {
            return;
        }
        let Some(path) = self.pipeline_record_path.as_ref() else {
            return;
        };
        if let Ok(bytes) = std::fs::read(path) {
            if !bytes.is_empty() && self.read_pipeline_record(&bytes)
                && self.prewarm() {
                    self.prewarm_started.set(true);
                }
        }
    }

    #[cfg(not(target_os = "emscripten"))]
    fn should_auto_prewarm(&self) -> bool {
        match std::env::var("FERROUI_PROGPU_PREWARM").as_deref() {
            Ok("0") | Ok("false") | Ok("off") => return false,
            Ok("1") | Ok("true") | Ok("on") => return true,
            _ => {}
        }
        if cfg!(test) {
            return false;
        }
        !self.device.is_software_adapter
    }

    /// Starts background worker-thread prewarming after the first presented frame
    /// (0 ms startup impact) and persists the observed `PGPR` record and driver
    /// `wgpu::PipelineCache` asynchronously so warm launches benefit even on signal exit.
    #[cfg(not(target_os = "emscripten"))]
    fn note_frame_rendered(&self) {
        let frame = self.rendered_frames.get().saturating_add(1);
        self.rendered_frames.set(frame);
        if frame == 1 && !self.prewarm_started.get() && self.should_auto_prewarm() {
            self.maybe_prewarm_from_env();
            if !self.prewarm_started.get() {
                self.prewarm_started.set(true);
                let _ = self.prewarm();
            }
        }
        if frame != 2 && frame != 16 && !frame.is_multiple_of(32) {
            return;
        }
        let counters = self.engine.borrow().read_frame_counters();
        let used = counters.render_pipelines_total.saturating_add(counters.compute_pipelines_total);
        if used == 0 || (frame > 16 && used <= self.saved_pipeline_keys.get()) {
            return;
        }
        self.saved_pipeline_keys.set(used);
        if let Some(path) = self.pipeline_record_path.clone() {
            let record = self.write_pipeline_record();
            if !record.is_empty() {
                let _ = std::thread::Builder::new()
                    .name("ferroui-progpu-rust-pgpr".into())
                    .spawn(move || write_bytes_atomic(&path, &record));
            }
        }
        self.device.persist_pipeline_cache_async();
    }

    /// Creates a standalone thread-transferable `NativeEngine` sharing `pipelines` (for macOS
    /// multi-band parallel render workers in `pipelined_layer.rs`).
    #[cfg(not(target_os = "emscripten"))]
    pub(crate) fn new_raw_shared(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        pipelines: Arc<SharedPipelineCache>,
    ) -> Result<NativeEngine, ProGpuDeviceError> {
        let flags = u64::from(progpu::native_scene::wire::constants::ENGINE_TRUSTED_SCENE_STREAM);
        let engine = NativeEngine::new_shared(device, queue, format, flags, pipelines)
            .map_err(|e| ProGpuDeviceError::Engine(format!("{e:?}")))?;
        Ok(engine)
    }

    /// Synchronizes any newly registered/released glyph outlines from `outline_log` into `engine`.
    pub(crate) fn sync_outlines_into(engine: &mut NativeEngine, seen: &Cell<u64>) {
        let cursor = seen.get();
        if outline_log::last() == cursor {
            return;
        }
        let (entries, last) = outline_log::after(cursor);
        let mut outlines: Vec<wire::RegisteredGlyphOutline> = Vec::new();
        let mut segments: Vec<wire::PathSegment> = Vec::new();
        let flush = |engine: &mut NativeEngine,
                     outlines: &mut Vec<wire::RegisteredGlyphOutline>,
                     segments: &mut Vec<wire::PathSegment>| {
            if !outlines.is_empty() {
                if engine.register_glyph_outlines(outlines, segments).is_err() {
                    for o in outlines.iter() {
                        let start = o.segment_offset as usize;
                        let end = start.saturating_add(o.segment_count as usize);
                        if let Some(slice) = segments.get(start..end) {
                            let single = wire::RegisteredGlyphOutline {
                                segment_offset: 0,
                                ..*o
                            };
                            let _ = engine.register_glyph_outlines(&[single], slice);
                        }
                    }
                }
                outlines.clear();
                segments.clear();
            }
        };
        for entry in &entries {
            match entry {
                Entry::Outline(o) => {
                    if outlines.len() >= REGISTRATION_OUTLINES
                        || (!outlines.is_empty()
                            && segments.len() + o.segments.len() > REGISTRATION_SEGMENTS)
                    {
                        flush(engine, &mut outlines, &mut segments);
                    }
                    let seg_off = segments.len() as u64;
                    for s in &o.segments {
                        segments.push(wire::PathSegment {
                            p0: wire::Point { x: s.p0.x, y: s.p0.y },
                            p1: wire::Point { x: s.p1.x, y: s.p1.y },
                            p2: wire::Point { x: s.p2.x, y: s.p2.y },
                            p3: wire::Point { x: s.p3.x, y: s.p3.y },
                            kind: s.kind,
                            pad0: s.pad0,
                            pad1: s.pad1,
                            pad2: s.pad2,
                        });
                    }
                    let key = o.key();
                    outlines.push(wire::RegisteredGlyphOutline {
                        key: wire::GlyphOutlineKey {
                            face: key.face,
                            glyph: key.glyph,
                            variant: key.variant,
                        },
                        segment_offset: seg_off,
                        segment_count: o.segments.len() as u64,
                        min_x: o.min_x,
                        min_y: o.min_y,
                        max_x: o.max_x,
                        max_y: o.max_y,
                    });
                }
                Entry::Release(face) => {
                    flush(engine, &mut outlines, &mut segments);
                    let _ = engine.release_glyph_face(*face);
                }
            }
        }
        flush(engine, &mut outlines, &mut segments);
        seen.set(last);
    }

    fn sync_outlines(&self, engine: &mut NativeEngine) {
        Self::sync_outlines_into(engine, &self.outlines_seen);
    }

    /// Reads last-frame counters in the exact `progpu_native_frame_counters` telemetry shape.
    pub fn read_frame_counters(&self) -> Option<progpu_native_frame_counters> {
        Some(convert_counters(self.engine.borrow().read_frame_counters()))
    }

    /// Serializes the pipeline variant keys observed by this engine into a binary `PGPR` record.
    pub fn write_pipeline_record(&self) -> Vec<u8> {
        self.engine.borrow().write_pipeline_record()
    }

    /// Loads a previously serialized `PGPR` pipeline record into this engine.
    pub fn read_pipeline_record(&self, bytes: &[u8]) -> bool {
        !bytes.is_empty() && self.engine.borrow().read_pipeline_record(bytes) > 0
    }

    /// Starts asynchronous bounded multi-worker compilation of the pipelines listed in the loaded
    /// record (or the hot-first common UI pipeline set when no record was loaded).
    ///
    /// Worker count defaults to `clamp(available_parallelism / 2, 1, 4)` (overridable via
    /// `FERROUI_PROGPU_PREWARM_WORKERS`, clamped to `1..=4`, and fixed to `1` on Emscripten).
    pub fn prewarm(&self) -> bool {
        #[cfg(target_os = "emscripten")]
        let workers = 1usize;
        #[cfg(not(target_os = "emscripten"))]
        let workers = std::env::var("FERROUI_PROGPU_PREWARM_WORKERS")
            .ok()
            .and_then(|raw| raw.trim().parse::<usize>().ok())
            .map(|n| n.clamp(1, 4))
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|n| (n.get() / 2).clamp(1, 4))
                    .unwrap_or(2)
            });
        self.engine.borrow().start_prewarm_with_workers(workers)
    }

    /// Queries the progress of background pipeline prewarming.
    pub fn prewarm_status(&self) -> Option<progpu_native_prewarm_status> {
        let status = self.engine.borrow().prewarm_status();
        Some(progpu_native_prewarm_status {
            struct_size: std::mem::size_of::<progpu_native_prewarm_status>() as u32,
            running: u32::from(status.running),
            queued: status.queued,
            made: status.made,
            skipped: status.skipped,
            nanoseconds: status.nanoseconds,
        })
    }

    /// Waits for any in-flight background pipeline prewarm worker to finish.
    pub fn wait_prewarm(&self) {
        self.engine.borrow().wait_prewarm();
    }

    /// Borrows the `ProGpuDevice`.
    pub fn device(&self) -> &Rc<ProGpuDevice> {
        &self.device
    }

    /// Returns the target format.
    pub fn format(&self) -> TargetFormat {
        self.format
    }

    /// Releases a retained scene and its group tree.
    pub(crate) fn release_scene(&self, scene_id: u64) {
        self.engine.borrow_mut().release_scene(scene_id);
    }

    /// Installs a retained scene stream snapshot.
    pub fn update_scene(&self, stream: &[u8]) -> Result<progpu_native_scene_metrics, String> {
        let mut eng = self.engine.borrow_mut();
        eng.adopt_owner_thread();
        self.sync_outlines(&mut eng);
        eng.update_scene(stream).map_err(|e| format!("{e:?}"))?;
        Ok(convert_scene_metrics(eng.last_scene_metrics(), stream.len() as u64))
    }

    /// Binds external same-device texture views for the next render call.
    pub fn bind_external_images(&self, images: &[ExternalImage]) -> Result<(), String> {
        let views: Vec<NativeExternalImageView> = images
            .iter()
            .map(|img| NativeExternalImageView {
                resource_id: img.resource_id,
                view: img.view.clone(),
                width: img.width,
                height: img.height,
            })
            .collect();
        self.engine.borrow_mut().bind_external_images(views);
        Ok(())
    }

    /// Returns layer metrics for the last frame.
    pub(crate) fn layer_metrics(&self) -> Option<progpu_native_layer_metrics> {
        let lm = self.engine.borrow().layer_metrics();
        let mut out: progpu_native_layer_metrics = unsafe { std::mem::zeroed() };
        out.struct_size = std::mem::size_of::<progpu_native_layer_metrics>() as u32;
        out.texture_width = lm.texture_width;
        out.texture_height = lm.texture_height;
        out.allocation_count = lm.allocation_count;
        out.content_pass_count = lm.content_pass_count;
        out.composite_pass_count = lm.composite_pass_count;
        out.clip_pass_count = lm.clip_pass_count;
        out.effect_pass_count = lm.effect_pass_count;
        out.effect_allocation_count = lm.effect_allocation_count;
        out.blend_source_pass_count = lm.blend_source_pass_count;
        out.blend_source_allocation_count = lm.blend_source_allocation_count;
        Some(out)
    }

    /// Fuses a present copy onto the end of the next render command encoder.
    pub fn set_present_copy(&self, src: wgpu::Texture, dst: wgpu::Texture) {
        self.engine.borrow_mut().set_present_copy(src, dst);
    }

    /// Clears any queued present copy (e.g. if rendering fails before submission).
    pub fn clear_present_copy(&self) {
        self.engine.borrow_mut().clear_present_copy();
    }

    /// Zero-copy borrowed scene render (fast path: never copies `stream`).
    // Public API mirrors `ferroui_progpu::ProGpuEngine::render_scene_borrowed`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene_borrowed(
        &self,
        stream: &[u8],
        view: &wgpu::TextureView,
        texture: Option<&wgpu::Texture>,
        width: u32,
        height: u32,
        preserve: bool,
        clear_color: Option<progpu_native_color>,
    ) -> Result<progpu_native_scene_frame_metrics, String> {
        let mut eng = self.engine.borrow_mut();
        eng.adopt_owner_thread();
        self.sync_outlines(&mut eng);
        let frame = NativeEngineFrame {
            width,
            height,
            dpi_scale: 1.0,
            clear_color: clear_color
                .map(|c| [c.r, c.g, c.b, c.a])
                .unwrap_or([0.0, 0.0, 0.0, 0.0]),
            preserve_target: preserve,
            damage_rect: None,
            band_preculled: false,
        };
        eng.render_scene_borrowed(&frame, stream, view, texture)
            .map_err(|e| format!("{e:?}"))?;
        let metrics = convert_frame_metrics(eng.last_frame_metrics());
        drop(eng);
        #[cfg(not(target_os = "emscripten"))]
        self.note_frame_rendered();
        Ok(metrics)
    }

    /// Renders the retained scene to `view`.
    // Public API mirrors `ferroui_progpu::ProGpuEngine::render_scene`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene(
        &self,
        scene_id: u64,
        _generation: u64,
        view: &wgpu::TextureView,
        texture: Option<&wgpu::Texture>,
        width: u32,
        height: u32,
        preserve: bool,
    ) -> Result<progpu_native_scene_frame_metrics, String> {
        let mut eng = self.engine.borrow_mut();
        eng.adopt_owner_thread();
        self.sync_outlines(&mut eng);
        let frame = NativeEngineFrame {
            width,
            height,
            dpi_scale: 1.0,
            clear_color: [0.0, 0.0, 0.0, 0.0],
            preserve_target: preserve,
            damage_rect: None,
            band_preculled: false,
        };
        eng.render_scene_by_id(scene_id, &frame, view, texture)
            .map_err(|e| format!("{e:?}"))?;
        let metrics = convert_frame_metrics(eng.last_frame_metrics());
        drop(eng);
        #[cfg(not(target_os = "emscripten"))]
        self.note_frame_rendered();
        Ok(metrics)
    }

    /// One-call stream/group-delta submission and render.
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn submit_scene_stream(
        &self,
        stream: &[u8],
        view: &wgpu::TextureView,
        texture: Option<&wgpu::Texture>,
        size: (u32, u32),
        preserve: bool,
        clear_color: Option<progpu_native_color>,
    ) -> Result<progpu_native_scene_frame_metrics, String> {
        let mut eng = self.engine.borrow_mut();
        eng.adopt_owner_thread();
        self.sync_outlines(&mut eng);
        let frame = NativeEngineFrame {
            width: size.0,
            height: size.1,
            dpi_scale: 1.0,
            clear_color: clear_color
                .map(|c| [c.r, c.g, c.b, c.a])
                .unwrap_or([0.0, 0.0, 0.0, 0.0]),
            preserve_target: preserve,
            damage_rect: None,
            band_preculled: false,
        };
        let is_delta = stream.get(16..20).is_some_and(|b| {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]]) & PROGPU_NATIVE_SCENE_FLAG_GROUP_DELTA != 0
        });
        eng.submit_scene_stream(&frame, stream, view, texture).map_err(|e| {
            if is_delta {
                format!("group delta was refused: {e:?}")
            } else {
                format!("{e:?}")
            }
        })?;
        let metrics = convert_frame_metrics(eng.last_frame_metrics());
        drop(eng);
        #[cfg(not(target_os = "emscripten"))]
        self.note_frame_rendered();
        Ok(metrics)
    }

    /// Applies an atomic group-delta update.
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn apply_group_delta(
        &self,
        delta: &[u8],
    ) -> Result<progpu_native_group_delta_metrics, String> {
        let mut eng = self.engine.borrow_mut();
        eng.adopt_owner_thread();
        self.sync_outlines(&mut eng);
        let dm = eng
            .apply_group_delta(delta)
            .map_err(|e| format!("group delta was refused: {e:?}"))?;
        Ok(progpu_native_group_delta_metrics {
            struct_size: std::mem::size_of::<progpu_native_group_delta_metrics>() as u32,
            validation_error: 0,
            error_record: 0,
            record_count: dm.record_count,
            group_count: dm.group_count,
            content_bytes: dm.content_bytes,
            contents_replaced: dm.contents_replaced,
            contents_unchanged: dm.contents_unchanged,
        })
    }

    /// Renders the retained scene to `view` with an explicit clear color.
    // Public API mirrors `ferroui_progpu::ProGpuEngine::render_scene_cleared`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene_cleared(
        &self,
        scene_id: u64,
        _generation: u64,
        view: &wgpu::TextureView,
        texture: Option<&wgpu::Texture>,
        width: u32,
        height: u32,
        preserve: bool,
        clear_color: progpu_native_color,
    ) -> Result<progpu_native_scene_frame_metrics, String> {
        let mut eng = self.engine.borrow_mut();
        eng.adopt_owner_thread();
        self.sync_outlines(&mut eng);
        let frame = NativeEngineFrame {
            width,
            height,
            dpi_scale: 1.0,
            clear_color: [clear_color.r, clear_color.g, clear_color.b, clear_color.a],
            preserve_target: preserve,
            damage_rect: None,
            band_preculled: false,
        };
        eng.render_scene_by_id(scene_id, &frame, view, texture)
            .map_err(|e| format!("{e:?}"))?;
        Ok(convert_frame_metrics(eng.last_frame_metrics()))
    }

    /// Diagnostic description if a group delta was refused.
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn group_delta_refusal(&self, delta: &[u8]) -> String {
        match self.apply_group_delta(delta) {
            Ok(_) => "accepted".to_string(),
            Err(err) => err,
        }
    }

    /// Releases transient CPU/GPU staging buffers while keeping pipelines & atlases warm.
    pub fn trim_memory(&self) {
        self.engine.borrow_mut().trim_memory();
    }
}

impl Drop for ProGpuEngine {
    fn drop(&mut self) {
        #[cfg(not(target_os = "emscripten"))]
        if let Some(path) = self.pipeline_record_path.as_ref() {
            let record = self.write_pipeline_record();
            write_bytes_atomic(path, &record);
        }
    }
}

fn convert_scene_metrics(
    m: wire::Metrics,
    fallback_bytes: u64,
) -> progpu_native_scene_metrics {
    progpu_native_scene_metrics {
        struct_size: std::mem::size_of::<progpu_native_scene_metrics>() as u32,
        flags: m.flags,
        command_count: m.command_count,
        resource_count: m.resource_count,
        draw_count: m.draw_count,
        maximum_stack_depth: m.maximum_stack_depth,
        validation_error: m.validation_error,
        error_offset: m.error_offset,
        scene_id: m.scene_id,
        generation: m.generation,
        snapshot_bytes: if m.snapshot_bytes > 0 { m.snapshot_bytes } else { fallback_bytes },
        payload_bytes: m.payload_bytes,
    }
}

fn convert_frame_metrics(m: wire::FrameMetrics) -> progpu_native_scene_frame_metrics {
    progpu_native_scene_frame_metrics {
        struct_size: std::mem::size_of::<progpu_native_scene_frame_metrics>() as u32,
        command_count: m.command_count,
        draw_call_count: m.draw_call_count,
        family_switch_count: m.family_switch_count,
        submission_count: m.submission_count,
        vertex_upload_bytes: m.vertex_upload_bytes,
        index_upload_bytes: m.index_upload_bytes,
        texture_upload_bytes: m.texture_upload_bytes,
        uniform_upload_bytes: m.uniform_upload_bytes,
        coverage_staging_bytes: m.coverage_staging_bytes,
        payload_hash: m.payload_hash,
        brush_upload_bytes: m.brush_upload_bytes,
        gradient_stop_upload_bytes: m.gradient_stop_upload_bytes,
        text_style_upload_bytes: m.text_style_upload_bytes,
        color_glyph_upload_bytes: m.color_glyph_upload_bytes,
        cpu_preflight_nanoseconds: m.cpu_preflight_nanoseconds,
        cpu_resource_nanoseconds: m.cpu_resource_nanoseconds,
        cpu_encode_nanoseconds: m.cpu_encode_nanoseconds,
        cpu_flush_nanoseconds: m.cpu_flush_nanoseconds,
        cpu_finalize_nanoseconds: m.cpu_finalize_nanoseconds,
        cpu_total_nanoseconds: m.cpu_total_nanoseconds,
    }
}
