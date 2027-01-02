//! The WebGPU device and the ProGPU engines on it (docs/porting/progpu-backend.md, section 2.2).

use crate::notes;
use crate::outline_log::{self, Entry};
use ferroui_rendering_contracts::rendering::composition::frames::{GpuCompletion, GpuCompletionStatus};
use progpu_native_sys::progpu::*;
use progpu_native_sys::webgpu::*;
use std::cell::Cell;
use std::ffi::{c_char, c_void, CStr};
use std::fmt;
use std::ptr;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread::ThreadId;

/// Why a device could not be created.
#[derive(Debug)]
pub enum ProGpuDeviceError {
    /// The linked engine has another ABI version than the bindings.
    AbiMismatch,
    /// The WebGPU implementation has no adapter or no device.
    NoAdapter,
    /// The WebGPU implementation refused the device.
    NoDevice,
    /// The engine refused the device.
    Engine(progpu_native_status),
}

impl fmt::Display for ProGpuDeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProGpuDeviceError::AbiMismatch => write!(f, "the linked ProGPU engine has another ABI version than its bindings"),
            ProGpuDeviceError::NoAdapter => write!(f, "the WebGPU implementation has no adapter"),
            ProGpuDeviceError::NoDevice => write!(f, "the WebGPU implementation created no device"),
            ProGpuDeviceError::Engine(status) => write!(f, "the ProGPU engine refused the device (status {status})"),
        }
    }
}

impl std::error::Error for ProGpuDeviceError {}

/// The mark of a thread that called the WebGPU implementation: a thread-local that is destroyed
/// with the thread-locals of the thread and holds nothing.
struct ThreadMark;

impl Drop for ThreadMark {
    fn drop(&mut self) {}
}

ferroui_rendering_contracts::ferro_thread_local! {
    /// Whether the calling thread has its mark. It has no destructor, so it can be read at any
    /// time, also while the thread-locals of the thread are destroyed.
    static ENTERED: Cell<bool> = const { Cell::new(false) };
    static MARK: ThreadMark = const { ThreadMark };
}

/// Whether the thread-locals of the calling thread are being destroyed, or are gone, after the
/// thread called the WebGPU implementation.
///
/// The WebGPU implementation is not called then, and what the backend holds of it is not
/// released: with debug assertions it keeps the state of its locks in a thread-local of its own
/// (to report a lock taken twice by one thread), which a release of a device reads and which is
/// destroyed with the thread, so a release made by a destructor of another thread-local, where
/// the framework keeps its compositor and so the context of the backend, would panic inside a
/// function of the C ABI. A thread that ends with a device ends the use of the device: its
/// objects are left to the end of the process, which is where a window application gets here.
///
/// Thread-locals are destroyed in the reverse order of their first use. The mark of a thread is
/// first used after a call that takes the lock of a device ([`ProGpuDevice::enter`]), so it is
/// destroyed before the lock state of the implementation: while the mark is alive, that state is.
pub(crate) fn thread_is_ending() -> bool {
    ENTERED.get() && MARK.try_with(|_| ()).is_err()
}

/// Monotonic identifier assigned to each created [`ProGpuDevice`].
static NEXT_DEVICE_ID: AtomicU64 = AtomicU64::new(1);

/// A WebGPU device of the statically linked wgpu-native: the device the engines of the backend
/// render with ([`ProGpuEngine`]), which call WebGPU through the procedures of that
/// implementation (`resolve_webgpu_proc`).
pub struct ProGpuDevice {
    id: u64,
    instance: WGPUInstance,
    adapter: WGPUAdapter,
    device: WGPUDevice,
    queue: WGPUQueue,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    mtl_device: *mut c_void,
    lost: AtomicBool,
    /// Completions retaining producer media frames until their GPU conversion pass finishes.
    frame_reads: Mutex<Vec<GpuCompletion>>,
    /// Reusable `MapRead | CopyDst` staging buffer for `read_rgba8`, grown on demand and released
    /// on `trim_readback_staging()` / `Drop`.
    #[cfg(not(target_os = "emscripten"))]
    readback_staging: Mutex<Option<(WGPUBuffer, u64)>>,
}

/// The format of the targets an engine renders into (an engine has one, its pipelines are built
/// for it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetFormat {
    /// `RGBA8Unorm`: the offscreen targets of the backend.
    Rgba8,
    /// `BGRA8Unorm`: the drawables of a window.
    Bgra8,
    /// `RGBA16Float`: linear extended-range scRGB HDR target (`1.0` = 80 nits).
    Rgba16Float,
    /// `RGB10A2Unorm`: 10-bit HDR10 ST.2084 PQ BT.2020 target (Xbox / Windows HDR10).
    Rgb10A2Unorm,
}

impl TargetFormat {
    pub(crate) fn engine_format(self) -> u32 {
        match self {
            TargetFormat::Rgba8 => PROGPU_NATIVE_TEXTURE_FORMAT_RGBA8_UNORM,
            TargetFormat::Bgra8 => PROGPU_NATIVE_TEXTURE_FORMAT_BGRA8_UNORM,
            TargetFormat::Rgba16Float => progpu_native_sys::gaming::PROGPU_NATIVE_TEXTURE_FORMAT_RGBA16_FLOAT,
            TargetFormat::Rgb10A2Unorm => progpu_native_sys::gaming::PROGPU_NATIVE_TEXTURE_FORMAT_RGB10A2_UNORM,
        }
    }

    /// The WebGPU format.
    pub fn texture_format(self) -> WGPUTextureFormat {
        match self {
            TargetFormat::Rgba8 => WGPUTextureFormat_RGBA8Unorm,
            TargetFormat::Bgra8 => WGPUTextureFormat_BGRA8Unorm,
            TargetFormat::Rgba16Float => WGPUTextureFormat_RGBA16Float,
            TargetFormat::Rgb10A2Unorm => WGPUTextureFormat_RGB10A2Unorm,
        }
    }

    /// True if this target format encodes High Dynamic Range (HDR10 or linear scRGB) content.
    pub const fn is_hdr(self) -> bool {
        matches!(self, TargetFormat::Rgba16Float | TargetFormat::Rgb10A2Unorm)
    }
}

/// A same-device texture view a scene samples as an external image: the identity of the image
/// resource of the scene and the view bound to it for the frame.
#[derive(Clone, Copy, Debug)]
pub struct ExternalImage {
    /// The identifier of the image resource in the scene.
    pub resource_id: u64,
    /// The generation of the image resource in the scene.
    pub generation: u64,
    /// The view of the texture (borrowed for the frame; the engine retains it until the next
    /// table).
    pub view: WGPUTextureView,
    /// The width of the texture in pixels.
    pub width: u32,
    /// The height of the texture in pixels.
    pub height: u32,
}

/// An engine of ProGPU on a device: one retained scene (replaced by `update_scene`), rendered
/// into the views of textures of one format.
///
/// The engine is entered by one thread at a time. The compositor renders from more than one
/// thread under its lock (the thread of the render loop, and the thread of the window at the
/// synchronous points: a resize, the first frame), so every entry adopts the engine for the
/// calling thread when another thread entered it last (`progpu_native_engine_adopt_owner_thread`).
pub struct ProGpuEngine {
    device: Rc<ProGpuDevice>,
    engine: *mut progpu_native_engine,
    format: TargetFormat,
    thread: Cell<ThreadId>,
    /// The entry of the outline log the engine holds the glyph outlines up to.
    outlines_seen: Cell<u64>,
    #[cfg(not(target_os = "emscripten"))]
    pipeline_record_path: Option<std::path::PathBuf>,
    #[cfg(not(target_os = "emscripten"))]
    rendered_frames: Cell<u32>,
    #[cfg(not(target_os = "emscripten"))]
    prewarm_started: Cell<bool>,
    #[cfg(not(target_os = "emscripten"))]
    saved_pipeline_keys: Cell<u64>,
}

#[cfg(not(target_os = "emscripten"))]
fn shader_cache_disabled() -> bool {
    std::env::var("FERROUI_SHADER_CACHE").is_ok_and(|value| {
        matches!(value.trim().to_ascii_lowercase().as_str(), "off" | "0" | "false" | "no" | "none")
    })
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
            return Some(root.join(&exe_name).join("progpu").join(format!("cpp-{fmt}-{hash:016x}.pgpr")));
        }
    }
    Some(root.join("ferroui").join("progpu").join(format!("cpp-{fmt}-{hash:016x}.pgpr")))
}

#[cfg(not(target_os = "emscripten"))]
fn write_bytes_atomic(path: &std::path::Path, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("pgpr.tmp.{}", std::process::id()));
    if std::fs::write(&tmp, bytes).is_ok()
        && std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::write(path, bytes);
            let _ = std::fs::remove_file(&tmp);
        }
}

/// The most outlines and segments of one registration call: far below what the engine takes in
/// one call, so a long log is registered in pieces.
const REGISTRATION_OUTLINES: usize = 4096;
const REGISTRATION_SEGMENTS: usize = 1 << 18;

/// Outlines of the outline log gathered for one registration call.
#[derive(Default)]
struct Registration {
    outlines: Vec<progpu_native_registered_glyph_outline>,
    segments: Vec<progpu_native_path_segment>,
}

fn no_label() -> WGPUStringView {
    WGPUStringView { data: ptr::null(), length: 0 }
}

#[cfg(not(target_os = "emscripten"))]
unsafe extern "C" fn on_adapter(status: WGPURequestAdapterStatus, adapter: WGPUAdapter, _: WGPUStringView, slot: *mut c_void, _: *mut c_void) {
    if status == WGPURequestAdapterStatus_Success {
        // SAFETY: `slot` is the `WGPUAdapter` slot of `ProGpuDevice::new`.
        unsafe { *(slot as *mut WGPUAdapter) = adapter };
    }
}

#[cfg(not(target_os = "emscripten"))]
unsafe extern "C" fn on_device(status: WGPURequestDeviceStatus, device: WGPUDevice, _: WGPUStringView, slot: *mut c_void, _: *mut c_void) {
    if status == WGPURequestDeviceStatus_Success {
        // SAFETY: `slot` is the `WGPUDevice` slot of `ProGpuDevice::new`.
        unsafe { *(slot as *mut WGPUDevice) = device };
    }
}

#[cfg(not(target_os = "emscripten"))]
unsafe extern "C" fn on_mapped(status: WGPUMapAsyncStatus, _: WGPUStringView, slot: *mut c_void, _: *mut c_void) {
    // SAFETY: `slot` is the flag of `ProGpuDevice::read_rgba8`, alive until the callback ran.
    let flag = unsafe { &*(slot as *const std::sync::atomic::AtomicI32) };
    flag.store(if status == WGPUMapAsyncStatus_Success { 1 } else { -1 }, std::sync::atomic::Ordering::Release);
}

#[cfg(not(target_os = "emscripten"))]
unsafe extern "C" fn on_work_done(
    status: WGPUQueueWorkDoneStatus,
    _: WGPUStringView,
    userdata1: *mut c_void,
    _: *mut c_void,
) {
    if userdata1.is_null() {
        return;
    }
    // SAFETY: `userdata1` is the boxed `GpuCompletion` moved into `wgpuQueueOnSubmittedWorkDone`.
    let completion = unsafe { Box::from_raw(userdata1 as *mut GpuCompletion) };
    if status == WGPUQueueWorkDoneStatus_Success {
        completion.complete();
    } else {
        completion.mark_indeterminate();
    }
}

impl ProGpuDevice {
    fn from_handles(instance: WGPUInstance, adapter: WGPUAdapter, device: WGPUDevice, queue: WGPUQueue) -> Self {
        Self {
            id: NEXT_DEVICE_ID.fetch_add(1, Ordering::Relaxed),
            instance,
            adapter,
            device,
            queue,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            mtl_device: ptr::null_mut(),
            lost: AtomicBool::new(false),
            frame_reads: Mutex::new(Vec::new()),
            #[cfg(not(target_os = "emscripten"))]
            readback_staging: Mutex::new(None),
        }
    }

    /// Returns the host `id<MTLDevice>` this device was created on (`from_metal`), or null if
    /// created on the default WebGPU adapter without a host Metal device.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub(crate) fn metal_device(&self) -> *mut c_void {
        self.mtl_device
    }

    /// Unique identifier of this device instance for cross-thread shared frame ownership checks.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Whether this device has been marked lost.
    pub fn is_lost(&self) -> bool {
        #[cfg(target_os = "emscripten")]
        if crate::targets::browser_is_device_lost() {
            self.mark_lost();
            return true;
        }
        self.lost.load(Ordering::Acquire)
    }

    /// Marks this device lost and quarantines any still-pending frame reads.
    pub fn mark_lost(&self) {
        self.lost.store(true, Ordering::Release);
        #[cfg(target_os = "emscripten")]
        crate::targets::browser_note_device_lost();
        let mut reads = self.frame_reads.lock().unwrap_or_else(|e| e.into_inner());
        for completion in reads.drain(..) {
            completion.mark_indeterminate();
        }
    }

    /// Creates a device on the default adapter of the WebGPU implementation (or wraps the
    /// singleton JS-WebGPU binary bridge handles on `wasm32-unknown-emscripten`).
    #[cfg(target_os = "emscripten")]
    pub fn new() -> Result<Self, ProGpuDeviceError> {
        if !progpu_native_sys::abi_matches() {
            return Err(ProGpuDeviceError::AbiMismatch);
        }
        // SAFETY: returns synthetic singleton handles managed by `progpu_native_browser_bridge.cpp`.
        unsafe {
            let instance = progpu_native_sys::browser::progpu_native_browser_bridge_instance() as WGPUInstance;
            let device = progpu_native_sys::browser::progpu_native_browser_bridge_device() as WGPUDevice;
            let queue = progpu_native_sys::browser::progpu_native_browser_bridge_queue() as WGPUQueue;
            if device.is_null() || queue.is_null() {
                return Err(ProGpuDeviceError::NoDevice);
            }
            Ok(Self::from_handles(instance, ptr::null_mut(), device, queue))
        }
    }

    /// Instance flags for `wgpuCreateInstance` on Android.
    ///
    /// Passing a null `WGPUInstanceDescriptor` to `wgpu-native` uses
    /// `InstanceFlags::from_build_config()`, which enables `DEBUG` and `VALIDATION` in debug
    /// builds. On Android Vulkan drivers (notably Android 16's `vulkan.ranchu.so` / gfxstream ICD),
    /// enabling `VK_EXT_debug_utils` causes `vk_common_SetDebugUtilsObjectNameEXT` to crash with
    /// `SIGSEGV` when naming non-dispatchable `VkDescriptorSetLayout` handles (#2326).
    /// Explicitly discarding HAL labels and omitting `Debug` / `Validation` prevents the driver
    /// crash while `WGPUInstanceFlag_AllowUnderlyingNoncompliantAdapter` admits Google VROOOM's
    /// Android 18 SP-HAL (`conformanceVersion = 0.0.0.0`, #2485).
    #[cfg(any(target_os = "android", all(test, not(target_os = "emscripten"))))]
    pub(crate) const fn android_instance_flags() -> WGPUInstanceFlag {
        WGPUInstanceFlag_DiscardHalLabels | WGPUInstanceFlag_AllowUnderlyingNoncompliantAdapter
    }

    /// Parses the requested ProGPU software-driver policy from `PROGPU_SOFTWARE_DRIVER` or
    /// `FERROUI_VULKAN_SOFTWARE_DRIVER` into `progpu_native_software_driver_preference` (#2485).
    #[cfg(not(target_os = "emscripten"))]
    pub(crate) fn configured_software_driver_preference() -> (bool, u32) {
        let sw_adapter = std::env::var("PROGPU_SOFTWARE_ADAPTER")
            .ok()
            .map(|v| v.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let raw = std::env::var("PROGPU_SOFTWARE_DRIVER")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| std::env::var("FERROUI_VULKAN_SOFTWARE_DRIVER").ok())
            .or_else(|| {
                if matches!(sw_adapter.as_str(), "" | "0" | "false" | "off" | "1" | "true" | "yes") {
                    None
                } else {
                    Some(sw_adapter.clone())
                }
            });
        let pref = match raw.as_deref().map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("vrooom" | "google-vrooom" | "google_vrooom") => 1u32,
            Some("lavapipe" | "llvmpipe" | "mesa" | "mesa-lavapipe") => 2u32,
            Some("disallow" | "disallow-software" | "none" | "hardware" | "hardware-only" | "hw") => 3u32,
            _ => 0u32,
        };
        let force_fallback = !sw_adapter.is_empty()
            && !matches!(
                sw_adapter.as_str(),
                "0" | "false" | "off" | "auto" | "automatic" | "disallow" | "disallow-software" | "hardware-only" | "none" | "hardware" | "hw"
            );
        (force_fallback, pref)
    }

    /// Creates a WebGPU instance configured safely for the active platform, honoring
    /// `PROGPU_WGPU_BACKEND=vulkan` and enabling `AllowUnderlyingNoncompliantAdapter` so
    /// Google VROOOM (`conformanceVersion = 0.0.0.0`) is visible to the ranking policy (#2485).
    #[cfg(not(target_os = "emscripten"))]
    unsafe fn create_wgpu_instance() -> WGPUInstance {
        let (_, sw_pref) = Self::configured_software_driver_preference();
        let backends = match std::env::var("PROGPU_WGPU_BACKEND")
            .ok()
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("vulkan") => WGPUInstanceBackend_Vulkan,
            Some("metal") => WGPUInstanceBackend_Metal,
            Some("dx12") => WGPUInstanceBackend_DX12,
            Some("gl" | "gles") => WGPUInstanceBackend_GL,
            _ => WGPUInstanceBackend_All,
        };
        let mut extras: WGPUInstanceExtras = std::mem::zeroed();
        extras.chain = WGPUChainedStruct {
            next: ptr::null_mut(),
            sType: WGPUSType_InstanceExtras as WGPUSType,
        };
        extras.backends = backends;
        #[cfg(target_os = "android")]
        {
            extras.flags = Self::android_instance_flags();
            if sw_pref == 3 {
                extras.flags &= !WGPUInstanceFlag_AllowUnderlyingNoncompliantAdapter;
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            extras.flags = if sw_pref == 3 {
                WGPUInstanceFlag_Default
            } else {
                WGPUInstanceFlag_Default | WGPUInstanceFlag_AllowUnderlyingNoncompliantAdapter
            };
        }
        let mut desc: WGPUInstanceDescriptor = std::mem::zeroed();
        desc.nextInChain = &mut extras.chain as *mut WGPUChainedStruct;
        wgpuCreateInstance(&desc)
    }

    /// Selects the highest-ranked adapter using ProGPU's C ABI three-way ranking policy
    /// (`progpu_native_adapter_score_candidate`), keeping hardware GPUs strictly ahead of CPU
    /// software ICDs unless `--software-adapter` / `PROGPU_SOFTWARE_ADAPTER=1` or an explicit
    /// software driver preference is requested (#2485).
    #[cfg(not(target_os = "emscripten"))]
    unsafe fn select_ranked_adapter(instance: WGPUInstance) -> WGPUAdapter {
        let (force_fallback, sw_pref) = Self::configured_software_driver_preference();
        let mut enum_opts: WGPUInstanceEnumerateAdapterOptions = std::mem::zeroed();
        enum_opts.backends = match std::env::var("PROGPU_WGPU_BACKEND")
            .ok()
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("vulkan") => WGPUInstanceBackend_Vulkan,
            Some("metal") => WGPUInstanceBackend_Metal,
            Some("dx12") => WGPUInstanceBackend_DX12,
            Some("gl" | "gles") => WGPUInstanceBackend_GL,
            _ => WGPUInstanceBackend_All,
        };
        let string_view_to_cstring = |view: WGPUStringView| -> Option<std::ffi::CString> {
            if view.data.is_null() {
                return None;
            }
            if view.length == usize::MAX {
                let cstr = std::ffi::CStr::from_ptr(view.data);
                return std::ffi::CString::new(cstr.to_bytes()).ok();
            }
            if view.length == 0 {
                return None;
            }
            let slice = std::slice::from_raw_parts(view.data as *const u8, view.length);
            std::ffi::CString::new(String::from_utf8_lossy(slice).replace('\0', "")).ok()
        };
        let count = wgpuInstanceEnumerateAdapters(instance, &enum_opts, ptr::null_mut());
        if count > 0 {
            let mut adapters = vec![ptr::null_mut(); count];
            let filled = wgpuInstanceEnumerateAdapters(instance, &enum_opts, adapters.as_mut_ptr());
            adapters.truncate(filled);
            let mut best_index: Option<usize> = None;
            let mut best_score = i32::MIN;
            for (idx, &cand) in adapters.iter().enumerate() {
                if cand.is_null() {
                    continue;
                }
                let mut info: WGPUAdapterInfo = std::mem::zeroed();
                if wgpuAdapterGetInfo(cand, &mut info) != WGPUStatus_Success {
                    continue;
                }
                #[allow(non_upper_case_globals)]
                let mapped_type = match info.adapterType {
                    WGPUAdapterType_DiscreteGPU => 0u32,
                    WGPUAdapterType_IntegratedGPU => 1u32,
                    WGPUAdapterType_CPU => 3u32,
                    _ => 4u32,
                };
                let name = string_view_to_cstring(info.device);
                let desc = string_view_to_cstring(info.description);
                let score = progpu_native_adapter_score_candidate(
                    mapped_type,
                    name.as_ref().map_or(ptr::null(), |s| s.as_ptr()),
                    desc.as_ref().map_or(ptr::null(), |s| s.as_ptr()),
                    0,
                    u8::from(force_fallback),
                    sw_pref,
                );
                wgpuAdapterInfoFreeMembers(info);
                if score >= 0 && score > best_score {
                    best_score = score;
                    best_index = Some(idx);
                }
            }
            let chosen = best_index.map(|i| adapters[i]).unwrap_or(ptr::null_mut());
            for (idx, cand) in adapters.into_iter().enumerate() {
                if !cand.is_null() && Some(idx) != best_index {
                    wgpuAdapterRelease(cand);
                }
            }
            // Do not bypass explicit policy rejections by falling through to wgpuInstanceRequestAdapter.
            return chosen;
        }
        if sw_pref == 3 {
            return ptr::null_mut();
        }
        let mut adapter: WGPUAdapter = ptr::null_mut();
        let mut adapter_options: WGPURequestAdapterOptions = std::mem::zeroed();
        adapter_options.powerPreference = WGPUPowerPreference_HighPerformance;
        adapter_options.forceFallbackAdapter = u32::from(force_fallback);
        wgpuInstanceRequestAdapter(
            instance,
            &adapter_options,
            WGPURequestAdapterCallbackInfo {
                nextInChain: ptr::null_mut(),
                mode: WGPUCallbackMode_AllowSpontaneous,
                callback: Some(on_adapter),
                userdata1: &mut adapter as *mut _ as *mut c_void,
                userdata2: ptr::null_mut(),
            },
        );
        wgpuInstanceProcessEvents(instance);
        adapter
    }

    /// Creates a device on the highest-ranked adapter of the WebGPU implementation.
    #[cfg(not(target_os = "emscripten"))]
    pub fn new() -> Result<Self, ProGpuDeviceError> {
        crate::metal_libraries::install();
        if !progpu_native_sys::abi_matches() {
            return Err(ProGpuDeviceError::AbiMismatch);
        }
        // SAFETY: the calls of the WebGPU C ABI with the handles they return; the callbacks of
        // the requests write the slots they are given and run before the events are processed.
        unsafe {
            let instance = Self::create_wgpu_instance();
            if instance.is_null() {
                return Err(ProGpuDeviceError::NoAdapter);
            }
            let adapter = Self::select_ranked_adapter(instance);
            if adapter.is_null() {
                wgpuInstanceRelease(instance);
                return Err(ProGpuDeviceError::NoAdapter);
            }
            // Request only the explicit limits ProGPU needs (initialized with `0xFF` = undefined)
            // clamped against the adapter's reported limits so mobile/Android Vulkan drivers do
            // not reject verbatim-copied extension/downlevel limit fields.
            let mut adapter_limits: WGPULimits = std::mem::zeroed();
            let has_adapter_limits = wgpuAdapterGetLimits(adapter, &mut adapter_limits) == WGPUStatus_Success;
            let mut limits: WGPULimits = std::mem::zeroed();
            std::ptr::write_bytes(&mut limits as *mut WGPULimits as *mut u8, 0xFF, std::mem::size_of::<WGPULimits>());
            limits.nextInChain = ptr::null_mut();
            limits.maxStorageBuffersPerShaderStage = if has_adapter_limits && adapter_limits.maxStorageBuffersPerShaderStage > 0 {
                8.min(adapter_limits.maxStorageBuffersPerShaderStage)
            } else {
                8
            };
            if has_adapter_limits && adapter_limits.maxBufferSize > 0 {
                limits.maxBufferSize = (256 * 1024 * 1024u64).min(adapter_limits.maxBufferSize);
            }
            if has_adapter_limits && adapter_limits.maxTextureDimension2D > 0 {
                limits.maxTextureDimension2D = 8192u32.min(adapter_limits.maxTextureDimension2D);
            }
            let mut dev_desc: WGPUDeviceDescriptor = std::mem::zeroed();
            dev_desc.requiredLimits = &limits;
            let mut required_features: Vec<WGPUFeatureName> = Vec::new();
            #[cfg(windows)]
            let has_passthrough = wgpuAdapterHasFeature(
                adapter,
                WGPUNativeFeature_PassthroughShaders as WGPUFeatureName,
            ) != 0;
            #[cfg(windows)]
            if has_passthrough {
                required_features.push(WGPUNativeFeature_PassthroughShaders as WGPUFeatureName);
            }
            #[cfg(windows)]
            {
                if wgpuAdapterHasFeature(
                    adapter,
                    WGPUNativeFeature_TextureFormatNv12 as WGPUFeatureName,
                ) != 0
                {
                    required_features.push(WGPUNativeFeature_TextureFormatNv12 as WGPUFeatureName);
                }
                if wgpuAdapterHasFeature(
                    adapter,
                    WGPUNativeFeature_TextureFormatP010 as WGPUFeatureName,
                ) != 0
                {
                    required_features.push(WGPUNativeFeature_TextureFormatP010 as WGPUFeatureName);
                }
            }
            if wgpuAdapterHasFeature(
                adapter,
                WGPUNativeFeature_TextureFormat16bitNorm as WGPUFeatureName,
            ) != 0
            {
                required_features.push(WGPUNativeFeature_TextureFormat16bitNorm as WGPUFeatureName);
            }
            if !required_features.is_empty() {
                dev_desc.requiredFeatureCount = required_features.len();
                dev_desc.requiredFeatures = required_features.as_ptr();
            }
            // Linux DRM DMA-BUF Vulkan device helper is Linux-only (Android uses AHardwareBuffer).
            #[cfg(target_os = "linux")]
            let mut device: WGPUDevice = wgpuAdapterCreateDeviceWithVulkanDmaBuf(adapter, &dev_desc);
            #[cfg(not(target_os = "linux"))]
            let mut device: WGPUDevice = ptr::null_mut();
            if device.is_null() {
                wgpuAdapterRequestDevice(
                    adapter,
                    &dev_desc,
                    WGPURequestDeviceCallbackInfo {
                        nextInChain: ptr::null_mut(),
                        mode: WGPUCallbackMode_AllowSpontaneous,
                        callback: Some(on_device),
                        userdata1: &mut device as *mut _ as *mut c_void,
                        userdata2: ptr::null_mut(),
                    },
                );
                wgpuInstanceProcessEvents(instance);
            }
            #[cfg(windows)]
            let mut passthrough_enabled = has_passthrough && !device.is_null();
            if device.is_null() && dev_desc.requiredFeatureCount > 0 {
                dev_desc.requiredFeatureCount = 0;
                dev_desc.requiredFeatures = ptr::null();
                #[cfg(target_os = "linux")]
                {
                    device = wgpuAdapterCreateDeviceWithVulkanDmaBuf(adapter, &dev_desc);
                }
                if device.is_null() {
                    wgpuAdapterRequestDevice(
                        adapter,
                        &dev_desc,
                        WGPURequestDeviceCallbackInfo {
                            nextInChain: ptr::null_mut(),
                            mode: WGPUCallbackMode_AllowSpontaneous,
                            callback: Some(on_device),
                            userdata1: &mut device as *mut _ as *mut c_void,
                            userdata2: ptr::null_mut(),
                        },
                    );
                    wgpuInstanceProcessEvents(instance);
                }
                #[cfg(windows)]
                {
                    passthrough_enabled = false;
                }
            }
            if device.is_null() {
                wgpuAdapterRelease(adapter);
                wgpuInstanceRelease(instance);
                return Err(ProGpuDeviceError::NoDevice);
            }
            let queue = wgpuDeviceGetQueue(device);
            let device = Self::from_handles(instance, adapter, device, queue);
            device.enter();
            #[cfg(windows)]
            crate::dxbc_cache::install(
                device.device,
                device.backend_type(),
                passthrough_enabled,
                shader_cache_disabled(),
            );
            Ok(device)
        }
    }

    /// Creates the device on a host's Metal device, with the host's command queue of it: the
    /// device of a window platform that presents its own frames (the drawables of its layer,
    /// inside its window's Core Animation transaction), so a frame an engine renders is committed
    /// to the queue before the host commits its presentation.
    ///
    /// The queue has to allow the command buffers of a whole frame at once: the WebGPU
    /// implementation keeps them (two for each render pass with wgpu) until the frame is
    /// submitted, and a queue with the default capacity of 64 blocks the thread that asks for one
    /// more. A host makes its queue with the capacity the implementation gives its own queues
    /// (4096).
    ///
    /// # Safety
    /// `mtl_device` is a live `id<MTLDevice>` and `mtl_queue` a live `id<MTLCommandQueue>` of it;
    /// both are retained by the device.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub unsafe fn from_metal(mtl_device: *mut c_void, mtl_queue: *mut c_void) -> Result<Self, ProGpuDeviceError> {
        crate::metal_libraries::install();
        if !progpu_native_sys::abi_matches() {
            return Err(ProGpuDeviceError::AbiMismatch);
        }
        // SAFETY: the calls of the WebGPU C ABI with the handles they return; the host objects are
        // valid (the contract of this function).
        unsafe {
            let instance = wgpuCreateInstance(ptr::null());
            if instance.is_null() {
                return Err(ProGpuDeviceError::NoAdapter);
            }
            // Request at least 8 storage buffers per shader stage so ProGPU's 5-storage-buffer
            // compute path rasterizer never hits `wgpu-native`'s downlevel fallback limit (4) on
            // iOS Simulator or mobile Metal devices.
            let mut limits: WGPULimits = std::mem::zeroed();
            std::ptr::write_bytes(&mut limits as *mut WGPULimits as *mut u8, 0xFF, std::mem::size_of::<WGPULimits>());
            limits.nextInChain = ptr::null_mut();
            limits.maxStorageBuffersPerShaderStage = 8;
            let mut dev_desc: WGPUDeviceDescriptor = std::mem::zeroed();
            dev_desc.requiredLimits = &limits;
            let device = wgpuInstanceCreateDeviceFromMetal(instance, mtl_device, mtl_queue, &dev_desc);
            if device.is_null() {
                wgpuInstanceRelease(instance);
                return Err(ProGpuDeviceError::NoDevice);
            }
            let queue = wgpuDeviceGetQueue(device);
            let mut device = Self::from_handles(instance, ptr::null_mut(), device, queue);
            device.mtl_device = mtl_device;
            device.enter();
            Ok(device)
        }
    }

    /// Marks the calling thread as one that calls the WebGPU implementation, at its first entry
    /// (see [`thread_is_ending`]). The device is polled without waiting first, which takes the
    /// lock of the device once, so the lock state the implementation keeps for the thread exists
    /// before the mark does.
    pub(crate) fn enter(&self) {
        #[cfg(not(target_os = "emscripten"))]
        if !ENTERED.get() {
            // SAFETY: the device is alive; a poll that does not wait only completes what the
            // device has finished.
            unsafe { wgpuDevicePoll(self.device, 0, ptr::null()) };
            MARK.with(|_| ());
            ENTERED.set(true);
        }
    }

    /// Wraps a host's two-dimensional `id<MTLTexture>` of the device's Metal device as a texture
    /// of the device (one level and one sample, with the usages the host's texture allows:
    /// `usage`), with a view an engine renders into: the texture of a drawable, wrapped for the
    /// frame. Its content is treated as uninitialized.
    ///
    /// # Safety
    /// `mtl_texture` is a live `id<MTLTexture>` of the device's Metal device of that size and
    /// format, which its owner does not destroy while the texture is in use.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub unsafe fn wrap_metal_texture(
        &self,
        mtl_texture: *mut c_void,
        width: u32,
        height: u32,
        format: WGPUTextureFormat,
        usage: WGPUTextureUsage,
    ) -> Option<(WGPUTexture, WGPUTextureView)> {
        self.enter();
        // SAFETY: the texture is valid (the contract of this function); the descriptor is borrowed.
        unsafe {
            let texture = wgpuDeviceCreateTextureFromMetal(
                self.device,
                mtl_texture,
                &WGPUTextureDescriptor {
                    nextInChain: ptr::null_mut(),
                    label: no_label(),
                    usage,
                    dimension: WGPUTextureDimension_2D,
                    size: WGPUExtent3D { width, height, depthOrArrayLayers: 1 },
                    format,
                    mipLevelCount: 1,
                    sampleCount: 1,
                    viewFormatCount: 0,
                    viewFormats: ptr::null(),
                },
            );
            if texture.is_null() {
                return None;
            }
            Some((texture, wgpuTextureCreateView(texture, ptr::null())))
        }
    }

    /// Wraps a host Metal texture (`id<MTLTexture>`) without allocating a `WGPUTextureView`, for
    /// copy-only present blits that have no overlay commands to render into the drawable.
    ///
    /// # Safety
    /// `mtl_texture` is a live `id<MTLTexture>` of the device's Metal device of that size and
    /// format, which its owner does not destroy while the texture is in use.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub unsafe fn wrap_metal_texture_only(
        &self,
        mtl_texture: *mut c_void,
        width: u32,
        height: u32,
        format: WGPUTextureFormat,
        usage: WGPUTextureUsage,
    ) -> Option<WGPUTexture> {
        self.enter();
        // SAFETY: the texture is valid (the contract of this function); the descriptor is borrowed.
        unsafe {
            let texture = wgpuDeviceCreateTextureFromMetal(
                self.device,
                mtl_texture,
                &WGPUTextureDescriptor {
                    nextInChain: ptr::null_mut(),
                    label: no_label(),
                    usage,
                    dimension: WGPUTextureDimension_2D,
                    size: WGPUExtent3D { width, height, depthOrArrayLayers: 1 },
                    format,
                    mipLevelCount: 1,
                    sampleCount: 1,
                    viewFormatCount: 0,
                    viewFormats: ptr::null(),
                },
            );
            (!texture.is_null()).then_some(texture)
        }
    }

    /// Releases a texture handle created by [`wrap_metal_texture_only`].
    ///
    /// # Safety
    /// `texture` is null or a texture of this device that the caller owns and gives up here: it
    /// is not used after the call.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub unsafe fn release_texture_only(&self, texture: WGPUTexture) {
        if thread_is_ending() {
            return;
        }
        // SAFETY: the handle is owned by the caller, which gives it up here (the contract).
        unsafe {
            if !texture.is_null() {
                wgpuTextureRelease(texture);
            }
        }
    }

    /// Releases a texture of the device and its view (`create_target`, `wrap_metal_texture`).
    ///
    /// # Safety
    /// `texture` and `view` are live handles of this device (a texture and a view of it) that
    /// the caller owns and gives up here: neither is used after the call.
    pub unsafe fn release_texture(&self, texture: WGPUTexture, view: WGPUTextureView) {
        if thread_is_ending() {
            return;
        }
        // SAFETY: the handles are owned by the caller, which gives them up here (the contract).
        unsafe {
            wgpuTextureViewRelease(view);
            wgpuTextureRelease(texture);
        }
    }

    /// Releases only a `WGPUTextureView` whose underlying `WGPUTexture` is owned elsewhere (for
    /// example a per-plane view of a single opened planar NV12/P010 texture).
    ///
    /// # Safety
    /// `view` is null or a live `WGPUTextureView` of this device that the caller owns and gives up.
    pub unsafe fn release_texture_view_only(&self, view: WGPUTextureView) {
        if thread_is_ending() || view.is_null() {
            return;
        }
        // SAFETY: `view` is owned by the caller, which gives it up here.
        unsafe {
            wgpuTextureViewRelease(view);
        }
    }

    /// Destroys an owned GPU texture allocation and releases its WebGPU handles immediately so
    /// Browser WebGPU and native backends reclaim VRAM deterministically without waiting on GC.
    ///
    /// # Safety
    /// `texture` and `view` must be owned handles created on this device (not borrowed/external).
    pub unsafe fn destroy_and_release_texture(&self, texture: WGPUTexture, view: WGPUTextureView) {
        if thread_is_ending() {
            return;
        }
        // SAFETY: the handles are owned by the caller, which gives them up here.
        unsafe {
            wgpuTextureViewRelease(view);
            wgpuTextureDestroy(texture);
            wgpuTextureRelease(texture);
        }
    }

    /// Drives pending WebGPU destruction/completion callbacks without blocking so destroyed GPU
    /// textures are returned promptly to the driver/OS.
    pub(crate) fn poll_nonblocking(&self) {
        #[cfg(not(target_os = "emscripten"))]
        if !thread_is_ending() {
            self.enter();
            // SAFETY: `self.device` is live; non-blocking poll retires finished GPU allocations.
            unsafe { wgpuDevicePoll(self.device, 0, ptr::null()) };
        }
    }

    /// Reports whether the underlying WebGPU adapter is a software/CPU rasterizer (e.g. lavapipe,
    /// SwiftShader, Microsoft Basic Render Driver / WARP).
    #[cfg(not(target_os = "emscripten"))]
    pub(crate) fn is_software_adapter(&self) -> bool {
        if self.adapter.is_null() {
            return false;
        }
        self.enter();
        // SAFETY: `self.adapter` is live; `info` is zero-initialized and its members are freed.
        unsafe {
            let mut info: WGPUAdapterInfo = std::mem::zeroed();
            if wgpuAdapterGetInfo(self.adapter, &mut info) != WGPUStatus_Success {
                return false;
            }
            let is_cpu = info.adapterType == WGPUAdapterType_CPU;
            wgpuAdapterInfoFreeMembers(info);
            is_cpu
        }
    }

    /// Reports the underlying WebGPU adapter backend type (`Vulkan`, `D3D12`, `OpenGLES`, etc.).
    #[cfg(any(target_os = "linux", target_os = "android", windows))]
    pub(crate) fn backend_type(&self) -> WGPUBackendType {
        if self.adapter.is_null() {
            return WGPUBackendType_Undefined;
        }
        self.enter();
        // SAFETY: `self.adapter` is live; `info` is zero-initialized and its members are freed.
        unsafe {
            let mut info: WGPUAdapterInfo = std::mem::zeroed();
            if wgpuAdapterGetInfo(self.adapter, &mut info) != WGPUStatus_Success {
                return WGPUBackendType_Undefined;
            }
            let backend = info.backendType;
            wgpuAdapterInfoFreeMembers(info);
            backend
        }
    }

    /// Returns the 8-byte little-endian Direct3D 12 adapter LUID when backed by DX12.
    #[cfg(windows)]
    pub(crate) fn dx12_adapter_luid(&self) -> Option<[u8; 8]> {
        self.enter();
        let mut luid = [0u8; 8];
        // SAFETY: `self.device` is live and `luid` has room for 8 bytes.
        let ok = unsafe { wgpuDeviceGetDx12AdapterLuid(self.device, luid.as_mut_ptr()) };
        (ok != 0).then_some(luid)
    }

    /// Opens a Direct3D 11/12 shared NT handle (`D3D11_TEXTURE_NT_HANDLE`) as a sampled 2D
    /// WebGPU texture on this DX12 device.
    ///
    /// # Safety
    /// `nt_handle` must be a valid NT handle of a 2D texture on the same adapter matching
    /// `(width, height, format)` whose producer copy has completed.
    #[cfg(windows)]
    pub(crate) unsafe fn create_texture_from_dx12_shared_handle(
        &self,
        nt_handle: *mut c_void,
        width: u32,
        height: u32,
        format: WGPUTextureFormat,
    ) -> Option<(WGPUTexture, WGPUTextureView)> {
        if nt_handle.is_null() || width == 0 || height == 0 {
            return None;
        }
        self.enter();
        let desc = WGPUTextureDescriptor {
            nextInChain: ptr::null_mut(),
            label: no_label(),
            usage: WGPUTextureUsage_TextureBinding,
            dimension: WGPUTextureDimension_2D,
            size: WGPUExtent3D { width, height, depthOrArrayLayers: 1 },
            format,
            mipLevelCount: 1,
            sampleCount: 1,
            viewFormatCount: 0,
            viewFormats: ptr::null(),
        };
        // SAFETY: caller guarantees `nt_handle` and dimensions; descriptor is borrowed for the call.
        unsafe {
            let texture = wgpuDeviceCreateTextureFromDx12SharedHandle(self.device, nt_handle, &desc);
            if texture.is_null() {
                return None;
            }
            let view = wgpuTextureCreateView(texture, ptr::null());
            if view.is_null() {
                wgpuTextureRelease(texture);
                return None;
            }
            Some((texture, view))
        }
    }

    /// Opens a single-handle planar (`NV12` or `P010`) Direct3D 11/12 shared NT handle ONCE and
    /// creates separate `Plane0Only` (Y) and `Plane1Only` (UV) texture views on the single opened
    /// texture so the NT handle is never opened twice with mismatched single-plane descriptors.
    ///
    /// # Safety
    /// `nt_handle` must be a valid NT handle of a planar 2D texture on the same adapter matching
    /// `(width, height, planar_format)` whose producer copy has completed.
    #[cfg(windows)]
    pub(crate) unsafe fn create_planar_textures_from_dx12_shared_handle(
        &self,
        nt_handle: *mut c_void,
        width: u32,
        height: u32,
        planar_format: WGPUTextureFormat,
        luma_format: WGPUTextureFormat,
        chroma_format: WGPUTextureFormat,
    ) -> Option<(WGPUTexture, WGPUTextureView, WGPUTextureView)> {
        // WebGPU C ABI plane aspect ordinals (`Plane0Only = 4`, `Plane1Only = 5`).
        const WGPU_TEXTURE_ASPECT_PLANE0_ONLY: WGPUTextureAspect = 4;
        const WGPU_TEXTURE_ASPECT_PLANE1_ONLY: WGPUTextureAspect = 5;
        if nt_handle.is_null() || width == 0 || height == 0 {
            return None;
        }
        self.enter();
        let view_formats = [luma_format, chroma_format];
        let desc = WGPUTextureDescriptor {
            nextInChain: ptr::null_mut(),
            label: no_label(),
            usage: WGPUTextureUsage_TextureBinding,
            dimension: WGPUTextureDimension_2D,
            size: WGPUExtent3D { width, height, depthOrArrayLayers: 1 },
            format: planar_format,
            mipLevelCount: 1,
            sampleCount: 1,
            viewFormatCount: view_formats.len(),
            viewFormats: view_formats.as_ptr(),
        };
        // SAFETY: caller guarantees `nt_handle` and dimensions; descriptors are borrowed for the call.
        unsafe {
            let texture = wgpuDeviceCreateTextureFromDx12SharedHandle(self.device, nt_handle, &desc);
            if texture.is_null() {
                return None;
            }
            let luma_desc = WGPUTextureViewDescriptor {
                nextInChain: ptr::null_mut(),
                label: no_label(),
                format: luma_format,
                dimension: WGPUTextureViewDimension_2D,
                baseMipLevel: 0,
                mipLevelCount: 1,
                baseArrayLayer: 0,
                arrayLayerCount: 1,
                aspect: WGPU_TEXTURE_ASPECT_PLANE0_ONLY,
                usage: WGPUTextureUsage_TextureBinding,
            };
            let chroma_desc = WGPUTextureViewDescriptor {
                nextInChain: ptr::null_mut(),
                label: no_label(),
                format: chroma_format,
                dimension: WGPUTextureViewDimension_2D,
                baseMipLevel: 0,
                mipLevelCount: 1,
                baseArrayLayer: 0,
                arrayLayerCount: 1,
                aspect: WGPU_TEXTURE_ASPECT_PLANE1_ONLY,
                usage: WGPUTextureUsage_TextureBinding,
            };
            // Guard against WebGPU C providers whose aspect mapper rejects Plane0Only/Plane1Only.
            let views = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let luma_view = wgpuTextureCreateView(texture, &luma_desc);
                if luma_view.is_null() {
                    return None;
                }
                let chroma_view = wgpuTextureCreateView(texture, &chroma_desc);
                if chroma_view.is_null() {
                    wgpuTextureViewRelease(luma_view);
                    return None;
                }
                Some((luma_view, chroma_view))
            }));
            match views {
                Ok(Some((luma_view, chroma_view))) => Some((texture, luma_view, chroma_view)),
                _ => {
                    wgpuTextureRelease(texture);
                    None
                }
            }
        }
    }

    /// Returns the 16-byte Vulkan physical device UUID when backed by Vulkan.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub(crate) fn vulkan_device_uuid(&self) -> Option<[u8; 16]> {
        self.enter();
        let mut uuid = [0u8; 16];
        // SAFETY: `self.device` is live and `uuid` has room for 16 bytes.
        let ok = unsafe { wgpuDeviceGetVulkanDeviceUuid(self.device, uuid.as_mut_ptr()) };
        (ok != 0).then_some(uuid)
    }

    /// Enumerates Vulkan device extensions advertised by the physical device matching this
    /// `ProGpuDevice`'s Vulkan UUID (used to probe Android `AHardwareBuffer` interop capabilities).
    #[cfg(any(target_os = "android", all(target_os = "linux", test)))]
    pub(crate) fn vulkan_enabled_extensions(&self) -> Vec<String> {
        if self.backend_type() != WGPUBackendType_Vulkan {
            return Vec::new();
        }
        let Some(target_uuid) = self.vulkan_device_uuid() else {
            return Vec::new();
        };

        const RTLD_NOW: i32 = 2;
        const VK_SUCCESS: i32 = 0;
        const VK_INCOMPLETE: i32 = 5;
        const VK_API_VERSION_1_1: u32 = (1 << 22) | (1 << 12);
        const VK_STRUCTURE_TYPE_APPLICATION_INFO: u32 = 0;
        const VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO: u32 = 1;
        const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2: u32 = 1_000_059_001;
        const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ID_PROPERTIES: u32 = 1_000_071_004;

        #[repr(C)]
        struct VkApplicationInfo {
            s_type: u32,
            p_next: *const c_void,
            p_application_name: *const c_char,
            application_version: u32,
            p_engine_name: *const c_char,
            engine_version: u32,
            api_version: u32,
        }

        #[repr(C)]
        struct VkInstanceCreateInfo {
            s_type: u32,
            p_next: *const c_void,
            flags: u32,
            p_application_info: *const VkApplicationInfo,
            enabled_layer_count: u32,
            pp_enabled_layer_names: *const *const c_char,
            enabled_extension_count: u32,
            pp_enabled_extension_names: *const *const c_char,
        }

        #[repr(C)]
        struct VkPhysicalDeviceIDProperties {
            s_type: u32,
            p_next: *mut c_void,
            device_uuid: [u8; 16],
            driver_uuid: [u8; 16],
            device_luid: [u8; 8],
            device_node_mask: u32,
            device_luid_valid: u32,
        }

        #[repr(C)]
        struct VkPhysicalDeviceProperties2 {
            s_type: u32,
            p_next: *mut c_void,
            // Actual `VkPhysicalDeviceProperties` is 824 bytes on 64-bit; 1024 bytes of 8-byte
            // aligned storage safely accommodates any platform padding.
            _properties_storage: [u64; 128],
        }

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct VkExtensionProperties {
            extension_name: [c_char; 256],
            spec_version: u32,
        }

        type PfnVkGetInstanceProcAddr =
            unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_void;
        type PfnVkCreateInstance =
            unsafe extern "C" fn(*const VkInstanceCreateInfo, *const c_void, *mut *mut c_void) -> i32;
        type PfnVkDestroyInstance = unsafe extern "C" fn(*mut c_void, *const c_void);
        type PfnVkEnumeratePhysicalDevices =
            unsafe extern "C" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32;
        type PfnVkGetPhysicalDeviceProperties2 =
            unsafe extern "C" fn(*mut c_void, *mut VkPhysicalDeviceProperties2);
        type PfnVkEnumerateDeviceExtensionProperties =
            unsafe extern "C" fn(*mut c_void, *const c_char, *mut u32, *mut VkExtensionProperties) -> i32;

        unsafe extern "C" {
            fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
            fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
            fn dlclose(handle: *mut c_void) -> i32;
        }

        #[cfg(target_os = "android")]
        let lib_names: &[&[u8]] = &[b"libvulkan.so\0"];
        #[cfg(not(target_os = "android"))]
        let lib_names: &[&[u8]] = &[b"libvulkan.so.1\0", b"libvulkan.so\0"];

        // SAFETY: dynamically opens the Vulkan loader, creates a temporary Vulkan 1.1 instance
        // strictly for read-only physical-device UUID matching and extension enumeration, and
        // releases both instance and loader handle before returning.
        unsafe {
            let mut lib = ptr::null_mut();
            for name in lib_names {
                lib = dlopen(name.as_ptr().cast(), RTLD_NOW);
                if !lib.is_null() {
                    break;
                }
            }
            if lib.is_null() {
                return Vec::new();
            }
            let mut result = Vec::new();
            let get_proc_ptr = dlsym(lib, b"vkGetInstanceProcAddr\0".as_ptr().cast());
            if !get_proc_ptr.is_null() {
                let get_proc: PfnVkGetInstanceProcAddr = std::mem::transmute(get_proc_ptr);
                let create_ptr = get_proc(ptr::null_mut(), b"vkCreateInstance\0".as_ptr().cast());
                if !create_ptr.is_null() {
                    let create_instance: PfnVkCreateInstance = std::mem::transmute(create_ptr);
                    let app_info = VkApplicationInfo {
                        s_type: VK_STRUCTURE_TYPE_APPLICATION_INFO,
                        p_next: ptr::null(),
                        p_application_name: ptr::null(),
                        application_version: 0,
                        p_engine_name: ptr::null(),
                        engine_version: 0,
                        api_version: VK_API_VERSION_1_1,
                    };
                    let create_info = VkInstanceCreateInfo {
                        s_type: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
                        p_next: ptr::null(),
                        flags: 0,
                        p_application_info: &app_info,
                        enabled_layer_count: 0,
                        pp_enabled_layer_names: ptr::null(),
                        enabled_extension_count: 0,
                        pp_enabled_extension_names: ptr::null(),
                    };
                    let mut vk_instance = ptr::null_mut();
                    if create_instance(&create_info, ptr::null(), &mut vk_instance) == VK_SUCCESS
                        && !vk_instance.is_null()
                    {
                        let destroy_ptr = get_proc(vk_instance, b"vkDestroyInstance\0".as_ptr().cast());
                        let enum_devs_ptr =
                            get_proc(vk_instance, b"vkEnumeratePhysicalDevices\0".as_ptr().cast());
                        let get_props2_ptr =
                            get_proc(vk_instance, b"vkGetPhysicalDeviceProperties2\0".as_ptr().cast());
                        let enum_exts_ptr = get_proc(
                            vk_instance,
                            b"vkEnumerateDeviceExtensionProperties\0".as_ptr().cast(),
                        );

                        if !enum_devs_ptr.is_null()
                            && !get_props2_ptr.is_null()
                            && !enum_exts_ptr.is_null()
                        {
                            let enum_devs: PfnVkEnumeratePhysicalDevices =
                                std::mem::transmute(enum_devs_ptr);
                            let get_props2: PfnVkGetPhysicalDeviceProperties2 =
                                std::mem::transmute(get_props2_ptr);
                            let enum_exts: PfnVkEnumerateDeviceExtensionProperties =
                                std::mem::transmute(enum_exts_ptr);

                            let mut dev_count = 0u32;
                            if enum_devs(vk_instance, &mut dev_count, ptr::null_mut()) == VK_SUCCESS
                                && dev_count > 0
                            {
                                let mut devs = vec![ptr::null_mut(); dev_count as usize];
                                let status = enum_devs(vk_instance, &mut dev_count, devs.as_mut_ptr());
                                if status == VK_SUCCESS || status == VK_INCOMPLETE {
                                    devs.truncate(dev_count as usize);
                                    for dev in devs {
                                        if dev.is_null() {
                                            continue;
                                        }
                                        let mut id_props = VkPhysicalDeviceIDProperties {
                                            s_type: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ID_PROPERTIES,
                                            p_next: ptr::null_mut(),
                                            device_uuid: [0; 16],
                                            driver_uuid: [0; 16],
                                            device_luid: [0; 8],
                                            device_node_mask: 0,
                                            device_luid_valid: 0,
                                        };
                                        let mut props2 = VkPhysicalDeviceProperties2 {
                                            s_type: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2,
                                            p_next: (&mut id_props as *mut VkPhysicalDeviceIDProperties).cast(),
                                            _properties_storage: [0; 128],
                                        };
                                        get_props2(dev, &mut props2);
                                        if id_props.device_uuid != target_uuid {
                                            continue;
                                        }
                                        let mut ext_count = 0u32;
                                        if enum_exts(dev, ptr::null(), &mut ext_count, ptr::null_mut())
                                            == VK_SUCCESS
                                            && ext_count > 0
                                        {
                                            let mut exts = vec![
                                                VkExtensionProperties {
                                                    extension_name: [0; 256],
                                                    spec_version: 0,
                                                };
                                                ext_count as usize
                                            ];
                                            let ext_status = enum_exts(
                                                dev,
                                                ptr::null(),
                                                &mut ext_count,
                                                exts.as_mut_ptr(),
                                            );
                                            if ext_status == VK_SUCCESS || ext_status == VK_INCOMPLETE {
                                                exts.truncate(ext_count as usize);
                                                result = exts
                                                    .into_iter()
                                                    .filter_map(|e| {
                                                        CStr::from_ptr(e.extension_name.as_ptr())
                                                            .to_str()
                                                            .ok()
                                                            .map(str::to_owned)
                                                    })
                                                    .collect();
                                            }
                                        }
                                        break;
                                    }
                                }
                            }
                        }

                        if !destroy_ptr.is_null() {
                            let destroy_instance: PfnVkDestroyInstance =
                                std::mem::transmute(destroy_ptr);
                            destroy_instance(vk_instance, ptr::null());
                        }
                    }
                }
            }
            dlclose(lib);
            result
        }
    }

    /// Enumerates `(drm_fourcc, drm_modifier)` pairs supported for explicit single-plane DMA-BUF
    /// import on this Vulkan device.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub(crate) fn vulkan_dma_buf_formats(&self) -> Vec<(u32, u64)> {
        self.enter();
        // SAFETY: two-call count/fill query against a live `WGPUDevice`.
        unsafe {
            let count = wgpuDeviceEnumerateVulkanDmaBufFormats(self.device, ptr::null_mut(), 0);
            if count == 0 {
                return Vec::new();
            }
            let mut raw = vec![WGPUDmaBufFormat::default(); count];
            let written = wgpuDeviceEnumerateVulkanDmaBufFormats(self.device, raw.as_mut_ptr(), raw.len());
            raw.truncate(written.min(raw.len()));
            raw.into_iter().map(|entry| (entry.drmFormat, entry.drmModifier)).collect()
        }
    }

    /// Imports a single DMA-BUF plane as a sampled 2D WebGPU texture on this Vulkan device,
    /// duplicating `fd` and transitioning ownership from `VK_QUEUE_FAMILY_FOREIGN_EXT`.
    ///
    /// # Safety
    /// `fd` must be a valid open DMA-BUF file descriptor whose implicit fences have signalled and
    /// whose layout matches `(width, height, stride, offset, modifier, format)`.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn create_texture_from_vulkan_dma_buf(
        &self,
        fd: i32,
        width: u32,
        height: u32,
        stride: u32,
        offset: u32,
        modifier: u64,
        memory_size: u64,
        format: WGPUTextureFormat,
    ) -> Option<(WGPUTexture, WGPUTextureView)> {
        if fd < 0 || width == 0 || height == 0 {
            return None;
        }
        self.enter();
        let plane = WGPUDmaBufPlaneDescriptor {
            fd,
            stride,
            offset,
            _padding: 0,
            modifier,
            memorySize: memory_size,
        };
        let desc = WGPUTextureDescriptor {
            nextInChain: ptr::null_mut(),
            label: no_label(),
            usage: WGPUTextureUsage_TextureBinding,
            dimension: WGPUTextureDimension_2D,
            size: WGPUExtent3D { width, height, depthOrArrayLayers: 1 },
            format,
            mipLevelCount: 1,
            sampleCount: 1,
            viewFormatCount: 0,
            viewFormats: ptr::null(),
        };
        // SAFETY: caller guarantees `fd` and plane layout; structs are borrowed for the call.
        unsafe {
            let texture = wgpuDeviceCreateTextureFromVulkanDmaBuf(self.device, &plane, &desc);
            if texture.is_null() {
                return None;
            }
            let view = wgpuTextureCreateView(texture, ptr::null());
            if view.is_null() {
                wgpuTextureRelease(texture);
                return None;
            }
            Some((texture, view))
        }
    }

    /// Wraps a borrowed OpenGL / GLES texture name (`SHARED_GL_TEXTURE`) as a sampled 2D WebGPU
    /// texture when this device runs on the OpenGL / OpenGLES backend.
    ///
    /// # Safety
    /// `gl_name` must be a live non-zero 2D texture in this device's GL context matching
    /// `(width, height, format)` and kept alive by the frame lease for the texture's lifetime.
    #[cfg(any(target_os = "linux", target_os = "android", windows))]
    pub(crate) unsafe fn create_texture_from_gles_texture(
        &self,
        gl_name: u32,
        width: u32,
        height: u32,
        format: WGPUTextureFormat,
    ) -> Option<(WGPUTexture, WGPUTextureView)> {
        #[cfg(not(any(feature = "gles", target_os = "android")))]
        {
            let _ = (gl_name, width, height, format);
            // `progpu-native-sys` enables wgpu-native's `gles` feature by default on Android only
            // and opt-in via `--features gles` on desktop targets, so default Linux/Windows builds
            // link no EGL/GLES symbols.
            return None;
        }
        #[cfg(any(feature = "gles", target_os = "android"))]
        {
            if gl_name == 0 || width == 0 || height == 0 {
                return None;
            }
            self.enter();
            let desc = WGPUTextureDescriptor {
                nextInChain: ptr::null_mut(),
                label: no_label(),
                usage: WGPUTextureUsage_TextureBinding,
                dimension: WGPUTextureDimension_2D,
                size: WGPUExtent3D { width, height, depthOrArrayLayers: 1 },
                format,
                mipLevelCount: 1,
                sampleCount: 1,
                viewFormatCount: 0,
                viewFormats: ptr::null(),
            };
            // SAFETY: caller guarantees `gl_name` and dimensions; descriptor is borrowed for the call.
            unsafe {
                let texture = wgpuDeviceCreateTextureFromGlesTexture(self.device, gl_name, &desc);
                if texture.is_null() {
                    return None;
                }
                let view = wgpuTextureCreateView(texture, ptr::null());
                if view.is_null() {
                    wgpuTextureRelease(texture);
                    return None;
                }
                Some((texture, view))
            }
        }
    }

    /// Copies a transferred browser WebCodecs `VideoFrame` directly into `dst_texture` via
    /// `GPUQueue.copyExternalImageToTexture` over the ProGPU browser WebGPU bridge.
    #[cfg(target_os = "emscripten")]
    pub(crate) fn copy_external_video_frame(
        &self,
        dst_texture: WGPUTexture,
        frame_id: u32,
        width: u32,
        height: u32,
        flip_y: bool,
    ) -> bool {
        if dst_texture.is_null() || frame_id == 0 || width == 0 || height == 0 || self.is_lost() {
            return false;
        }
        // SAFETY: queries JS WebGPU readiness and copies `frame_id` into a bridge texture handle
        // owned by this device. Never enqueue opcode 74 before `device` is ready.
        unsafe {
            if progpu_native_sys::browser::progpu_native_browser_bridge_is_ready() == 0 {
                return false;
            }
            progpu_native_sys::browser::progpu_native_browser_bridge_copy_external_video_frame(
                0,
                dst_texture as usize,
                frame_id,
                width,
                height,
                u32::from(flip_y),
            ) != 0
        }
    }

    #[cfg(all(not(target_os = "emscripten"), test))]
    pub(crate) fn copy_external_video_frame(
        &self,
        dst_texture: WGPUTexture,
        frame_id: u32,
        width: u32,
        height: u32,
        flip_y: bool,
    ) -> bool {
        if dst_texture.is_null() || frame_id == 0 || width == 0 || height == 0 || self.is_lost() {
            return false;
        }
        crate::browser_external_objects::invoke_test_copy_hook(self, dst_texture, frame_id, width, height, flip_y)
    }

    /// The WebGPU instance.
    #[cfg(any(target_os = "linux", windows, target_os = "android"))]
    pub(crate) fn instance(&self) -> WGPUInstance {
        self.enter();
        self.instance
    }

    /// The WebGPU adapter.
    #[cfg(any(target_os = "linux", windows, target_os = "android"))]
    pub(crate) fn adapter(&self) -> WGPUAdapter {
        self.enter();
        self.adapter
    }

    /// The WebGPU device.
    pub fn device(&self) -> WGPUDevice {
        self.enter();
        self.device
    }

    /// The queue of the device.
    pub fn queue(&self) -> WGPUQueue {
        self.enter();
        self.queue
    }

    /// Raw `(instance, device, queue)` handles as `usize` for a background worker thread that
    /// creates its own `progpu_native_engine` on this device while the device stays alive.
    #[cfg(not(target_os = "emscripten"))]
    pub(crate) fn raw_handles(&self) -> (usize, usize, usize) {
        (self.instance as usize, self.device as usize, self.queue as usize)
    }

    /// Creates a read-only sampled 2D `RGBA8Unorm` texture (no `RENDER_ATTACHMENT` usage) for
    /// uploaded bitmap images.
    pub fn create_image_texture(&self, width: u32, height: u32) -> (WGPUTexture, WGPUTextureView) {
        self.enter();
        // SAFETY: the calls of the WebGPU C ABI with the device; the descriptor is borrowed.
        unsafe {
            let texture = wgpuDeviceCreateTexture(
                self.device,
                &WGPUTextureDescriptor {
                    nextInChain: ptr::null_mut(),
                    label: no_label(),
                    usage: WGPUTextureUsage_CopyDst | WGPUTextureUsage_TextureBinding,
                    dimension: WGPUTextureDimension_2D,
                    size: WGPUExtent3D { width, height, depthOrArrayLayers: 1 },
                    format: WGPUTextureFormat_RGBA8Unorm,
                    mipLevelCount: 1,
                    sampleCount: 1,
                    viewFormatCount: 0,
                    viewFormats: ptr::null(),
                },
            );
            let view = wgpuTextureCreateView(texture, ptr::null());
            (texture, view)
        }
    }

    /// Creates a texture of `RGBA8Unorm` that can be rendered to, sampled, written and read back,
    /// with its view.
    pub fn create_target(&self, width: u32, height: u32) -> (WGPUTexture, WGPUTextureView) {
        self.create_target_with_format(width, height, WGPUTextureFormat_RGBA8Unorm)
    }

    /// Creates a 2D target texture of `format` that can be rendered to, copied and sampled.
    pub fn create_target_with_format(&self, width: u32, height: u32, format: WGPUTextureFormat) -> (WGPUTexture, WGPUTextureView) {
        self.enter();
        let usage = if format == WGPUTextureFormat_R16Unorm || format == WGPUTextureFormat_RG16Unorm {
            WGPUTextureUsage_CopySrc | WGPUTextureUsage_CopyDst | WGPUTextureUsage_TextureBinding
        } else {
            WGPUTextureUsage_RenderAttachment
                | WGPUTextureUsage_CopySrc
                | WGPUTextureUsage_CopyDst
                | WGPUTextureUsage_TextureBinding
        };
        // SAFETY: the calls of the WebGPU C ABI with the device; the descriptor is borrowed.
        unsafe {
            let texture = wgpuDeviceCreateTexture(
                self.device,
                &WGPUTextureDescriptor {
                    nextInChain: ptr::null_mut(),
                    label: no_label(),
                    usage,
                    dimension: WGPUTextureDimension_2D,
                    size: WGPUExtent3D { width, height, depthOrArrayLayers: 1 },
                    format,
                    mipLevelCount: 1,
                    sampleCount: 1,
                    viewFormatCount: 0,
                    viewFormats: ptr::null(),
                },
            );
            let view = wgpuTextureCreateView(texture, ptr::null());
            (texture, view)
        }
    }

    /// Copies the top-left `width` by `height` texels from `src` to `dst` on the device queue.
    #[allow(dead_code)]
    pub fn copy_texture(&self, src: WGPUTexture, dst: WGPUTexture, width: u32, height: u32) {
        self.copy_texture_region(src, 0, 0, dst, 0, 0, width, height);
    }

    /// Copies a `width` by `height` sub-rectangle at `(src_x, src_y)` in `src` into `(dst_x, dst_y)`
    /// in `dst` on the device queue.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn copy_texture_region(
        &self,
        src: WGPUTexture,
        src_x: u32,
        src_y: u32,
        dst: WGPUTexture,
        dst_x: u32,
        dst_y: u32,
        width: u32,
        height: u32,
    ) {
        self.enter();
        if width == 0 || height == 0 || src.is_null() || dst.is_null() {
            return;
        }
        // SAFETY: both textures belong to `self.device` with matching format and valid sub-rect bounds.
        unsafe {
            let encoder = wgpuDeviceCreateCommandEncoder(
                self.device,
                &WGPUCommandEncoderDescriptor { nextInChain: ptr::null_mut(), label: no_label() },
            );
            let source = WGPUTexelCopyTextureInfo {
                texture: src,
                mipLevel: 0,
                origin: WGPUOrigin3D { x: src_x, y: src_y, z: 0 },
                aspect: WGPUTextureAspect_All,
            };
            let destination = WGPUTexelCopyTextureInfo {
                texture: dst,
                mipLevel: 0,
                origin: WGPUOrigin3D { x: dst_x, y: dst_y, z: 0 },
                aspect: WGPUTextureAspect_All,
            };
            let extent = WGPUExtent3D { width, height, depthOrArrayLayers: 1 };
            wgpuCommandEncoderCopyTextureToTexture(encoder, &source, &destination, &extent);
            let commands = wgpuCommandEncoderFinish(
                encoder,
                &WGPUCommandBufferDescriptor { nextInChain: ptr::null_mut(), label: no_label() },
            );
            wgpuQueueSubmit(self.queue, 1, &commands);
            wgpuCommandBufferRelease(commands);
            wgpuCommandEncoderRelease(encoder);
        }
    }

    /// Clears `dst_view` to transparent black `(0, 0, 0, 0)` and then copies the top-left
    /// `copy_w` by `copy_h` texels from `src` into `dst` within a single command encoder.
    ///
    /// Used when `dst` is larger than `src` (for example, a defensive fallback on a transient
    /// surface/layer size mismatch) so uncovered texels of a fresh swapchain drawable are never
    /// left uninitialized.
    #[allow(dead_code)]
    pub fn copy_texture_cleared(
        &self,
        src: WGPUTexture,
        dst: WGPUTexture,
        dst_view: WGPUTextureView,
        copy_w: u32,
        copy_h: u32,
    ) {
        self.copy_texture_region_cleared(src, 0, 0, dst, dst_view, 0, 0, copy_w, copy_h);
    }

    /// Clears `dst_view` to transparent black `(0, 0, 0, 0)` and copies `copy_w` by `copy_h` texels
    /// from `(src_x, src_y)` of `src` to `(dst_x, dst_y)` of `dst` within one command encoder.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn copy_texture_region_cleared(
        &self,
        src: WGPUTexture,
        src_x: u32,
        src_y: u32,
        dst: WGPUTexture,
        dst_view: WGPUTextureView,
        dst_x: u32,
        dst_y: u32,
        copy_w: u32,
        copy_h: u32,
    ) {
        self.enter();
        if dst.is_null() || dst_view.is_null() {
            return;
        }
        // SAFETY: `dst` and `dst_view` (and `src` when non-null) belong to `self.device`;
        // `dst` has `RenderAttachment | CopyDst` usage.
        unsafe {
            let encoder = wgpuDeviceCreateCommandEncoder(
                self.device,
                &WGPUCommandEncoderDescriptor { nextInChain: ptr::null_mut(), label: no_label() },
            );
            let attachment = WGPURenderPassColorAttachment {
                nextInChain: ptr::null_mut(),
                view: dst_view,
                depthSlice: WGPU_DEPTH_SLICE_UNDEFINED,
                resolveTarget: ptr::null_mut(),
                loadOp: WGPULoadOp_Clear,
                storeOp: WGPUStoreOp_Store,
                clearValue: WGPUColor { r: 0.0, g: 0.0, b: 0.0, a: 0.0 },
            };
            let pass = wgpuCommandEncoderBeginRenderPass(
                encoder,
                &WGPURenderPassDescriptor {
                    nextInChain: ptr::null_mut(),
                    label: no_label(),
                    colorAttachmentCount: 1,
                    colorAttachments: &attachment,
                    depthStencilAttachment: ptr::null(),
                    occlusionQuerySet: ptr::null_mut(),
                    timestampWrites: ptr::null(),
                },
            );
            wgpuRenderPassEncoderEnd(pass);
            wgpuRenderPassEncoderRelease(pass);
            if copy_w > 0 && copy_h > 0 && !src.is_null() {
                let source = WGPUTexelCopyTextureInfo {
                    texture: src,
                    mipLevel: 0,
                    origin: WGPUOrigin3D { x: src_x, y: src_y, z: 0 },
                    aspect: WGPUTextureAspect_All,
                };
                let destination = WGPUTexelCopyTextureInfo {
                    texture: dst,
                    mipLevel: 0,
                    origin: WGPUOrigin3D { x: dst_x, y: dst_y, z: 0 },
                    aspect: WGPUTextureAspect_All,
                };
                let extent = WGPUExtent3D { width: copy_w, height: copy_h, depthOrArrayLayers: 1 };
                wgpuCommandEncoderCopyTextureToTexture(encoder, &source, &destination, &extent);
            }
            let commands = wgpuCommandEncoderFinish(
                encoder,
                &WGPUCommandBufferDescriptor { nextInChain: ptr::null_mut(), label: no_label() },
            );
            wgpuQueueSubmit(self.queue, 1, &commands);
            wgpuCommandBufferRelease(commands);
            wgpuCommandEncoderRelease(encoder);
        }
    }

    /// Writes `pixels` (`RGBA`, rows of `width * 4` bytes) into the top left `width` by `height`
    /// pixels of a texture of `RGBA8Unorm` made by [`create_target`](Self::create_target). The
    /// queue copies them before the work submitted after the call.
    pub fn write_rgba8(&self, texture: WGPUTexture, width: u32, height: u32, pixels: &[u8]) {
        self.write_rgba8_region(texture, 0, 0, width, height, pixels);
    }

    /// Writes `pixels` (`RGBA`, rows of `width * 4` bytes) into a sub-rectangle at
    /// `(origin_x, origin_y)` of a `RGBA8Unorm` texture on the device queue.
    pub(crate) fn write_rgba8_region(
        &self,
        texture: WGPUTexture,
        origin_x: u32,
        origin_y: u32,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) {
        self.enter();
        let bytes = width as usize * height as usize * 4;
        if width == 0 || height == 0 || pixels.len() < bytes {
            return;
        }
        // SAFETY: the texture is a live texture of the device; the pixels are borrowed for the
        // call, which copies them.
        unsafe {
            wgpuQueueWriteTexture(
                self.queue,
                &WGPUTexelCopyTextureInfo {
                    texture,
                    mipLevel: 0,
                    origin: WGPUOrigin3D { x: origin_x, y: origin_y, z: 0 },
                    aspect: WGPUTextureAspect_All,
                },
                pixels.as_ptr() as *const c_void,
                bytes,
                &WGPUTexelCopyBufferLayout { offset: 0, bytesPerRow: width * 4, rowsPerImage: height },
                &WGPUExtent3D { width, height, depthOrArrayLayers: 1 },
            );
        }
    }

    /// Reads a texture of `RGBA8Unorm` back: `width * height * 4` bytes, row by row.
    #[cfg(target_os = "emscripten")]
    pub fn read_rgba8(&self, texture: WGPUTexture, width: u32, height: u32) -> Vec<u8> {
        let mut pixels = vec![0u8; (width as usize).saturating_mul(height as usize).saturating_mul(4)];
        if !texture.is_null() && width > 0 && height > 0 {
            // Flush any buffered bridge commands (e.g. `wgpuQueueWriteTexture`) before reading.
            unsafe {
                wgpuQueueSubmit(self.queue, 0, std::ptr::null());
            }
            let _ = crate::targets::browser_read_texture_rgba8(texture as usize as u32, width, height, &mut pixels);
        }
        pixels
    }

    /// Releases any cached readback staging buffer under memory pressure.
    pub(crate) fn trim_readback_staging(&self) {
        #[cfg(not(target_os = "emscripten"))]
        if let Some((buf, _)) = self.readback_staging.lock().unwrap_or_else(|e| e.into_inner()).take() {
            if !buf.is_null() && !thread_is_ending() {
                // SAFETY: staging buffer is owned here and unmapped when stored in `readback_staging`.
                unsafe { wgpuBufferRelease(buf) };
            }
        }
    }

    /// Reads a texture of `RGBA8Unorm` back: `width * height * 4` bytes, row by row.
    #[cfg(not(target_os = "emscripten"))]
    pub fn read_rgba8(&self, texture: WGPUTexture, width: u32, height: u32) -> Vec<u8> {
        self.enter();
        // Rows of a copy are aligned to 256 bytes.
        let bytes_per_row = (width * 4).div_ceil(256) * 256;
        let size = u64::from(bytes_per_row) * u64::from(height);
        if size == 0 {
            return Vec::new();
        }
        // SAFETY: the calls of the WebGPU C ABI with the handles they return; the mapped range is
        // read while the buffer is mapped, and the unmapped buffer is returned to `readback_staging`.
        unsafe {
            let (buffer, capacity) = {
                let mut guard = self.readback_staging.lock().unwrap_or_else(|e| e.into_inner());
                match guard.take() {
                    Some((buf, cap)) if !buf.is_null() && cap >= size => (buf, cap),
                    Some((old, _)) => {
                        if !old.is_null() {
                            wgpuBufferRelease(old);
                        }
                        let cap = size.next_power_of_two().max(size);
                        let buf = wgpuDeviceCreateBuffer(
                            self.device,
                            &WGPUBufferDescriptor {
                                nextInChain: ptr::null_mut(),
                                label: no_label(),
                                usage: WGPUBufferUsage_MapRead | WGPUBufferUsage_CopyDst,
                                size: cap,
                                mappedAtCreation: 0,
                            },
                        );
                        (buf, cap)
                    }
                    None => {
                        let cap = size.next_power_of_two().max(size);
                        let buf = wgpuDeviceCreateBuffer(
                            self.device,
                            &WGPUBufferDescriptor {
                                nextInChain: ptr::null_mut(),
                                label: no_label(),
                                usage: WGPUBufferUsage_MapRead | WGPUBufferUsage_CopyDst,
                                size: cap,
                                mappedAtCreation: 0,
                            },
                        );
                        (buf, cap)
                    }
                }
            };
            let encoder = wgpuDeviceCreateCommandEncoder(self.device, ptr::null());
            wgpuCommandEncoderCopyTextureToBuffer(
                encoder,
                &WGPUTexelCopyTextureInfo { texture, mipLevel: 0, origin: WGPUOrigin3D { x: 0, y: 0, z: 0 }, aspect: WGPUTextureAspect_All },
                &WGPUTexelCopyBufferInfo {
                    layout: WGPUTexelCopyBufferLayout { offset: 0, bytesPerRow: bytes_per_row, rowsPerImage: height },
                    buffer,
                },
                &WGPUExtent3D { width, height, depthOrArrayLayers: 1 },
            );
            let commands = wgpuCommandEncoderFinish(encoder, ptr::null());
            wgpuQueueSubmit(self.queue, 1, &commands);
            wgpuCommandBufferRelease(commands);
            wgpuCommandEncoderRelease(encoder);
            // Set by the callback, which runs inside a poll of the device (on this thread, or on
            // another with `AllowSpontaneous`): the loop reads it again after every poll.
            let mapped = std::sync::atomic::AtomicI32::new(0);
            wgpuBufferMapAsync(
                buffer,
                WGPUMapMode_Read,
                0,
                size as usize,
                WGPUBufferMapCallbackInfo {
                    nextInChain: ptr::null_mut(),
                    mode: WGPUCallbackMode_AllowSpontaneous,
                    callback: Some(on_mapped),
                    userdata1: &mapped as *const std::sync::atomic::AtomicI32 as *mut c_void,
                    userdata2: ptr::null_mut(),
                },
            );
            while mapped.load(std::sync::atomic::Ordering::Acquire) == 0 {
                wgpuDevicePoll(self.device, 1, ptr::null());
            }
            let mut pixels = Vec::with_capacity((width * height * 4) as usize);
            let mapped_ok = mapped.load(std::sync::atomic::Ordering::Acquire) == 1;
            if mapped_ok {
                let data = std::slice::from_raw_parts(wgpuBufferGetConstMappedRange(buffer, 0, size as usize) as *const u8, size as usize);
                for row in 0..height as usize {
                    let start = row * bytes_per_row as usize;
                    pixels.extend_from_slice(&data[start..start + (width * 4) as usize]);
                }
                wgpuBufferUnmap(buffer);
                // Return unmapped buffer for reuse (keep only if <= 64 MiB).
                if capacity <= 64 * 1024 * 1024 {
                    let mut guard = self.readback_staging.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some((prev, _)) = guard.replace((buffer, capacity)) {
                        if !prev.is_null() {
                            wgpuBufferRelease(prev);
                        }
                    }
                } else {
                    wgpuBufferRelease(buffer);
                }
            } else {
                wgpuBufferRelease(buffer);
            }
            pixels
        }
    }

    /// Completes `completion` (retaining producer media frames read by the most recently submitted
    /// conversion pass) once the GPU queue finishes submitted work, without blocking.
    pub fn release_frames_after_submitted_work(&self, completion: GpuCompletion) {
        if completion.retained_frames() == 0 {
            completion.complete();
            return;
        }
        if self.is_lost() {
            completion.mark_indeterminate();
            return;
        }
        #[cfg(target_os = "emscripten")]
        {
            completion.complete();
        }
        #[cfg(not(target_os = "emscripten"))]
        {
            self.enter();
            self.frame_reads.lock().unwrap_or_else(|e| e.into_inner()).push(completion.clone());
            let boxed = Box::into_raw(Box::new(completion)) as *mut c_void;
            // SAFETY: `self.queue` is live and `on_work_done` takes ownership of `boxed` once.
            unsafe {
                wgpuQueueOnSubmittedWorkDone(
                    self.queue,
                    WGPUQueueWorkDoneCallbackInfo {
                        nextInChain: ptr::null_mut(),
                        mode: WGPUCallbackMode_AllowSpontaneous,
                        callback: Some(on_work_done),
                        userdata1: boxed,
                        userdata2: ptr::null_mut(),
                    },
                );
            }
        }
    }

    /// Advances pending GPU media frame read completions without blocking. Returns whether any
    /// submitted frame read is still pending.
    pub fn poll_frame_reads(&self) -> bool {
        let mut reads = self.frame_reads.lock().unwrap_or_else(|e| e.into_inner());
        if reads.is_empty() {
            return false;
        }
        #[cfg(not(target_os = "emscripten"))]
        if !self.is_lost() && !thread_is_ending() {
            self.enter();
            // SAFETY: non-blocking poll drives `on_work_done` callbacks for finished submissions.
            unsafe {
                wgpuDevicePoll(self.device, 0, ptr::null());
                wgpuInstanceProcessEvents(self.instance);
            }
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
}

impl Drop for ProGpuDevice {
    fn drop(&mut self) {
        // The device of a thread that is ending is not released (`thread_is_ending`).
        if thread_is_ending() {
            return;
        }
        let mut reads = self.frame_reads.lock().unwrap_or_else(|e| e.into_inner());
        if !reads.is_empty() {
            #[cfg(not(target_os = "emscripten"))]
            // SAFETY: drain already-submitted frame conversion passes before releasing the device.
            unsafe {
                wgpuDevicePoll(self.device, 1, ptr::null());
                wgpuInstanceProcessEvents(self.instance);
            }
            for completion in reads.drain(..) {
                if completion.status() == GpuCompletionStatus::Pending {
                    completion.mark_indeterminate();
                }
            }
        }
        drop(reads);
        self.trim_readback_staging();
        #[cfg(windows)]
        crate::dxbc_cache::uninstall(self.device);
        // SAFETY: the handles are owned here.
        unsafe {
            wgpuQueueRelease(self.queue);
            wgpuDeviceRelease(self.device);
            if !self.adapter.is_null() {
                wgpuAdapterRelease(self.adapter);
            }
            wgpuInstanceRelease(self.instance);
        }
    }
}

impl ProGpuEngine {
    /// An engine on `device` rendering into targets of `format` on the browser JS-WebGPU bridge.
    #[cfg(target_os = "emscripten")]
    pub fn new(device: &Rc<ProGpuDevice>, format: TargetFormat) -> Result<Self, ProGpuDeviceError> {
        use progpu_native_sys::browser::{
            progpu_native_browser_engine_create, progpu_native_browser_engine_options,
            PROGPU_NATIVE_BROWSER_ADAPTER_ABI_VERSION,
        };
        crate::targets::browser_sync_capabilities();
        let options = progpu_native_browser_engine_options {
            struct_size: std::mem::size_of::<progpu_native_browser_engine_options>() as u32,
            native_abi_version: PROGPU_NATIVE_ABI_VERSION,
            adapter_abi_version: PROGPU_NATIVE_BROWSER_ADAPTER_ABI_VERSION,
            target_format: format.engine_format(),
            reserved0: 0,
            reserved1: 0,
            device: device.device as usize,
            queue: device.queue as usize,
            flags: (PROGPU_NATIVE_ENGINE_GROUPS_BEFORE_ROOT_PASS
                | PROGPU_NATIVE_ENGINE_TRUSTED_SCENE_STREAM
                | PROGPU_NATIVE_ENGINE_MEMORY_PROFILE_BROWSER) as u64,
        };
        let mut engine: *mut progpu_native_engine = ptr::null_mut();
        // SAFETY: the options are borrowed for the call; the synthetic bridge handles stay valid.
        let status = unsafe { progpu_native_browser_engine_create(&options, &mut engine) };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(Self { device: device.clone(), engine, format, thread: Cell::new(std::thread::current().id()), outlines_seen: Cell::new(0) })
        } else {
            Err(ProGpuDeviceError::Engine(status))
        }
    }

    /// An engine on `device` rendering into targets of `format`, resolving its procedures from the
    /// linked wgpu-native.
    #[cfg(not(target_os = "emscripten"))]
    pub fn new(device: &Rc<ProGpuDevice>, format: TargetFormat) -> Result<Self, ProGpuDeviceError> {
        let options = progpu_native_dawn_engine_options {
            struct_size: std::mem::size_of::<progpu_native_dawn_engine_options>() as u32,
            native_abi_version: PROGPU_NATIVE_ABI_VERSION,
            adapter_abi_version: PROGPU_NATIVE_DAWN_ADAPTER_ABI_VERSION,
            provider_abi_version: PROGPU_NATIVE_DAWN_REQUIRED_PROVIDER_ABI_VERSION,
            target_format: format.engine_format(),
            reserved: 0,
            resolver_context: progpu_native_sys::resolver_context(),
            resolve_proc: Some(progpu_native_sys::resolve_webgpu_proc),
            instance: device.instance as usize,
            device: device.device as usize,
            queue: device.queue as usize,
            flags: (PROGPU_NATIVE_ENGINE_GROUPS_BEFORE_ROOT_PASS | PROGPU_NATIVE_ENGINE_TRUSTED_SCENE_STREAM) as u64,
        };
        let mut engine: *mut progpu_native_engine = ptr::null_mut();
        // SAFETY: the options are borrowed for the call; the handles are those of the device.
        let status = unsafe { progpu_native_dawn_engine_create(&options, &mut engine) };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            let instance = Self {
                device: device.clone(),
                engine,
                format,
                thread: Cell::new(std::thread::current().id()),
                outlines_seen: Cell::new(0),
                pipeline_record_path: pipeline_record_cache_path(format),
                rendered_frames: Cell::new(0),
                prewarm_started: Cell::new(false),
                saved_pipeline_keys: Cell::new(0),
            };
            instance.maybe_prewarm_from_env();
            Ok(instance)
        } else {
            Err(ProGpuDeviceError::Engine(status))
        }
    }

    /// Loads any persisted `PGPR` pipeline record and starts worker-thread pipeline prewarming
    /// before the first frame (#480, #481, #1586).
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

    /// Whether post-Frame-1 background pipeline prewarming should run automatically for this
    /// engine. Skipped under `#[cfg(test)]` (matching `pipeline_record_cache_path`) and on
    /// software/CPU adapters (lavapipe/SwiftShader/WARP) where background shader compilation
    /// competes directly with CPU rendering.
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
        !self.device.is_software_adapter()
    }

    /// Starts background worker-thread prewarming after the first presented frame on cold
    /// launches (0 ms startup impact) and persists the observed `PGPR` pipeline record whenever
    /// new pipeline families are observed so restarts benefit even on signal exit.
    #[cfg(not(target_os = "emscripten"))]
    fn note_frame_rendered(&self) {
        let frame = self.rendered_frames.get().saturating_add(1);
        self.rendered_frames.set(frame);
        if frame == 1 && !self.prewarm_started.get() && self.should_auto_prewarm() {
            self.prewarm_started.set(true);
            let _ = self.prewarm();
        }
        if frame != 2 && frame != 16 && !frame.is_multiple_of(32) {
            return;
        }
        let Some(path) = self.pipeline_record_path.clone() else {
            return;
        };
        let used = self.pipeline_record_used_keys();
        if used == 0 || (frame > 16 && used <= self.saved_pipeline_keys.get()) {
            return;
        }
        let record = self.write_pipeline_record();
        if !record.is_empty() {
            self.saved_pipeline_keys.set(used);
            let _ = std::thread::Builder::new()
                .name("ferroui-progpu-pgpr-save".into())
                .spawn(move || write_bytes_atomic(&path, &record));
        }
    }

    /// Returns the number of pipeline keys recorded by this engine so far.
    pub fn pipeline_record_used_keys(&self) -> u64 {
        // SAFETY: `self.enter()` returns a live engine handle on its owner thread.
        unsafe {
            let mut info: progpu_native_pipeline_record_info = std::mem::zeroed();
            info.struct_size = std::mem::size_of::<progpu_native_pipeline_record_info>() as u32;
            if progpu_native_engine_get_pipeline_record_info(self.enter(), &mut info)
                == PROGPU_NATIVE_STATUS_SUCCESS
            {
                info.used_keys
            } else {
                0
            }
        }
    }

    /// Reads the engine's host-readable per-frame counters (`progpu_native_engine_read_frame_counters`, #478).
    pub fn read_frame_counters(&self) -> Option<progpu_native_frame_counters> {
        // SAFETY: `self.enter()` enters the engine on this thread and returns a live handle.
        unsafe {
            let mut counters: progpu_native_frame_counters = std::mem::zeroed();
            counters.struct_size = std::mem::size_of::<progpu_native_frame_counters>() as u32;
            if progpu_native_engine_read_frame_counters(self.enter(), &mut counters) == PROGPU_NATIVE_STATUS_SUCCESS {
                Some(counters)
            } else {
                None
            }
        }
    }

    /// Serializes the pipeline variant keys observed by this engine into a binary record (#480).
    pub fn write_pipeline_record(&self) -> Vec<u8> {
        // SAFETY: two-step size query + write on a live engine handle.
        unsafe {
            let engine = self.enter();
            let mut needed = 0usize;
            let _ = progpu_native_engine_write_pipeline_record(engine, ptr::null_mut(), 0, &mut needed);
            if needed == 0 {
                return Vec::new();
            }
            let mut buffer = vec![0u8; needed];
            let mut written = 0usize;
            if progpu_native_engine_write_pipeline_record(
                engine,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len(),
                &mut written,
            ) == PROGPU_NATIVE_STATUS_SUCCESS
            {
                buffer.truncate(written);
                buffer
            } else {
                Vec::new()
            }
        }
    }

    /// Loads a previously serialized pipeline record into this engine (#480).
    pub fn read_pipeline_record(&self, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return false;
        }
        // SAFETY: `bytes` is borrowed for the duration of the FFI call on a live engine handle.
        unsafe {
            progpu_native_engine_read_pipeline_record(self.enter(), bytes.as_ptr() as *const c_void, bytes.len())
                == PROGPU_NATIVE_STATUS_SUCCESS
        }
    }

    /// Starts asynchronous worker-thread compilation of the pipelines listed in the loaded record (#481).
    pub fn prewarm(&self) -> bool {
        // SAFETY: `self.enter()` returns a live engine handle.
        unsafe { progpu_native_engine_prewarm(self.enter()) == PROGPU_NATIVE_STATUS_SUCCESS }
    }

    /// Prewarms up to `max_families` queued pipeline families on the owner thread and returns how
    /// many queued families remain. Used for incremental idle prewarming on single-threaded hosts
    /// such as browser WebAssembly.
    pub fn prewarm_step(&self, max_families: u32) -> Option<u32> {
        let mut remaining = 0u32;
        // SAFETY: `self.enter()` returns a live engine handle; `remaining` is a valid out-pointer.
        unsafe {
            if progpu_native_engine_prewarm_step(self.enter(), max_families, &mut remaining)
                == PROGPU_NATIVE_STATUS_SUCCESS
            {
                Some(remaining)
            } else {
                None
            }
        }
    }

    /// Queries the progress of background pipeline prewarming (#481).
    pub fn prewarm_status(&self) -> Option<progpu_native_prewarm_status> {
        // SAFETY: `self.enter()` returns a live engine handle.
        unsafe {
            let mut status: progpu_native_prewarm_status = std::mem::zeroed();
            status.struct_size = std::mem::size_of::<progpu_native_prewarm_status>() as u32;
            if progpu_native_engine_get_prewarm_status(self.enter(), &mut status) == PROGPU_NATIVE_STATUS_SUCCESS {
                Some(status)
            } else {
                None
            }
        }
    }

    /// Waits for any in-flight background pipeline prewarm worker to finish (#481).
    pub fn wait_prewarm(&self) {
        // SAFETY: `self.enter()` returns a live engine handle.
        unsafe {
            let _ = progpu_native_engine_wait_prewarm(self.enter());
        }
    }

    /// The device of the engine.
    pub fn device(&self) -> &Rc<ProGpuDevice> {
        &self.device
    }

    /// The format of the targets the engine renders into.
    pub fn format(&self) -> TargetFormat {
        self.format
    }

    /// The engine, entered by the calling thread.
    pub(crate) fn enter(&self) -> *mut progpu_native_engine {
        self.device.enter();
        let thread = std::thread::current().id();
        if self.thread.get() != thread {
            // SAFETY: the engine is alive; the owner of the engine serializes its entries (the
            // contract of this type), so no other thread is inside it.
            unsafe { progpu_native_engine_adopt_owner_thread(self.engine) };
            self.thread.set(thread);
        }
        self.engine
    }

    /// The engine of the C ABI, entered by the calling thread (for the calls this type does not
    /// wrap).
    pub fn raw(&self) -> *mut progpu_native_engine {
        self.enter()
    }

    /// The last error the engine reported.
    pub fn last_error(&self) -> String {
        let mut message = [0 as c_char; 512];
        // SAFETY: the engine is alive; the buffer is owned here.
        unsafe {
            progpu_native_engine_get_last_error(self.enter(), message.as_mut_ptr(), message.len());
            CStr::from_ptr(message.as_ptr()).to_string_lossy().into_owned()
        }
    }

    /// Brings the glyph outlines of the engine up to the outline log: the outlines runs named
    /// since the engine read the log last are registered, the faces dropped since are released.
    /// A scene names its glyph outlines by key, so this comes before every scene.
    fn register_outlines(&self, engine: *mut progpu_native_engine) {
        let seen = self.outlines_seen.get();
        if outline_log::last() == seen {
            return;
        }
        let (entries, last) = outline_log::after(seen);
        let mut registration = Registration::default();
        for entry in &entries {
            match entry {
                Entry::Outline(outline) => {
                    if registration.outlines.len() >= REGISTRATION_OUTLINES
                        || (!registration.outlines.is_empty() && registration.segments.len() + outline.segments.len() > REGISTRATION_SEGMENTS)
                    {
                        self.register(engine, &mut registration);
                    }
                    registration.outlines.push(progpu_native_registered_glyph_outline {
                        key: outline.key(),
                        segment_offset: registration.segments.len() as u64,
                        segment_count: outline.segments.len() as u64,
                        min_x: outline.min_x,
                        min_y: outline.min_y,
                        max_x: outline.max_x,
                        max_y: outline.max_y,
                    });
                    registration.segments.extend_from_slice(&outline.segments);
                }
                Entry::Release(instance) => {
                    // In the order of the log: the outlines before the release of their face.
                    self.register(engine, &mut registration);
                    // SAFETY: the engine is alive and entered by this thread.
                    let status = unsafe { progpu_native_engine_release_glyph_face(engine, *instance) };
                    if status != PROGPU_NATIVE_STATUS_SUCCESS {
                        notes::note_once("glyph-face-release", &format!("the engine did not release the glyph outlines of a face (status {status}): {}", self.last_error()));
                    }
                }
            }
        }
        self.register(engine, &mut registration);
        self.outlines_seen.set(last);
    }

    /// Registers the gathered outlines with the engine and empties the gathering. The engine
    /// takes all outlines of a call or none: when it refuses the call, the outlines are
    /// registered one at a time, so one outline the engine does not take (it fails the frames
    /// that draw it, and says so) does not take the others with it.
    fn register(&self, engine: *mut progpu_native_engine, registration: &mut Registration) {
        if registration.outlines.is_empty() {
            return;
        }
        let (outlines, segments) = (&registration.outlines, &registration.segments);
        // SAFETY: the engine is alive and entered by this thread; the spans are borrowed for
        // the call and the engine copies what it keeps.
        let status = unsafe { progpu_native_engine_register_glyph_outlines(engine, outlines.as_ptr(), outlines.len(), segments.as_ptr(), segments.len()) };
        if status != PROGPU_NATIVE_STATUS_SUCCESS {
            for outline in outlines {
                // SAFETY: as above, one outline of the gathering.
                let status = unsafe { progpu_native_engine_register_glyph_outlines(engine, outline, 1, segments.as_ptr(), segments.len()) };
                if status != PROGPU_NATIVE_STATUS_SUCCESS {
                    notes::note_once(
                        "glyph-outline-registration",
                        &format!("the engine did not take the outline of glyph {} (status {status}): {}", outline.key.glyph, self.last_error()),
                    );
                }
            }
        }
        registration.outlines.clear();
        registration.segments.clear();
    }

    /// Releases any retained state the engine kept for `scene_id`.
    pub(crate) fn release_scene(&self, scene_id: u64) {
        if thread_is_ending() || scene_id == 0 {
            return;
        }
        let engine = self.enter();
        // SAFETY: the engine is alive and entered on this thread.
        unsafe {
            progpu_native_engine_release_scene(engine, scene_id);
        }
    }

    /// Sends a scene stream to the engine (`progpu_native_engine_update_scene`): only when its
    /// generation changed; the engine keeps the scene and renders it until the next stream.
    pub fn update_scene(&self, stream: &[u8]) -> Result<progpu_native_scene_metrics, String> {
        let engine = self.enter();
        self.register_outlines(engine);
        // SAFETY: the engine is alive; the stream is borrowed for the call.
        unsafe {
            let mut metrics: progpu_native_scene_metrics = std::mem::zeroed();
            metrics.struct_size = std::mem::size_of::<progpu_native_scene_metrics>() as u32;
            let status = progpu_native_engine_update_scene(
                engine,
                stream.as_ptr() as *const c_void,
                stream.len(),
                &mut metrics,
            );
            if status == PROGPU_NATIVE_STATUS_SUCCESS {
                Ok(metrics)
            } else {
                Err(format!("the engine refused the scene (status {status}, validation error {} at {}): {}", metrics.validation_error, metrics.error_offset, self.last_error()))
            }
        }
    }

    /// Binds the same-device texture views the retained scene samples as external images: the
    /// complete table of the scene (it replaces the one before).
    pub fn bind_external_images(&self, images: &[ExternalImage]) -> Result<(), String> {
        let bindings: Vec<progpu_native_scene_external_image_binding> = images
            .iter()
            .map(|image| progpu_native_scene_external_image_binding {
                struct_size: std::mem::size_of::<progpu_native_scene_external_image_binding>() as u32,
                flags: PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_PRIMARY,
                resource_id: image.resource_id,
                generation: image.generation,
                texture_view: image.view as usize,
                width: image.width,
                height: image.height,
                reserved0: 0,
                reserved1: 0,
            })
            .collect();
        self.bind_external_image_bindings(&bindings)
    }

    /// Binds role-tagged same-device external image views (`PRIMARY`, `CHROMA`, `MASK`), ordered
    /// strictly ascending by `(resource_id, flags)`.
    pub(crate) fn bind_external_image_bindings(
        &self,
        bindings: &[progpu_native_scene_external_image_binding],
    ) -> Result<(), String> {
        // SAFETY: the engine is alive; the table is borrowed for the call and the engine retains
        // the views of it.
        let status = unsafe {
            progpu_native_engine_bind_scene_external_images(self.enter(), bindings.as_ptr(), bindings.len())
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(format!("the engine refused the external images of the scene (status {status}): {}", self.last_error()))
        }
    }

    /// The layer counters of the frame rendered last (`progpu_native_engine_get_layer_metrics`):
    /// its passes and the textures it allocated, for `FERROUI_PROGPU_PERF`.
    pub(crate) fn layer_metrics(&self) -> Option<progpu_native_layer_metrics> {
        // SAFETY: the engine is alive; the metrics are written by the call.
        unsafe {
            let mut metrics: progpu_native_layer_metrics = std::mem::zeroed();
            metrics.struct_size = std::mem::size_of::<progpu_native_layer_metrics>() as u32;
            (progpu_native_engine_get_layer_metrics(self.enter(), &mut metrics) == PROGPU_NATIVE_STATUS_SUCCESS).then_some(metrics)
        }
    }

    /// Schedules a texture-to-texture blit on the same command encoder as the next
    /// [`render_scene`](Self::render_scene) call so presenting a retained backing texture takes
    /// one WebGPU submission instead of two.
    pub fn set_present_copy(&self, src: WGPUTexture, dst: WGPUTexture) {
        // SAFETY: the engine is alive and entered by this thread; both textures remain alive
        // until the immediately following render_scene call returns.
        unsafe {
            progpu_native_engine_set_present_copy(self.enter(), src as usize, dst as usize);
        }
    }

    /// Clears any pending present copy scheduled via [`set_present_copy`](Self::set_present_copy)
    /// (for example when a layer render fails before submission).
    pub(crate) fn clear_present_copy(&self) {
        // SAFETY: passing (0, 0) clears `pending_present_copy_source/destination` in the engine.
        unsafe {
            progpu_native_engine_set_present_copy(self.enter(), 0, 0);
        }
    }

    /// Renders the retained scene `scene_id` at `generation` into `target_view` (a view of the
    /// engine's format of `width` by `height` pixels) and submits the work. With `preserve` the
    /// scene is drawn over the content of the target; without it the target is cleared to
    /// transparent first.
    pub fn render_scene(
        &self,
        scene_id: u64,
        generation: u64,
        target_view: WGPUTextureView,
        width: u32,
        height: u32,
        preserve: bool,
    ) -> Result<progpu_native_scene_frame_metrics, String> {
        let transparent = progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
        self.render_scene_cleared(scene_id, generation, target_view, width, height, preserve, transparent)
    }

    /// The frame of a scene of the backend: in pixels (the compositor scales), cleared to `clear`
    /// first without `preserve`.
    fn frame(target_view: WGPUTextureView, width: u32, height: u32, preserve: bool, clear: progpu_native_color) -> progpu_native_scene_frame {
        // SAFETY: a plain C struct; zero is valid for every field.
        let mut frame: progpu_native_scene_frame = unsafe { std::mem::zeroed() };
        frame.struct_size = std::mem::size_of::<progpu_native_scene_frame>() as u32;
        frame.width = width;
        frame.height = height;
        frame.dpi_scale = 1.0;
        frame.target_view = target_view as usize;
        frame.clear_color = clear;
        if preserve {
            frame.flags = PROGPU_NATIVE_SCENE_FRAME_PRESERVE_TARGET;
        }
        // The times of the engine's stages are asked for only with FERROUI_PROGPU_PERF_STAGES:
        // capturing them makes the engine search its uploads for moved bytes, which costs more
        // than the frame (a frame of 600 polylines: 4.4 to 56 ms), and keeps a tree of groups on
        // the flattened path.
        if crate::perf::stages() {
            frame.flags |= PROGPU_NATIVE_SCENE_FRAME_CAPTURE_CPU_STAGES;
        }
        frame
    }

    /// Sends a scene stream and renders it in one call (`progpu_native_engine_submit_scene_stream`):
    /// a whole scene, or a delta of the groups of a scene (`groups.rs`). The target is cleared to
    /// `clear` first.
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn submit_scene_stream(
        &self,
        stream: &[u8],
        target_view: WGPUTextureView,
        width: u32,
        height: u32,
        clear: progpu_native_color,
    ) -> Result<(), String> {
        self.submit_scene_stream_preserved(stream, target_view, width, height, false, clear)
    }

    /// Sends a scene or group-delta stream and renders it in one call, optionally preserving the
    /// existing target contents (`PROGPU_NATIVE_SCENE_FRAME_PRESERVE_TARGET`).
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn submit_scene_stream_preserved(
        &self,
        stream: &[u8],
        target_view: WGPUTextureView,
        width: u32,
        height: u32,
        preserve: bool,
        clear: progpu_native_color,
    ) -> Result<(), String> {
        let engine = self.enter();
        self.register_outlines(engine);
        let frame = Self::frame(target_view, width, height, preserve, clear);
        // SAFETY: the engine is alive; the stream and the view are borrowed for the call.
        unsafe {
            let mut scene_metrics: progpu_native_scene_metrics = std::mem::zeroed();
            scene_metrics.struct_size = std::mem::size_of::<progpu_native_scene_metrics>() as u32;
            let mut metrics: progpu_native_scene_frame_metrics = std::mem::zeroed();
            metrics.struct_size = std::mem::size_of::<progpu_native_scene_frame_metrics>() as u32;
            let status = progpu_native_engine_submit_scene_stream(
                engine,
                &frame,
                stream.as_ptr() as *const c_void,
                stream.len(),
                &mut scene_metrics,
                &mut metrics,
            );
            if status == PROGPU_NATIVE_STATUS_SUCCESS {
                #[cfg(not(target_os = "emscripten"))]
                self.note_frame_rendered();
                Ok(())
            } else {
                Err(format!(
                    "the engine refused the stream (status {status}, validation error {} at {}): {}",
                    scene_metrics.validation_error,
                    scene_metrics.error_offset,
                    self.last_error()
                ))
            }
        }
    }

    /// Why the engine refuses a group delta: the record and the validation error of its check
    /// (applying a refused delta again leaves the tree as it is).
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn group_delta_refusal(&self, delta: &[u8]) -> String {
        use progpu_native_sys::groups::*;
        // SAFETY: the engine is alive; the delta is borrowed for the call.
        unsafe {
            let mut metrics: progpu_native_group_delta_metrics = std::mem::zeroed();
            metrics.struct_size = std::mem::size_of::<progpu_native_group_delta_metrics>() as u32;
            let status = progpu_native_engine_apply_group_delta(self.enter(), delta.as_ptr() as *const c_void, delta.len(), &mut metrics);
            format!(
                "status {status}, record {} of {}, validation error {}: {}",
                metrics.error_record,
                metrics.record_count,
                metrics.validation_error,
                self.last_error()
            )
        }
    }

    /// Releases retained scene snapshots, compiled staging vectors, upload mirrors, and
    /// per-scene GPU buffers while keeping the device, pipelines, and atlases ready for reuse.
    /// Also persists any newly observed pipeline record entries before suspension.
    pub fn trim_memory(&self) {
        #[cfg(not(target_os = "emscripten"))]
        if let Some(path) = self.pipeline_record_path.as_ref() {
            let used = self.pipeline_record_used_keys();
            if used > self.saved_pipeline_keys.get() {
                let record = self.write_pipeline_record();
                if !record.is_empty() {
                    self.saved_pipeline_keys.set(used);
                    write_bytes_atomic(path, &record);
                }
            }
        }
        // SAFETY: the engine is alive and owner-thread affine.
        unsafe {
            let _ = progpu_native_engine_trim_memory(self.enter());
        }
    }

    /// Renders a borrowed scene stream zero-copy without retaining or hashing a copy inside the
    /// native engine (`progpu_native_engine_render_scene_borrowed`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_scene_borrowed(
        &self,
        scene_id: u64,
        generation: u64,
        stream: &[u8],
        target_view: WGPUTextureView,
        width: u32,
        height: u32,
        preserve: bool,
        clear: progpu_native_color,
    ) -> Result<progpu_native_scene_frame_metrics, String> {
        let engine = self.enter();
        self.register_outlines(engine);
        let mut frame = Self::frame(target_view, width, height, preserve, clear);
        frame.scene_id = scene_id;
        frame.generation = generation;
        // SAFETY: the engine is alive; the stream and view are borrowed for the call.
        unsafe {
            let mut scene_metrics: progpu_native_scene_metrics = std::mem::zeroed();
            scene_metrics.struct_size = std::mem::size_of::<progpu_native_scene_metrics>() as u32;
            let mut metrics: progpu_native_scene_frame_metrics = std::mem::zeroed();
            metrics.struct_size = std::mem::size_of::<progpu_native_scene_frame_metrics>() as u32;
            let status = progpu_native_engine_render_scene_borrowed(
                engine,
                &frame,
                stream.as_ptr().cast(),
                stream.len(),
                &mut scene_metrics,
                &mut metrics,
            );
            if status == PROGPU_NATIVE_STATUS_SUCCESS {
                #[cfg(not(target_os = "emscripten"))]
                self.note_frame_rendered();
                Ok(metrics)
            } else {
                Err(format!("the engine could not render the scene (status {status}): {}", self.last_error()))
            }
        }
    }

    /// [`render_scene`](Self::render_scene) with the colour the target is cleared to.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_scene_cleared(
        &self,
        scene_id: u64,
        generation: u64,
        target_view: WGPUTextureView,
        width: u32,
        height: u32,
        preserve: bool,
        clear: progpu_native_color,
    ) -> Result<progpu_native_scene_frame_metrics, String> {
        let mut frame = Self::frame(target_view, width, height, preserve, clear);
        frame.scene_id = scene_id;
        frame.generation = generation;
        // SAFETY: the engine is alive; the view is borrowed for the call.
        unsafe {
            let mut metrics: progpu_native_scene_frame_metrics = std::mem::zeroed();
            metrics.struct_size = std::mem::size_of::<progpu_native_scene_frame_metrics>() as u32;
            let status = progpu_native_engine_render_scene(self.enter(), &frame, &mut metrics);
            if status == PROGPU_NATIVE_STATUS_SUCCESS {
                #[cfg(not(target_os = "emscripten"))]
                self.note_frame_rendered();
                Ok(metrics)
            } else {
                Err(format!("the engine could not render the scene (status {status}): {}", self.last_error()))
            }
        }
    }
}

impl Drop for ProGpuEngine {
    fn drop(&mut self) {
        // The engine of a thread that is ending is not destroyed: destroying it releases its
        // objects of the device (`thread_is_ending`).
        if thread_is_ending() {
            return;
        }
        #[cfg(not(target_os = "emscripten"))]
        if let Some(path) = self.pipeline_record_path.as_ref() {
            let record = self.write_pipeline_record();
            write_bytes_atomic(path, &record);
        }
        // SAFETY: the engine is owned here and goes before the device it retains.
        unsafe { progpu_native_engine_destroy(self.enter()) };
    }
}

#[cfg(all(test, not(target_os = "emscripten")))]
mod tests {
    use super::*;

    #[test]
    fn android_instance_flags_discard_hal_labels_without_debug_or_validation() {
        let flags = ProGpuDevice::android_instance_flags();
        assert_ne!(flags & WGPUInstanceFlag_DiscardHalLabels, 0);
        assert_eq!(flags & WGPUInstanceFlag_Debug, 0);
        assert_eq!(flags & WGPUInstanceFlag_Validation, 0);
        assert_eq!(flags & WGPUInstanceFlag_GPUBasedValidation, 0);
        assert_eq!(
            flags & (WGPUInstanceFlag_Default | WGPUInstanceFlag_Debugging | WGPUInstanceFlag_AdvancedDebugging),
            0
        );
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn vulkan_enabled_extensions_queries_live_vulkan_device() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        if device.backend_type() == WGPUBackendType_Vulkan {
            let exts = device.vulkan_enabled_extensions();
            // Any conformant Vulkan physical device reports multiple device extensions.
            assert!(
                !exts.is_empty(),
                "expected non-empty Vulkan device extension list for live Vulkan device"
            );
        }
    }
}
