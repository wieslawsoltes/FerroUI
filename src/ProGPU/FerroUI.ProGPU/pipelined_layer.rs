//! Adaptive multi-band async-worker pipelined layer for Metal window targets, matching Skia
//! Graphite's `PipelinedLayer` policy: light frames (`< 4 ms`) draw directly with zero added
//! latency, while sustained heavy frames overlap Rust scene recording on the render thread with
//! parallel horizontal-band ProGPU C++ compilation, WebGPU encoding, and Metal GPU execution
//! across `N` dedicated worker threads (2–4 P-cores).

use crate::bitmap::{encode, ProGpuBitmap};
use crate::device::{ProGpuEngine, TargetFormat};
use crate::drawing_context::ProGpuDrawingContext;
use crate::gpu::{Gpu, GpuTexture, PresentBlit, Recording, SampledTexture};
use crate::notes;
use crate::outline_log::{self, Entry};
use crate::scene::SceneBuilder;
use ferroui_base::media::imaging::BitmapEncoderOptions;
use ferroui_base::platform::{
    AlphaFormat, IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, PixelFormat, SharedBitmapImpl,
};
use ferroui_base::{PixelSize, Vector};
use progpu_native_sys::progpu::*;
use progpu_native_sys::webgpu::*;
use std::any::Any;
use std::cell::{Cell, RefCell};
#[cfg(any(target_os = "macos", target_os = "ios"))]
use std::ffi::c_int;
use std::ffi::{c_char, c_void, CStr};
use std::io;
use std::ptr;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const STREAM_GAP: Duration = Duration::from_millis(100);
const MIN_LATE_COST: Duration = Duration::from_millis(4);
const LATE_FRAMES: u32 = 4;
const LIGHT_FRAMES: u32 = 90;

const REGISTRATION_OUTLINES: usize = 4096;
const REGISTRATION_SEGMENTS: usize = 1 << 18;

const MIN_BAND_HEIGHT: u32 = 64;
const BAND_ALIGN: u32 = 16;
const BALANCE_WINDOW: u32 = 4;
const BALANCE_SLACK: f64 = 1.15;
/// Streams smaller than 256 KB (e.g., light interactive frames or small dirty-rect updates) run on
/// a single worker thread with hardware `WGPULoadOp_Clear` and one Metal render pass rather than
/// splitting across multiple bands.
const MIN_MULTI_BAND_STREAM_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PipeliningMode {
    Off,
    On,
    Adaptive,
}

fn pipelining_mode() -> PipeliningMode {
    static MODE: OnceLock<PipeliningMode> = OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("FERROUI_PROGPU_PIPELINING").ok().as_deref().map(str::trim) {
        Some("off" | "0" | "false") => PipeliningMode::Off,
        Some("on" | "1" | "true") => PipeliningMode::On,
        Some("adaptive" | "auto") => PipeliningMode::Adaptive,
        // Android Vulkan drivers (tile-based Adreno/Mali and emulator gfxstream) penalize
        // multi-band `LOAD_OP_LOAD` render passes and duplicate per-worker glyph/path atlases,
        // so default Android to the fused 1-submit direct retained-layer path (`RenderAndCopy`)
        // unless explicitly opted in via `FERROUI_PROGPU_PIPELINING=on|adaptive`.
        #[cfg(target_os = "android")]
        _ => PipeliningMode::Off,
        #[cfg(not(target_os = "android"))]
        _ => PipeliningMode::Adaptive,
    })
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn performance_cores_of_the_system() -> Option<usize> {
    unsafe extern "C" {
        fn sysctlbyname(
            name: *const c_char,
            old: *mut c_void,
            old_length: *mut usize,
            new: *mut c_void,
            new_length: usize,
        ) -> c_int;
    }
    let mut cores: i32 = 0;
    let mut length = std::mem::size_of::<i32>();
    // SAFETY: `hw.perflevel0.physicalcpu` is a read-only Apple sysctl returning a single `i32`.
    let status = unsafe {
        sysctlbyname(
            c"hw.perflevel0.physicalcpu".as_ptr(),
            (&raw mut cores).cast(),
            &raw mut length,
            ptr::null_mut(),
            0,
        )
    };
    (status == 0 && cores > 0).then_some(cores as usize)
}

#[cfg(windows)]
fn performance_cores_of_the_system() -> Option<usize> {
    const RELATION_PROCESSOR_CORE: u32 = 0;
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

    #[repr(C)]
    struct SystemLogicalProcessorInformationExHeader {
        relationship: u32,
        size: u32,
        flags: u8,
        efficiency_class: u8,
    }

    unsafe extern "system" {
        fn GetLogicalProcessorInformationEx(
            relationship_type: u32,
            buffer: *mut u8,
            returned_length: *mut u32,
        ) -> i32;
        fn GetLastError() -> u32;
    }

    let mut len: u32 = 0;
    // SAFETY: querying required buffer size with null pointer.
    let ok = unsafe {
        GetLogicalProcessorInformationEx(RELATION_PROCESSOR_CORE, ptr::null_mut(), &raw mut len)
    };
    if ok != 0 || unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER || len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    // SAFETY: `buf` is sized to `len` bytes returned by the first call.
    if unsafe { GetLogicalProcessorInformationEx(RELATION_PROCESSOR_CORE, buf.as_mut_ptr(), &raw mut len) } == 0 {
        return None;
    }
    let total = (len as usize).min(buf.len());
    let mut offset = 0usize;
    let mut max_class = 0u8;
    let mut counts = [0usize; 256];
    let mut core_total = 0usize;
    while offset + std::mem::size_of::<SystemLogicalProcessorInformationExHeader>() <= total {
        // SAFETY: header is read unaligned from valid `buf[offset..]`.
        let hdr = unsafe {
            ptr::read_unaligned(
                buf.as_ptr().add(offset) as *const SystemLogicalProcessorInformationExHeader,
            )
        };
        let entry_size = hdr.size as usize;
        if entry_size < std::mem::size_of::<SystemLogicalProcessorInformationExHeader>()
            || offset + entry_size > total
        {
            break;
        }
        if hdr.relationship == RELATION_PROCESSOR_CORE {
            max_class = max_class.max(hdr.efficiency_class);
            counts[hdr.efficiency_class as usize] += 1;
            core_total += 1;
        }
        offset += entry_size;
    }
    let p_cores = counts[max_class as usize];
    if p_cores > 0 {
        Some(p_cores)
    } else if core_total > 0 {
        Some(core_total)
    } else {
        None
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn performance_cores_of_the_system() -> Option<usize> {
    let entries = std::fs::read_dir("/sys/devices/system/cpu").ok()?;
    let mut max_cap = 0u32;
    let mut min_cap = u32::MAX;
    let mut caps = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with("cpu") || !name[3..].bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let cap_path = entry.path().join("cpu_capacity");
        if let Ok(raw) = std::fs::read_to_string(cap_path) {
            if let Ok(cap) = raw.trim().parse::<u32>() {
                if cap > 0 {
                    max_cap = max_cap.max(cap);
                    min_cap = min_cap.min(cap);
                    caps.push(cap);
                }
            }
        }
    }
    if caps.is_empty() || max_cap == min_cap {
        return None;
    }
    let threshold = (max_cap * 3) / 4;
    let perf = caps.into_iter().filter(|&c| c >= threshold).count();
    (perf > 0).then_some(perf)
}

#[cfg(not(any(target_os = "macos", target_os = "ios", windows, target_os = "linux", target_os = "android")))]
fn performance_cores_of_the_system() -> Option<usize> {
    None
}

fn configured_band_count() -> usize {
    static BANDS: OnceLock<usize> = OnceLock::new();
    *BANDS.get_or_init(|| {
        if let Ok(raw) = std::env::var("FERROUI_PROGPU_BANDS") {
            if let Ok(parsed) = raw.trim().parse::<usize>() {
                return parsed.clamp(1, 8);
            }
        }
        let p_cores = performance_cores_of_the_system()
            .unwrap_or_else(|| thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(2)));
        // Reserve P-cores for UI thread, render-thread recording, and OS/Metal scheduling so band
        // workers do not oversubscribe the UI thread on 6-P-core Apple Silicon.
        p_cores.saturating_sub(3).clamp(2, 4)
    })
}

fn band_count_for_height(height: u32) -> usize {
    let max_by_height = (height / MIN_BAND_HEIGHT).max(1) as usize;
    configured_band_count().min(max_by_height).max(1)
}

/// Adaptive horizontal scanline splitter that balances per-band compilation time across workers.
struct BandBalance {
    height: u32,
    bands: usize,
    /// `bands + 1` monotonically increasing row edges: `splits[0] == 0`, `splits[bands] == height`.
    splits: Vec<u32>,
    busy: Vec<f64>,
    frames: u32,
}

impl BandBalance {
    fn new(height: u32, bands: usize) -> Self {
        let bands = bands.max(1);
        let splits = Self::uniform_splits(height, bands);
        Self { height, bands, splits, busy: vec![0.0; bands], frames: 0 }
    }

    fn uniform_splits(height: u32, bands: usize) -> Vec<u32> {
        let mut splits = Vec::with_capacity(bands + 1);
        splits.push(0);
        for i in 1..bands {
            let raw = ((height as u64 * i as u64) / bands as u64) as u32;
            let aligned = (raw / BAND_ALIGN) * BAND_ALIGN;
            let min_y = splits[i - 1] + MIN_BAND_HEIGHT;
            let max_y = height.saturating_sub((bands - i) as u32 * MIN_BAND_HEIGHT);
            splits.push(aligned.clamp(min_y, max_y.max(min_y)));
        }
        splits.push(height);
        splits
    }

    fn reset(&mut self, height: u32, bands: usize) {
        let bands = bands.max(1);
        if self.height == height && self.bands == bands {
            return;
        }
        self.height = height;
        self.bands = bands;
        self.splits = Self::uniform_splits(height, bands);
        self.busy.clear();
        self.busy.resize(bands, 0.0);
        self.frames = 0;
    }

    fn range(&self, band: usize) -> (u32, u32) {
        (self.splits[band], self.splits[band + 1])
    }

    fn record_frame(&mut self, durations: &[Duration]) {
        if self.bands <= 1 || durations.len() != self.bands {
            return;
        }
        for (acc, dur) in self.busy.iter_mut().zip(durations.iter()) {
            *acc += dur.as_secs_f64();
        }
        self.frames += 1;
        if self.frames < BALANCE_WINDOW {
            return;
        }
        let total: f64 = self.busy.iter().sum();
        let mean = total / self.bands as f64;
        let slowest = self.busy.iter().copied().fold(0.0_f64, f64::max);
        if total > 1e-6 && slowest > mean * BALANCE_SLACK {
            let mut next = Vec::with_capacity(self.bands + 1);
            next.push(0u32);
            // Build piecewise-linear cumulative cost curve over y using measured band busy times.
            let mut cum = Vec::with_capacity(self.bands + 1);
            cum.push(0.0_f64);
            let floor_cost = total * 0.01 / self.bands as f64;
            let mut adj_total = 0.0_f64;
            for &b in &self.busy {
                adj_total += b.max(floor_cost);
                cum.push(adj_total);
            }
            for k in 1..self.bands {
                let target = adj_total * (k as f64 / self.bands as f64);
                let mut seg = 0usize;
                while seg + 1 < self.bands && cum[seg + 1] < target {
                    seg += 1;
                }
                let y0 = self.splits[seg] as f64;
                let y1 = self.splits[seg + 1] as f64;
                let c0 = cum[seg];
                let c1 = cum[seg + 1];
                let frac = if c1 > c0 { ((target - c0) / (c1 - c0)).clamp(0.0, 1.0) } else { 0.5 };
                let ideal_y = y0 + (y1 - y0) * frac;
                // Dampen movement (60% toward ideal) to prevent oscillation.
                let blended = self.splits[k] as f64 * 0.4 + ideal_y * 0.6;
                let aligned = ((blended / BAND_ALIGN as f64).round() as u32) * BAND_ALIGN;
                let min_y = next[k - 1] + MIN_BAND_HEIGHT;
                let max_y = self.height.saturating_sub((self.bands - k) as u32 * MIN_BAND_HEIGHT);
                next.push(aligned.clamp(min_y, max_y.max(min_y)));
            }
            next.push(self.height);
            self.splits = next;
        }
        self.busy.fill(0.0);
        self.frames = 0;
    }
}

struct PipelinePolicy {
    mode: PipeliningMode,
    pipelined: bool,
    last_begin: Option<Instant>,
    late: u32,
    light: u32,
}

impl PipelinePolicy {
    fn new(mode: PipeliningMode) -> Self {
        Self { mode, pipelined: mode == PipeliningMode::On, last_begin: None, late: 0, light: 0 }
    }

    fn is_pipelined(&self) -> bool {
        self.pipelined
    }

    fn frame_begins(&mut self, now: Instant, previous_cost: Option<Duration>) -> bool {
        match self.mode {
            PipeliningMode::Off => return false,
            PipeliningMode::On => return true,
            PipeliningMode::Adaptive => {}
        }
        let period = self.last_begin.map(|last| now.saturating_duration_since(last));
        self.last_begin = Some(now);
        let paused = |period: &Duration| period.saturating_sub(previous_cost.unwrap_or_default()) > STREAM_GAP;
        let Some(period) = period.filter(|period| !paused(period)) else {
            self.pipelined = false;
            self.late = 0;
            self.light = 0;
            return false;
        };
        if self.pipelined {
            let light = previous_cost.is_some_and(|cost| cost * 10 <= period * 3);
            self.light = if light { self.light + 1 } else { 0 };
            if self.light >= LIGHT_FRAMES {
                self.pipelined = false;
                self.light = 0;
                self.late = 0;
            }
        } else {
            let late = previous_cost.is_some_and(|cost| cost >= MIN_LATE_COST && cost * 2 >= period);
            self.late = if late { self.late + 1 } else { 0 };
            if self.late >= LATE_FRAMES {
                self.pipelined = true;
                self.late = 0;
                self.light = 0;
            }
        }
        self.pipelined
    }
}

#[derive(Clone, Copy)]
struct RawExternalImage {
    resource_id: u64,
    generation: u64,
    view: usize,
    width: u32,
    height: u32,
}

struct SharedJob {
    stream: Vec<u8>,
    scene_id: u64,
    generation: u64,
    images: Vec<RawExternalImage>,
    target_view: usize,
    width: u32,
    height: u32,
    preserve: bool,
    frame_clear: Option<progpu_native_color>,
}

struct WorkerJob {
    shared: Arc<SharedJob>,
    /// `Some((y0, y1))` renders only rows `[y0, y1)` using `PROGPU_NATIVE_SCENE_FRAME_PARTIAL_DAMAGE`;
    /// `None` renders the entire target.
    band: Option<(u32, u32)>,
    band_index: usize,
}

struct WorkerResult {
    outcome: Result<(), String>,
    elapsed: Duration,
}

struct WorkerShared {
    job: Option<WorkerJob>,
    result: Option<WorkerResult>,
    shutdown: bool,
}

struct ProGpuWorker {
    shared: Arc<(Mutex<WorkerShared>, Condvar)>,
    handle: Option<JoinHandle<()>>,
}

impl ProGpuWorker {
    fn spawn(band_index: usize, instance: usize, device: usize, queue: usize, format: TargetFormat) -> Option<Self> {
        let shared = Arc::new((
            Mutex::new(WorkerShared { job: None, result: None, shutdown: false }),
            Condvar::new(),
        ));
        let ready = Arc::new((Mutex::new(Option::<bool>::None), Condvar::new()));
        let worker_shared = shared.clone();
        let worker_ready = ready.clone();
        let handle = thread::Builder::new()
            .name(format!("progpu-band-{band_index}"))
            .spawn(move || {
                Self::run_thread(instance, device, queue, format, worker_shared, worker_ready);
            })
            .ok()?;

        let (lock, cvar) = &*ready;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        while guard.is_none() {
            guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
        if *guard != Some(true) {
            let _ = handle.join();
            return None;
        }
        Some(Self { shared, handle: Some(handle) })
    }

    fn run_thread(
        instance: usize,
        device: usize,
        queue: usize,
        format: TargetFormat,
        shared: Arc<(Mutex<WorkerShared>, Condvar)>,
        ready: Arc<(Mutex<Option<bool>>, Condvar)>,
    ) {
        // Initialize wgpu-native thread-local lock state on this worker thread.
        unsafe { wgpuDevicePoll(device as WGPUDevice, 0, ptr::null()) };

        let engine_format = match format {
            TargetFormat::Rgba8 => PROGPU_NATIVE_TEXTURE_FORMAT_RGBA8_UNORM,
            TargetFormat::Bgra8 => PROGPU_NATIVE_TEXTURE_FORMAT_BGRA8_UNORM,
        };
        let options = progpu_native_dawn_engine_options {
            struct_size: std::mem::size_of::<progpu_native_dawn_engine_options>() as u32,
            native_abi_version: PROGPU_NATIVE_ABI_VERSION,
            adapter_abi_version: PROGPU_NATIVE_DAWN_ADAPTER_ABI_VERSION,
            provider_abi_version: PROGPU_NATIVE_DAWN_REQUIRED_PROVIDER_ABI_VERSION,
            target_format: engine_format,
            reserved: 0,
            resolver_context: progpu_native_sys::resolver_context(),
            resolve_proc: Some(progpu_native_sys::resolve_webgpu_proc),
            instance,
            device,
            queue,
            flags: (PROGPU_NATIVE_ENGINE_GROUPS_BEFORE_ROOT_PASS | PROGPU_NATIVE_ENGINE_TRUSTED_SCENE_STREAM) as u64,
        };
        let mut engine: *mut progpu_native_engine = ptr::null_mut();
        let status = unsafe { progpu_native_dawn_engine_create(&options, &mut engine) };
        let created = status == PROGPU_NATIVE_STATUS_SUCCESS && !engine.is_null();
        {
            let (lock, cvar) = &*ready;
            *lock.lock().unwrap_or_else(|e| e.into_inner()) = Some(created);
            cvar.notify_all();
        }
        if !created {
            return;
        }

        let mut outlines_seen: u64 = 0;
        let mut reg_outlines: Vec<progpu_native_registered_glyph_outline> = Vec::new();
        let mut reg_segments: Vec<progpu_native_path_segment> = Vec::new();
        let mut bindings: Vec<progpu_native_scene_external_image_binding> = Vec::new();

        let (lock, cvar) = &*shared;
        loop {
            let job = {
                let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                while guard.job.is_none() && !guard.shutdown {
                    guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                }
                if guard.shutdown {
                    break;
                }
                guard.job.take().unwrap()
            };

            let started = Instant::now();
            let outcome = Self::execute_job(
                engine,
                &mut outlines_seen,
                &mut reg_outlines,
                &mut reg_segments,
                &mut bindings,
                &job,
            );
            let elapsed = started.elapsed();
            // Drop our Arc<SharedJob> BEFORE signaling completion so the render thread can
            // immediately recycle `SharedJob::stream` via `Arc::try_unwrap`.
            drop(job);

            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            guard.result = Some(WorkerResult { outcome, elapsed });
            cvar.notify_all();
        }

        unsafe { progpu_native_engine_destroy(engine) };
    }

    fn last_error(engine: *mut progpu_native_engine) -> String {
        let mut message = [0 as c_char; 512];
        unsafe {
            progpu_native_engine_get_last_error(engine, message.as_mut_ptr(), message.len());
            CStr::from_ptr(message.as_ptr()).to_string_lossy().into_owned()
        }
    }

    fn flush_registration(
        engine: *mut progpu_native_engine,
        outlines: &mut Vec<progpu_native_registered_glyph_outline>,
        segments: &mut Vec<progpu_native_path_segment>,
    ) {
        if outlines.is_empty() {
            return;
        }
        let status = unsafe {
            progpu_native_engine_register_glyph_outlines(
                engine,
                outlines.as_ptr(),
                outlines.len(),
                segments.as_ptr(),
                segments.len(),
            )
        };
        if status != PROGPU_NATIVE_STATUS_SUCCESS {
            for outline in outlines.iter() {
                let _ = unsafe {
                    progpu_native_engine_register_glyph_outlines(engine, outline, 1, segments.as_ptr(), segments.len())
                };
            }
        }
        outlines.clear();
        segments.clear();
    }

    fn sync_outlines(
        engine: *mut progpu_native_engine,
        outlines_seen: &mut u64,
        outlines: &mut Vec<progpu_native_registered_glyph_outline>,
        segments: &mut Vec<progpu_native_path_segment>,
    ) {
        if outline_log::last() == *outlines_seen {
            return;
        }
        let (entries, last) = outline_log::after(*outlines_seen);
        for entry in &entries {
            match entry {
                Entry::Outline(outline) => {
                    if outlines.len() >= REGISTRATION_OUTLINES
                        || (!outlines.is_empty() && segments.len() + outline.segments.len() > REGISTRATION_SEGMENTS)
                    {
                        Self::flush_registration(engine, outlines, segments);
                    }
                    outlines.push(progpu_native_registered_glyph_outline {
                        key: outline.key(),
                        segment_offset: segments.len() as u64,
                        segment_count: outline.segments.len() as u64,
                        min_x: outline.min_x,
                        min_y: outline.min_y,
                        max_x: outline.max_x,
                        max_y: outline.max_y,
                    });
                    segments.extend_from_slice(&outline.segments);
                }
                Entry::Release(instance) => {
                    Self::flush_registration(engine, outlines, segments);
                    let _ = unsafe { progpu_native_engine_release_glyph_face(engine, *instance) };
                }
            }
        }
        Self::flush_registration(engine, outlines, segments);
        *outlines_seen = last;
    }

    fn execute_job(
        engine: *mut progpu_native_engine,
        outlines_seen: &mut u64,
        reg_outlines: &mut Vec<progpu_native_registered_glyph_outline>,
        reg_segments: &mut Vec<progpu_native_path_segment>,
        bindings: &mut Vec<progpu_native_scene_external_image_binding>,
        job: &WorkerJob,
    ) -> Result<(), String> {
        Self::sync_outlines(engine, outlines_seen, reg_outlines, reg_segments);

        let shared = &job.shared;
        let report_perf = job.band_index == 0 && crate::perf::enabled();
        let perf_started = report_perf.then(Instant::now);

        bindings.clear();
        for img in &shared.images {
            bindings.push(progpu_native_scene_external_image_binding {
                struct_size: std::mem::size_of::<progpu_native_scene_external_image_binding>() as u32,
                flags: PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_PRIMARY,
                resource_id: img.resource_id,
                generation: img.generation,
                texture_view: img.view,
                width: img.width,
                height: img.height,
                reserved0: 0,
                reserved1: 0,
            });
        }
        let bind_status = unsafe {
            progpu_native_engine_bind_scene_external_images(engine, bindings.as_ptr(), bindings.len())
        };
        if bind_status != PROGPU_NATIVE_STATUS_SUCCESS {
            return Err(format!(
                "the pipelined engine refused external images (status {bind_status}): {}",
                Self::last_error(engine)
            ));
        }

        let perf_rendering = perf_started.map(|_| Instant::now());
        let mut frame: progpu_native_scene_frame = unsafe { std::mem::zeroed() };
        frame.struct_size = std::mem::size_of::<progpu_native_scene_frame>() as u32;
        frame.scene_id = shared.scene_id;
        frame.generation = shared.generation;
        frame.width = shared.width;
        frame.height = shared.height;
        frame.dpi_scale = 1.0;
        frame.target_view = shared.target_view;
        if let Some((y0, y1)) = job.band {
            frame.flags |= PROGPU_NATIVE_SCENE_FRAME_DAMAGE_RECT;
            frame.damage_x = 0.0;
            frame.damage_y = y0 as f32;
            frame.damage_width = shared.width as f32;
            frame.damage_height = (y1.saturating_sub(y0)) as f32;
            match shared.frame_clear {
                Some(clear) => {
                    frame.clear_color = progpu_native_color {
                        r: clear.r * clear.a,
                        g: clear.g * clear.a,
                        b: clear.b * clear.a,
                        a: clear.a,
                    };
                }
                None => {
                    frame.clear_color = progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
                    frame.flags |= PROGPU_NATIVE_SCENE_FRAME_PRESERVE_TARGET;
                }
            }
        } else {
            match shared.frame_clear {
                Some(clear) => {
                    frame.clear_color = progpu_native_color {
                        r: clear.r * clear.a,
                        g: clear.g * clear.a,
                        b: clear.b * clear.a,
                        a: clear.a,
                    };
                }
                None => {
                    frame.clear_color = progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
                    if shared.preserve {
                        frame.flags |= PROGPU_NATIVE_SCENE_FRAME_PRESERVE_TARGET;
                    }
                }
            }
        }
        if report_perf && crate::perf::stages() {
            frame.flags |= PROGPU_NATIVE_SCENE_FRAME_CAPTURE_CPU_STAGES;
        }
        let mut scene_metrics: progpu_native_scene_metrics = unsafe { std::mem::zeroed() };
        scene_metrics.struct_size = std::mem::size_of::<progpu_native_scene_metrics>() as u32;
        let mut frame_metrics: progpu_native_scene_frame_metrics = unsafe { std::mem::zeroed() };
        frame_metrics.struct_size = std::mem::size_of::<progpu_native_scene_frame_metrics>() as u32;
        // Zero-copy borrowed render: workers read directly from Arc<SharedJob>::stream without
        // copying or retaining a separate semantic_scene_snapshot per band worker.
        let render_status = unsafe {
            progpu_native_engine_render_scene_borrowed(
                engine,
                &frame,
                shared.stream.as_ptr() as *const c_void,
                shared.stream.len(),
                &mut scene_metrics,
                &mut frame_metrics,
            )
        };
        if render_status != PROGPU_NATIVE_STATUS_SUCCESS {
            return Err(format!(
                "the pipelined engine did not render the scene (status {render_status}): {}",
                Self::last_error(engine)
            ));
        }
        if let (Some(started), Some(rendering)) = (perf_started, perf_rendering) {
            crate::perf::scene(
                shared.stream.len(),
                rendering.saturating_duration_since(started),
                &scene_metrics,
                rendering.elapsed(),
                &frame_metrics,
            );
            let mut layer_metrics: progpu_native_layer_metrics = unsafe { std::mem::zeroed() };
            layer_metrics.struct_size = std::mem::size_of::<progpu_native_layer_metrics>() as u32;
            if unsafe { progpu_native_engine_get_layer_metrics(engine, &mut layer_metrics) } == PROGPU_NATIVE_STATUS_SUCCESS {
                crate::perf::layers(&layer_metrics);
            }
        }
        Ok(())
    }

    fn dispatch(&self, job: WorkerJob) {
        let (lock, cvar) = &*self.shared;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        guard.job = Some(job);
        cvar.notify_one();
    }

    fn wait(&self) -> WorkerResult {
        let (lock, cvar) = &*self.shared;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        while guard.result.is_none() {
            guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
        guard.result.take().unwrap()
    }
}

impl Drop for ProGpuWorker {
    fn drop(&mut self) {
        {
            let (lock, cvar) = &*self.shared;
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            guard.shutdown = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

struct StagedFrame {
    shared: Arc<SharedJob>,
    has_effects: bool,
    images: Vec<SampledTexture>,
}

struct Inner {
    gpu: Option<Rc<Gpu>>,
    engine: Option<Rc<ProGpuEngine>>,
    texture: Option<Rc<GpuTexture>>,
    scene: RefCell<Option<SceneBuilder>>,
    recycled_stream: RefCell<Vec<u8>>,
    policy: RefCell<PipelinePolicy>,
    last_frame_cost: Cell<Option<Duration>>,
    /// Dedicated band worker threads spawned lazily when pipelining activates.
    /// Dropped BEFORE `texture` and `gpu` so the GPU device outlives all workers.
    workers: RefCell<Vec<ProGpuWorker>>,
    busy_workers: Cell<usize>,
    in_flight_job: RefCell<Option<Arc<SharedJob>>>,
    balance: RefCell<BandBalance>,
    /// Sampled textures kept alive on the render thread while the workers run a frame.
    in_flight_images: RefCell<Vec<SampledTexture>>,
    /// Frame recorded on the render thread waiting for the previous frame's blit before
    /// being dispatched to the worker threads.
    staged: RefCell<Option<StagedFrame>>,
    /// Direct-mode recording deferred until `blit_replacing` so the render pass and
    /// present copy encode into ONE single WebGPU command buffer (`set_present_copy`).
    staged_direct: RefCell<Option<(Recording, Instant)>>,
    has_rendered_once: Cell<bool>,
    /// Encoded scene stream byte size of the previous frame (guards against activating
    /// multi-band pipelining on light dirty-rect frames like `wall/20`).
    last_stream_bytes: Cell<usize>,
    /// Dirty row span `[y0, y1)` of the current frame, set by `ServerCompositionTarget`.
    frame_dirty_rows: Cell<Option<(i32, i32)>>,
    format: TargetFormat,
    size: PixelSize,
    dpi: Vector,
    frame_target_scaling: Option<Rc<Cell<f64>>>,
    failed: Cell<bool>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Ensure all workers finish and exit before GPU textures and device drop.
        let busy = self.busy_workers.get();
        if busy > 0 {
            let workers = self.workers.borrow();
            for worker in workers.iter().take(busy) {
                let _ = worker.wait();
            }
            self.busy_workers.set(0);
        }
        self.in_flight_job.borrow_mut().take();
        self.staged.borrow_mut().take();
        self.staged_direct.borrow_mut().take();
        self.in_flight_images.borrow_mut().clear();
        self.workers.borrow_mut().clear();
    }
}

impl Inner {
    fn target_band_count(&self) -> usize {
        let height = self.texture.as_ref().map_or(self.size.height.max(1) as u32, |t| t.height());
        band_count_for_height(height)
    }

    fn finish_workers(&self) -> Option<Duration> {
        let busy = self.busy_workers.get();
        if busy == 0 {
            return None;
        }
        let mut max_elapsed = Duration::ZERO;
        let mut band_durations = Vec::with_capacity(busy);
        let mut first_error: Option<String> = None;
        {
            let workers = self.workers.borrow();
            for worker in workers.iter().take(busy) {
                let res = worker.wait();
                if res.elapsed > max_elapsed {
                    max_elapsed = res.elapsed;
                }
                band_durations.push(res.elapsed);
                if let Err(err) = res.outcome {
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                }
            }
        }
        self.busy_workers.set(0);
        self.in_flight_images.borrow_mut().clear();
        if let Some(shared) = self.in_flight_job.borrow_mut().take() {
            if let Ok(owned) = Arc::try_unwrap(shared) {
                *self.recycled_stream.borrow_mut() = owned.stream;
            }
        }
        if busy > 1 {
            self.balance.borrow_mut().record_frame(&band_durations);
        }
        match first_error {
            None => {
                if let Some(tex) = &self.texture {
                    tex.changed();
                    self.has_rendered_once.set(true);
                }
            }
            Some(error) => {
                self.failed.set(true);
                notes::failure(&format!("a pipelined layer frame failed: {error}"));
            }
        }
        Some(max_elapsed)
    }

    fn ensure_workers(&self) -> bool {
        let desired = self.target_band_count();
        if !self.workers.borrow().is_empty() {
            return true;
        }
        let Some(gpu) = &self.gpu else { return false };
        let (instance, device, queue) = gpu.device().raw_handles();
        let mut spawned = Vec::with_capacity(desired);
        for index in 0..desired {
            if let Some(worker) = ProGpuWorker::spawn(index, instance, device, queue, self.format) {
                spawned.push(worker);
            } else {
                break;
            }
        }
        if spawned.is_empty() {
            return false;
        }
        let height = self.texture.as_ref().map_or(self.size.height.max(1) as u32, |t| t.height());
        self.balance.borrow_mut().reset(height, spawned.len());
        *self.workers.borrow_mut() = spawned;
        // Release scene snapshot and staging buffers retained by the idle direct-mode engine
        // now that band workers own rendering.
        if let Some(engine) = &self.engine {
            engine.trim_memory();
        }
        true
    }

    fn dispatch_staged(&self) {
        let Some(staged) = self.staged.borrow_mut().take() else { return };
        if !self.ensure_workers() {
            self.failed.set(true);
            return;
        }
        *self.in_flight_images.borrow_mut() = staged.images;
        let workers = self.workers.borrow();
        let can_band = !staged.has_effects
            && staged.shared.frame_clear.is_none()
            && staged.shared.stream.len() >= MIN_MULTI_BAND_STREAM_BYTES
            && workers.len() > 1
            && staged.shared.height >= MIN_BAND_HEIGHT * 2;
        if can_band {
            let mut balance = self.balance.borrow_mut();
            balance.reset(staged.shared.height, workers.len());
            for (index, worker) in workers.iter().enumerate() {
                let (y0, y1) = balance.range(index);
                worker.dispatch(WorkerJob {
                    shared: Arc::clone(&staged.shared),
                    band: Some((y0, y1)),
                    band_index: index,
                });
            }
            self.busy_workers.set(workers.len());
        } else {
            workers[0].dispatch(WorkerJob {
                shared: Arc::clone(&staged.shared),
                band: None,
                band_index: 0,
            });
            self.busy_workers.set(1);
        }
        *self.in_flight_job.borrow_mut() = Some(staged.shared);
    }

    fn execute_staged_direct(&self, present_dst: Option<(WGPUTexture, Option<WGPUTextureView>, u32, u32)>) -> Option<Instant> {
        let (mut recording, started) = self.staged_direct.borrow_mut().take()?;
        if let (Some(engine), Some(texture)) = (&self.engine, &self.texture) {
            let (tw, th) = (texture.width(), texture.height());
            let mut deferred_resize_copy: Option<(WGPUTexture, Option<WGPUTextureView>, u32, u32, bool)> = None;
            if let Some((dst, dst_view, dw, dh)) = present_dst {
                if dw == tw && dh == th {
                    engine.set_present_copy(texture.raw(), dst);
                } else {
                    deferred_resize_copy = Some((dst, dst_view, dw.min(tw), dh.min(th), dw > tw || dh > th));
                }
            }
            match recording.render(engine, texture.view(), tw, th, self.has_rendered_once.get()) {
                Ok(()) => {
                    texture.changed();
                    self.has_rendered_once.set(true);
                    if let (Some((dst, dst_view, cw, ch, needs_clear)), Some(gpu)) = (deferred_resize_copy, &self.gpu) {
                        if needs_clear {
                            if let Some(view) = dst_view {
                                gpu.device().copy_texture_cleared(texture.raw(), dst, view, cw, ch);
                            } else if cw > 0 && ch > 0 {
                                gpu.device().copy_texture(texture.raw(), dst, cw, ch);
                            }
                        } else if cw > 0 && ch > 0 {
                            gpu.device().copy_texture(texture.raw(), dst, cw, ch);
                        }
                    }
                }
                Err(error) => {
                    engine.clear_present_copy();
                    self.failed.set(true);
                    notes::failure(&format!("a layer was not drawn: {error}"));
                }
            }
            if present_dst.is_none() {
                self.last_frame_cost.set(Some(started.elapsed()));
            }
            self.last_stream_bytes.set(recording.scene.built_byte_len());
        }
        *self.scene.borrow_mut() = Some(recording.scene);
        Some(started)
    }
}

/// A format-matched (`BGRA8Unorm` or `RGBA8Unorm`) window backing layer that runs directly on
/// light frames and pipelines multi-band parallel scene compilation + WebGPU encoding + GPU
/// execution on worker threads for sustained heavy frames.
pub(crate) struct ProGpuPipelinedLayer {
    inner: Rc<Inner>,
}

impl ProGpuPipelinedLayer {
    #[allow(dead_code)]
    pub(crate) fn new(gpu: Option<Rc<Gpu>>, size: PixelSize, dpi: Vector) -> Self {
        Self::new_with_format(gpu, size, dpi, TargetFormat::Bgra8, None)
    }

    pub(crate) fn new_with_format(
        gpu: Option<Rc<Gpu>>,
        size: PixelSize,
        dpi: Vector,
        format: TargetFormat,
        frame_target_scaling: Option<Rc<Cell<f64>>>,
    ) -> Self {
        Self::new_with_format_and_mode(gpu, size, dpi, format, pipelining_mode(), frame_target_scaling)
    }

    #[cfg(test)]
    fn new_with_mode(gpu: Option<Rc<Gpu>>, size: PixelSize, dpi: Vector, mode: PipeliningMode) -> Self {
        Self::new_with_format_and_mode(gpu, size, dpi, TargetFormat::Bgra8, mode, None)
    }

    fn new_with_format_and_mode(
        gpu: Option<Rc<Gpu>>,
        size: PixelSize,
        dpi: Vector,
        format: TargetFormat,
        mode: PipeliningMode,
        frame_target_scaling: Option<Rc<Cell<f64>>>,
    ) -> Self {
        let engine = gpu.as_ref().and_then(|g| match format {
            TargetFormat::Bgra8 => g.bgra_layer().cloned(),
            TargetFormat::Rgba8 => g.offscreen().cloned(),
        });
        let texture = gpu.as_ref().filter(|_| engine.is_some()).map(|g| {
            GpuTexture::new_with_format(
                g.device(),
                size.width.max(1) as u32,
                size.height.max(1) as u32,
                format.texture_format(),
            )
        });
        let height = texture.as_ref().map_or(size.height.max(1) as u32, |t| t.height());
        let initial_bands = band_count_for_height(height);
        Self {
            inner: Rc::new(Inner {
                gpu,
                engine,
                texture,
                scene: RefCell::new(None),
                recycled_stream: RefCell::new(Vec::new()),
                policy: RefCell::new(PipelinePolicy::new(mode)),
                last_frame_cost: Cell::new(None),
                workers: RefCell::new(Vec::new()),
                busy_workers: Cell::new(0),
                in_flight_job: RefCell::new(None),
                balance: RefCell::new(BandBalance::new(height, initial_bands)),
                in_flight_images: RefCell::new(Vec::new()),
                staged: RefCell::new(None),
                staged_direct: RefCell::new(None),
                has_rendered_once: Cell::new(false),
                last_stream_bytes: Cell::new(0),
                frame_dirty_rows: Cell::new(None),
                format,
                size,
                dpi,
                frame_target_scaling,
                failed: Cell::new(false),
            }),
        }
    }

    fn pixel_format(&self) -> PixelFormat {
        match self.inner.format {
            TargetFormat::Bgra8 => PixelFormat::BGRA8888,
            TargetFormat::Rgba8 => PixelFormat::RGBA8888,
        }
    }
}

impl IBitmapImpl for ProGpuPipelinedLayer {
    fn dpi(&self) -> Vector {
        self.inner.dpi
    }

    fn pixel_size(&self) -> PixelSize {
        self.inner.size
    }

    fn version(&self) -> i32 {
        self.inner.texture.as_ref().map_or(0, |t| t.version() as i32)
    }

    fn save(&self, stream: &mut dyn io::Write, options: &BitmapEncoderOptions) -> io::Result<()> {
        self.complete_pending_frame();
        let Some(texture) = &self.inner.texture else {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "a layer without a device has no content to encode"));
        };
        let (width, height) = (texture.width(), texture.height());
        encode(&texture.read(), width, height, width as usize * 4, self.pixel_format(), AlphaFormat::Premul, stream, options)
    }

    fn dispose(&self) {
        self.complete_pending_frame();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDrawingContextLayerImpl for ProGpuPipelinedLayer {
    fn blit(&self, context: &mut dyn IDrawingContextImpl) {
        let _ = self.blit_replacing(context);
    }

    fn can_blit(&self) -> bool {
        self.inner.texture.is_some()
    }

    fn blit_replacing(&self, context: &mut dyn IDrawingContextImpl) -> bool {
        let Some(progpu_ctx) = context.as_any_mut().downcast_mut::<ProGpuDrawingContext>() else {
            return false;
        };
        let Some(texture) = self.inner.texture.clone() else {
            return false;
        };
        if self.inner.staged_direct.borrow().is_some() {
            let (src_w, src_h) = (texture.width(), texture.height());
            let inner = self.inner.clone();
            progpu_ctx.set_present_blit(PresentBlit::RenderAndCopy(
                src_w,
                src_h,
                Box::new(move |drawable, drawable_view, width, height| {
                    let started = inner.execute_staged_direct(Some((drawable, drawable_view, width, height)));
                    // Record submission CPU/encoding cost before `session.dispose()` waits on
                    // synchronous offscreen GPU readback fences.
                    if let Some(started) = started {
                        inner.last_frame_cost.set(Some(started.elapsed()));
                    }
                    Box::new(|| {})
                }),
            ));
            return true;
        }
        // Ensure all bands currently rendering into `texture` have finished submitting to the
        // shared Metal command queue before we enqueue the blit.
        let _ = self.inner.finish_workers();
        let inner = self.inner.clone();
        progpu_ctx.set_present_blit(PresentBlit::Copy(
            texture,
            Box::new(move || {
                inner.dispatch_staged();
            }),
            Box::new(|| {}),
        ));
        true
    }

    fn set_frame_dirty_rows(&self, rows: Option<(i32, i32)>) {
        self.inner.frame_dirty_rows.set(rows);
    }

    fn is_corrupted(&self) -> bool {
        self.inner.failed.get()
    }

    fn has_pending_frame(&self) -> bool {
        self.inner.staged.borrow().is_some()
            || self.inner.staged_direct.borrow().is_some()
            || self.inner.busy_workers.get() > 0
    }

    fn draws_ahead_of_target(&self) -> bool {
        self.inner.texture.is_some()
            && self.inner.has_rendered_once.get()
            && self.inner.policy.borrow().is_pipelined()
    }

    fn complete_pending_frame(&self) {
        self.inner.execute_staged_direct(None);
        if self.inner.staged.borrow().is_some() {
            let _ = self.inner.finish_workers();
            self.inner.dispatch_staged();
        }
        let _ = self.inner.finish_workers();
    }

    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
        let started = Instant::now();
        let policy_wants = self.inner.policy.borrow_mut().frame_begins(started, self.inner.last_frame_cost.get());
        // Always draw the very first frame directly so `texture` holds valid pixels before the
        // first pipelined tick blits it while holding the next frame back. Also keep small
        // dirty-rect frames (e.g. `wall/20`) on the fused 1-submit direct path instead of
        // spawning worker engines that cannot split a sub-256 KiB stream across bands.
        let heavy_enough = self.inner.policy.borrow().mode == PipeliningMode::On
            || self.inner.last_stream_bytes.get() >= MIN_MULTI_BAND_STREAM_BYTES;
        let pipelined = self.inner.has_rendered_once.get() && policy_wants && heavy_enough && self.inner.ensure_workers();
        if !pipelined {
            // Make sure any previously pipelined work finishes before direct rendering touches `texture`.
            self.complete_pending_frame();
        } else {
            // Never leave an unexecuted direct frame behind on a direct -> pipelined transition.
            self.inner.execute_staged_direct(None);
            // If an earlier pipelined frame remained staged without being dispatched (e.g. the
            // previous tick returned early on `NotReady` before `blit_replacing`), start rendering
            // it now so it overlaps this frame's recording and is never overwritten.
            if self.inner.staged.borrow().is_some() {
                let _ = self.inner.finish_workers();
                self.inner.dispatch_staged();
            }
        }
        let use_band_clear = pipelined && self.inner.workers.borrow().len() > 1;
        let scene = self.inner.scene.borrow_mut().take().unwrap_or_default();
        let inner = self.inner.clone();
        let mut ctx = ProGpuDrawingContext::with_gpu(
            scene,
            self.inner.gpu.clone(),
            Some(Box::new(move |mut recording| {
                let record_elapsed = started.elapsed();
                if let Some(error) = recording.error {
                    inner.failed.set(true);
                    notes::failure(&format!("a layer frame recording failed: {error}"));
                    *inner.scene.borrow_mut() = Some(recording.scene);
                    return;
                }
                if pipelined {
                    if let Some(texture) = &inner.texture {
                        let (scene_id, generation) = (recording.scene.scene_id(), recording.scene.generation());
                        let recycle = std::mem::take(&mut *inner.recycled_stream.borrow_mut());
                        match recording.scene.take_built_stream(recycle) {
                            Ok(stream) => {
                                inner.last_stream_bytes.set(stream.len());
                                let mut raw_images: Vec<RawExternalImage> = recording
                                    .images
                                    .iter()
                                    .map(|img| RawExternalImage {
                                        resource_id: img.resource_id,
                                        generation: img.generation,
                                        view: img.texture.view() as usize,
                                        width: img.texture.width(),
                                        height: img.texture.height(),
                                    })
                                    .collect();
                                raw_images.sort_by_key(|img| img.resource_id);
                                let shared = Arc::new(SharedJob {
                                    stream,
                                    scene_id,
                                    generation,
                                    images: raw_images,
                                    target_view: texture.view() as usize,
                                    width: texture.width(),
                                    height: texture.height(),
                                    preserve: true,
                                    frame_clear: recording.frame_clear,
                                });
                                // Wait for the previous in-flight frame to finish submitting so `texture`
                                // is ready for `blit_replacing`; the new frame stays staged and will be
                                // dispatched immediately after `blit_replacing` presents the previous
                                // frame (or at the start of the next `create_drawing_context` if this
                                // tick skipped `blit_replacing`).
                                let worker_elapsed = inner.finish_workers().unwrap_or_default();
                                inner.last_frame_cost.set(Some(record_elapsed + worker_elapsed));
                                // Defensive: never overwrite an undispatched staged frame.
                                if inner.staged.borrow().is_some() {
                                    inner.dispatch_staged();
                                    let _ = inner.finish_workers();
                                }
                                *inner.staged.borrow_mut() = Some(StagedFrame {
                                    shared,
                                    has_effects: recording.has_effects,
                                    images: recording.images,
                                });
                            }
                            Err(error) => {
                                inner.failed.set(true);
                                notes::failure(&format!("a pipelined scene stream failed to build: {error}"));
                            }
                        }
                    }
                } else if inner.engine.is_some() && inner.texture.is_some() {
                    // Defer direct-mode execution until `blit_replacing` so the render pass
                    // and present copy merge into one single WebGPU queue submission.
                    *inner.staged_direct.borrow_mut() = Some((recording, started));
                    return;
                }
                *inner.scene.borrow_mut() = Some(recording.scene);
            })),
        )
        .with_viewport(self.inner.size);
        if let Some(scaling) = &self.inner.frame_target_scaling {
            ctx = ctx.with_frame_target_scaling(scaling.clone());
        }
        if use_band_clear {
            ctx = ctx.with_band_clear();
        }
        Box::new(ctx)
    }

    fn create_shared_snapshot(&self) -> Arc<SharedBitmapImpl> {
        self.complete_pending_frame();
        let size = self.inner.size;
        let bitmap = ProGpuBitmap::new(size, self.inner.dpi, self.pixel_format(), AlphaFormat::Premul);
        if let Some(texture) = &self.inner.texture {
            if texture.width() == size.width as u32 && texture.height() == size.height as u32 {
                bitmap.set_pixels(&texture.read());
            }
        }
        Arc::new(bitmap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::ProGpuDevice;
    use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
    use ferroui_base::media::{BoxShadows, Color, PenLineCap, PenLineJoin};
    use ferroui_base::platform::IDrawingContextImpl;
    use ferroui_base::{Point, Rect, RoundedRect};

    #[test]
    fn band_balance_converges_on_uneven_workload() {
        let mut bal = BandBalance::new(1600, 4);
        assert_eq!(bal.splits, vec![0, 400, 800, 1200, 1600]);
        // Simulate all cost concentrated in the bottom half (bands 2 and 3).
        for _ in 0..BALANCE_WINDOW {
            bal.record_frame(&[
                Duration::from_micros(200),
                Duration::from_micros(200),
                Duration::from_micros(4000),
                Duration::from_micros(4000),
            ]);
        }
        // Top split should move down (> 400) so band 0 covers more cheap rows.
        assert!(bal.splits[1] > 400, "expected splits[1] > 400, got {:?}", bal.splits);
        assert_eq!(bal.splits[0], 0);
        assert_eq!(bal.splits[4], 1600);
        for w in bal.splits.windows(2) {
            assert!(w[1] - w[0] >= MIN_BAND_HEIGHT);
            if w[1] != 1600 {
                assert_eq!(w[1] % BAND_ALIGN, 0);
            }
        }
    }

    #[test]
    fn multi_band_renders_pixel_identical_to_single_band() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let width = 320u32;
        let height = 320u32;

        let build_scene = |defer_clear: bool| {
            let scene = SceneBuilder::new();
            let mut ctx = ProGpuDrawingContext::with_gpu(scene, Some(gpu.clone()), None)
                .with_viewport(PixelSize::new(width as i32, height as i32));
            if defer_clear {
                ctx = ctx.with_band_clear();
            }
            ctx.clear(Color::from_argb(255, 18, 22, 28));
            let bg = ImmutableSolidColorBrush::new(Color::from_argb(255, 40, 80, 160));
            let accent = ImmutableSolidColorBrush::new(Color::from_argb(200, 240, 120, 40));
            let stroke_brush = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(255, 220, 240, 255)));
            let pen = ImmutablePen::new(Some(stroke_brush), 2.0, None, PenLineCap::Flat, PenLineJoin::Miter, 10.0);
            for row in 0..8 {
                let y = row as f64 * 38.0 + 10.0;
                // Span across band boundaries (80, 160, 240).
                ctx.push_clip(Rect::new(12.0, y, 296.0, 32.0));
                ctx.draw_rectangle(
                    Some(&bg),
                    Some(&pen),
                    RoundedRect::from_radius_xy(Rect::new(16.0, y + 2.0, 288.0, 28.0), 6.0, 6.0),
                    &BoxShadows::default(),
                );
                ctx.push_opacity(0.6, Some(Rect::new(24.0, y + 4.0, 272.0, 24.0)));
                ctx.draw_rectangle(
                    Some(&accent),
                    None,
                    RoundedRect::from_radius_xy(Rect::new(28.0, y + 6.0, 140.0, 20.0), 4.0, 4.0),
                    &BoxShadows::default(),
                );
                ctx.draw_line(Some(&pen), Point::new(180.0, y + 6.0), Point::new(290.0, y + 24.0));
                ctx.pop_opacity();
                ctx.pop_clip();
            }
            let (mut scene, err) = ctx.finish();
            assert!(err.is_none());
            let (scene_id, generation) = (scene.scene_id(), scene.generation());
            let stream = scene.take_built_stream(Vec::new()).unwrap();
            (scene_id, generation, stream)
        };

        let (scene_id, generation, stream_single) = build_scene(false);
        let (scene_id_bands, generation_bands, stream_bands) = build_scene(true);

        let tex_single = GpuTexture::new_with_format(gpu.device(), width, height, WGPUTextureFormat_BGRA8Unorm);
        let tex_bands = GpuTexture::new_with_format(gpu.device(), width, height, WGPUTextureFormat_BGRA8Unorm);

        let (instance, raw_dev, raw_queue) = gpu.device().raw_handles();
        let w0 = ProGpuWorker::spawn(0, instance, raw_dev, raw_queue, TargetFormat::Bgra8).unwrap();
        w0.dispatch(WorkerJob {
            shared: Arc::new(SharedJob {
                stream: stream_single,
                scene_id,
                generation,
                images: Vec::new(),
                target_view: tex_single.view() as usize,
                width,
                height,
                preserve: false,
                frame_clear: Some(progpu_native_color { r: 18.0 / 255.0, g: 22.0 / 255.0, b: 28.0 / 255.0, a: 1.0 }),
            }),
            band: None,
            band_index: 0,
        });
        w0.wait().outcome.unwrap();

        let workers: Vec<ProGpuWorker> = (0..4)
            .map(|i| ProGpuWorker::spawn(i, instance, raw_dev, raw_queue, TargetFormat::Bgra8).unwrap())
            .collect();
        let shared_bands = Arc::new(SharedJob {
            stream: stream_bands,
            scene_id: scene_id_bands,
            generation: generation_bands,
            images: Vec::new(),
            target_view: tex_bands.view() as usize,
            width,
            height,
            preserve: true,
            frame_clear: None,
        });
        let splits = BandBalance::uniform_splits(height, 4);
        for (i, w) in workers.iter().enumerate() {
            w.dispatch(WorkerJob {
                shared: Arc::clone(&shared_bands),
                band: Some((splits[i], splits[i + 1])),
                band_index: i,
            });
        }
        for w in &workers {
            w.wait().outcome.unwrap();
        }

        let px_single = tex_single.read();
        let px_bands = tex_bands.read();
        assert_eq!(px_single.len(), px_bands.len());
        let mut max_diff = 0u8;
        let mut diff_pixels = 0usize;
        for (a, b) in px_single.as_chunks::<4>().0.iter().zip(px_bands.as_chunks::<4>().0.iter()) {
            let d = (0..4).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0);
            if d > 0 {
                diff_pixels += 1;
                max_diff = max_diff.max(d);
            }
        }
        assert!(
            max_diff <= 1,
            "multi-band render diverged from single-band: max_diff={max_diff}, diff_pixels={diff_pixels}"
        );
    }

    #[test]
    fn clip_region_disjoint_matches_exact_rects_without_double_blend() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let engine = gpu.engine(TargetFormat::Rgba8).unwrap();
        let width = 128u32;
        let height = 128u32;
        let texture = GpuTexture::new(gpu.device(), width, height);

        let region = crate::region::ProGpuRegion::default();
        use ferroui_base::platform::{IPlatformRenderInterfaceRegion, LtrbPixelRect};
        // Two overlapping rectangles covering [16..80, 16..80] U [48..112, 48..112].
        region.add_rect(LtrbPixelRect::new(16, 16, 80, 80));
        region.add_rect(LtrbPixelRect::new(48, 48, 112, 112));

        let scene = SceneBuilder::new();
        let mut ctx = ProGpuDrawingContext::with_gpu(scene, Some(gpu.clone()), None)
            .with_viewport(PixelSize::new(width as i32, height as i32))
            .with_band_clear();
        ctx.clear(Color::from_argb(255, 20, 20, 20));
        ctx.push_clip_region(&region);
        // Translucent green fill over the entire canvas: must blend ONCE in the overlap [48..80, 48..80]!
        let green = ImmutableSolidColorBrush::new(Color::from_argb(128, 0, 200, 0));
        ctx.draw_rectangle(
            Some(&green),
            None,
            RoundedRect::from_rect(Rect::new(0.0, 0.0, width as f64, height as f64)),
            &BoxShadows::default(),
        );
        ctx.pop_clip();
        let (scene, err) = ctx.finish();
        assert!(err.is_none());
        let mut rec = Recording {
            scene,
            error: None,
            images: Vec::new(),
            groups: None,
            frame_clear: None,
            has_effects: false,
            #[cfg(not(target_os = "emscripten"))]
            present_blit: None,
        };
        rec.render(&engine, texture.view(), width, height, false).unwrap();

        let px = texture.read();
        let sample = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * width + x) * 4) as usize;
            [px[i], px[i + 1], px[i + 2], px[i + 3]]
        };
        let outside = sample(8, 8);
        let rect_a_only = sample(30, 30);
        let overlap = sample(64, 64);
        let rect_b_only = sample(96, 96);
        assert_eq!(outside, [20, 20, 20, 255], "outside region must stay clear color");
        assert!(rect_a_only[1] > 90, "rect A must be filled: {rect_a_only:?}");
        assert_eq!(
            rect_a_only, overlap,
            "overlap must NOT double-blend: rect_a={rect_a_only:?}, overlap={overlap:?}"
        );
        assert_eq!(
            rect_a_only, rect_b_only,
            "rect B must match rect A: rect_a={rect_a_only:?}, rect_b={rect_b_only:?}"
        );
    }

    #[test]
    fn pipelined_layer_never_drops_staged_frame_across_early_return_and_not_ready() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let width = 160u32;
        let height = 160u32;
        let layer = ProGpuPipelinedLayer::new_with_mode(
            Some(gpu),
            PixelSize::new(width as i32, height as i32),
            Vector::new(96.0, 96.0),
            PipeliningMode::On,
        );
        // Frame 0: must not draw ahead before the backing texture has been rendered once.
        assert!(!layer.draws_ahead_of_target());
        {
            let mut ctx = layer.create_drawing_context();
            ctx.clear(Color::from_argb(255, 20, 20, 20));
            ctx.dispose();
        }
        layer.complete_pending_frame();
        assert!(layer.draws_ahead_of_target());
        assert!(!layer.has_pending_frame());

        // Frame 1: pipelined draw-ahead when `held_before == false`. `ServerCompositionTarget`
        // returns early without calling `blit_replacing`. Must still render into `texture`.
        let red = ImmutableSolidColorBrush::new(Color::from_argb(255, 220, 30, 30));
        {
            let mut ctx = layer.create_drawing_context();
            ctx.push_clip(Rect::new(0.0, 0.0, 160.0, 50.0));
            ctx.clear(Color::from_argb(0, 0, 0, 0));
            ctx.draw_rectangle(Some(&red), None, RoundedRect::from_rect(Rect::new(10.0, 10.0, 140.0, 30.0)), &BoxShadows::default());
            ctx.pop_clip();
            ctx.dispose();
        }
        assert!(layer.has_pending_frame());

        // Frame 2: next tick arrives (simulating `ServerCompositionTarget` draw-ahead) AND
        // simulates a `NotReady` tick that skips `blit_replacing`.
        let green = ImmutableSolidColorBrush::new(Color::from_argb(255, 30, 220, 30));
        {
            let mut ctx = layer.create_drawing_context();
            ctx.push_clip(Rect::new(0.0, 55.0, 160.0, 50.0));
            ctx.clear(Color::from_argb(0, 0, 0, 0));
            ctx.draw_rectangle(Some(&green), None, RoundedRect::from_rect(Rect::new(10.0, 65.0, 140.0, 30.0)), &BoxShadows::default());
            ctx.pop_clip();
            ctx.dispose();
        }

        // Frame 3: arrives even though Frame 2 was never blitted (`NotReady`). Must NOT drop Frame 2!
        let blue = ImmutableSolidColorBrush::new(Color::from_argb(255, 30, 80, 230));
        {
            let mut ctx = layer.create_drawing_context();
            ctx.push_clip(Rect::new(0.0, 110.0, 160.0, 50.0));
            ctx.clear(Color::from_argb(0, 0, 0, 0));
            ctx.draw_rectangle(Some(&blue), None, RoundedRect::from_rect(Rect::new(10.0, 120.0, 140.0, 30.0)), &BoxShadows::default());
            ctx.pop_clip();
            ctx.dispose();
        }

        layer.complete_pending_frame();
        assert!(!layer.is_corrupted());

        // BGRA8Unorm texture bytes: [B, G, R, A].
        let px = layer.inner.texture.as_ref().unwrap().read();
        let sample = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * width + x) * 4) as usize;
            [px[i + 2], px[i + 1], px[i], px[i + 3]] // R, G, B, A
        };
        let top = sample(80, 25);
        let mid = sample(80, 80);
        let bot = sample(80, 135);
        assert!(top[0] > 200 && top[1] < 50 && top[2] < 50, "Frame 1 (red) was dropped: {top:?}");
        assert!(mid[1] > 200 && mid[0] < 50 && mid[2] < 50, "Frame 2 (green) was dropped: {mid:?}");
        assert!(bot[2] > 200 && bot[0] < 50 && bot[1] < 100, "Frame 3 (blue) was dropped: {bot:?}");
    }

    #[test]
    fn pipelined_layer_multi_band_renders_full_viewport_clear_without_error() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let width = 320u32;
        let height = 320u32;
        let layer = ProGpuPipelinedLayer::new_with_mode(
            Some(gpu),
            PixelSize::new(width as i32, height as i32),
            Vector::new(96.0, 96.0),
            PipeliningMode::On,
        );
        // Prime direct Frame 0.
        {
            let mut ctx = layer.create_drawing_context();
            ctx.clear(Color::from_argb(255, 10, 10, 10));
            ctx.dispose();
        }
        layer.complete_pending_frame();

        // Frame 1: full-viewport clear + >256 KB stream so multi-band path activates.
        let fill = ImmutableSolidColorBrush::new(Color::from_argb(255, 40, 160, 220));
        {
            let mut ctx = layer.create_drawing_context();
            ctx.clear(Color::from_argb(255, 30, 40, 50));
            // Emit enough distinct rounded-rect commands with varied clips to exceed 256 KB.
            for i in 0..3200 {
                let y = ((i * 7) % 300) as f64;
                let x = ((i * 13) % 280) as f64;
                ctx.push_clip(Rect::new(x, y, 24.0, 12.0));
                ctx.draw_rectangle(
                    Some(&fill),
                    None,
                    RoundedRect::from_radius_xy(Rect::new(x, y, 24.0, 12.0), 3.0, 3.0),
                    &BoxShadows::default(),
                );
                ctx.pop_clip();
            }
            ctx.dispose();
        }
        layer.complete_pending_frame();
        assert!(!layer.is_corrupted(), "multi-band frame with full-viewport clear must not fail");
        let px = layer.inner.texture.as_ref().unwrap().read();
        // Bottom margin (y = 315) was never covered by rectangles, so it must hold the clear color [30, 40, 50, 255].
        let i = ((315 * width + 160) * 4) as usize;
        let rgba = [px[i + 2], px[i + 1], px[i], px[i + 3]];
        assert_eq!(rgba, [30, 40, 50, 255], "band clear color mismatch: {rgba:?}");
    }

    #[test]
    fn push_layer_respects_multi_rect_clip_region() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let engine = gpu.engine(TargetFormat::Rgba8).unwrap();
        let width = 128u32;
        let height = 128u32;
        let texture = GpuTexture::new(gpu.device(), width, height);

        let region = crate::region::ProGpuRegion::default();
        use ferroui_base::platform::{IPlatformRenderInterfaceRegion, LtrbPixelRect};
        region.add_rect(LtrbPixelRect::new(8, 8, 48, 120));
        region.add_rect(LtrbPixelRect::new(80, 8, 120, 120));

        let scene = SceneBuilder::new();
        let mut ctx = ProGpuDrawingContext::with_gpu(scene, Some(gpu.clone()), None)
            .with_viewport(PixelSize::new(width as i32, height as i32))
            .with_band_clear();
        ctx.clear(Color::from_argb(255, 25, 25, 25));
        ctx.push_clip_region(&region);
        ctx.push_layer(Rect::new(0.0, 0.0, width as f64, height as f64));
        let red = ImmutableSolidColorBrush::new(Color::from_argb(255, 220, 40, 40));
        ctx.draw_rectangle(
            Some(&red),
            None,
            RoundedRect::from_rect(Rect::new(0.0, 0.0, width as f64, height as f64)),
            &BoxShadows::default(),
        );
        ctx.pop_layer();
        ctx.pop_clip();
        let (scene, err) = ctx.finish();
        assert!(err.is_none());
        let mut rec = Recording {
            scene,
            error: None,
            images: Vec::new(),
            groups: None,
            frame_clear: None,
            has_effects: true,
            #[cfg(not(target_os = "emscripten"))]
            present_blit: None,
        };
        rec.render(&engine, texture.view(), width, height, false).unwrap();

        let px = texture.read();
        let sample = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * width + x) * 4) as usize;
            [px[i], px[i + 1], px[i + 2], px[i + 3]]
        };
        let left = sample(28, 64);
        let gap = sample(64, 64);
        let right = sample(100, 64);
        assert!(left[0] > 200 && left[1] < 60, "left dirty rect must be red: {left:?}");
        assert_eq!(gap, [25, 25, 25, 255], "gap between dirty rects must stay clear color: {gap:?}");
        assert!(right[0] > 200 && right[1] < 60, "right dirty rect must be red: {right:?}");
    }

    #[test]
    fn preserve_target_with_advanced_blend_keeps_pixels_outside_dirty_rect() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let engine = gpu.engine(TargetFormat::Rgba8).unwrap();
        let width = 128u32;
        let height = 128u32;
        let texture = GpuTexture::new(gpu.device(), width, height);

        // Frame 1: full opaque light-gray (#F3F3F3) fill across the entire target.
        let mut ctx1 = ProGpuDrawingContext::with_gpu(SceneBuilder::new(), Some(gpu.clone()), None)
            .with_viewport(PixelSize::new(width as i32, height as i32))
            .with_band_clear();
        ctx1.clear(Color::from_argb(255, 243, 243, 243));
        let (scene1, err1) = ctx1.finish();
        assert!(err1.is_none());
        let mut rec1 = Recording {
            scene: scene1,
            error: None,
            images: Vec::new(),
            groups: None,
            frame_clear: None,
            has_effects: false,
            #[cfg(not(target_os = "emscripten"))]
            present_blit: None,
        };
        rec1.render(&engine, texture.view(), width, height, false).unwrap();
        let px1 = texture.read();
        let idx20 = ((20 * width + 20) * 4) as usize;
        assert_eq!([px1[idx20], px1[idx20 + 1], px1[idx20 + 2], px1[idx20 + 3]], [243, 243, 243, 255]);

        // Frame 2: retained partial-dirty-rect redraw clipped to (64..128, 64..128) that contains
        // a non-SourceOver blend layer (e.g. ServerDropShadow SourceIn or masked clear Source).
        let mut ctx2 = ProGpuDrawingContext::with_gpu(rec1.scene, Some(gpu.clone()), None)
            .with_viewport(PixelSize::new(width as i32, height as i32));
        ctx2.push_clip(Rect::new(64.0, 64.0, 64.0, 64.0));
        ctx2.clear(Color::from_argb(0, 0, 0, 0));
        ctx2.draw_color(Color::from_argb(255, 40, 120, 240), ferroui_base::media::imaging::BitmapBlendingMode::Source);
        ctx2.pop_clip();
        let (scene2, err2) = ctx2.finish();
        assert!(err2.is_none());
        let mut rec2 = Recording {
            scene: scene2,
            error: None,
            images: Vec::new(),
            groups: None,
            frame_clear: None,
            has_effects: true,
            #[cfg(not(target_os = "emscripten"))]
            present_blit: None,
        };
        rec2.render(&engine, texture.view(), width, height, true).unwrap();

        let px = texture.read();
        let sample = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * width + x) * 4) as usize;
            [px[i], px[i + 1], px[i + 2], px[i + 3]]
        };
        let outside = sample(20, 20);
        let inside = sample(96, 96);
        assert_eq!(outside, [243, 243, 243, 255], "pixels outside dirty rect must be preserved: {outside:?}");
        assert_eq!(inside, [40, 120, 240, 255], "pixels inside dirty rect must be blue: {inside:?}");
    }

    #[test]
    fn preserve_target_with_destination_in_and_source_in_preserves_outside_dirty_rect() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let engine = gpu.engine(TargetFormat::Rgba8).unwrap();
        let width = 128u32;
        let height = 128u32;
        let texture = GpuTexture::new(gpu.device(), width, height);

        // Frame 1: full opaque background (#F3F3F3).
        let mut ctx1 = ProGpuDrawingContext::with_gpu(SceneBuilder::new(), Some(gpu.clone()), None)
            .with_viewport(PixelSize::new(width as i32, height as i32))
            .with_band_clear();
        ctx1.clear(Color::from_argb(255, 243, 243, 243));
        let (scene1, err1) = ctx1.finish();
        assert!(err1.is_none());
        let mut rec1 = Recording {
            scene: scene1,
            error: None,
            images: Vec::new(),
            groups: None,
            frame_clear: None,
            has_effects: false,
            #[cfg(not(target_os = "emscripten"))]
            present_blit: None,
        };
        rec1.render(&engine, texture.view(), width, height, false).unwrap();

        // Frame 2: retained partial dirty rect (104..120, 8..120) mimicking an expanded ScrollBar
        // track using DestinationIn / SourceIn compositing layers whose bounds exceed the clip rect.
        use ferroui_base::media::imaging::BitmapBlendingMode;
        use ferroui_base::platform::IDrawingContextImplWithLayerEffects;
        let mut ctx2 = ProGpuDrawingContext::with_gpu(rec1.scene, Some(gpu.clone()), None)
            .with_viewport(PixelSize::new(width as i32, height as i32));
        ctx2.push_clip(Rect::new(104.0, 8.0, 16.0, 112.0));
        ctx2.clear(Color::from_argb(0, 0, 0, 0));
        let track = ImmutableSolidColorBrush::new(Color::from_argb(255, 220, 220, 220));
        ctx2.draw_rectangle(Some(&track), None, RoundedRect::from_rect(Rect::new(104.0, 8.0, 16.0, 112.0)), &BoxShadows::default());
        // Oversized blend-layer bounds extending outside the active clip rect must stay clipped.
        ctx2.push_blend_layer(Rect::new(0.0, 0.0, width as f64, height as f64), BitmapBlendingMode::DestinationIn);
        let mask = ImmutableSolidColorBrush::new(Color::from_argb(255, 255, 255, 255));
        ctx2.draw_rectangle(Some(&mask), None, RoundedRect::from_rect(Rect::new(104.0, 8.0, 16.0, 112.0)), &BoxShadows::default());
        ctx2.pop_blend_layer();
        ctx2.push_blend_layer(Rect::new(0.0, 0.0, width as f64, height as f64), BitmapBlendingMode::SourceIn);
        let thumb = ImmutableSolidColorBrush::new(Color::from_argb(255, 110, 110, 110));
        ctx2.draw_rectangle(Some(&thumb), None, RoundedRect::from_rect(Rect::new(106.0, 20.0, 12.0, 40.0)), &BoxShadows::default());
        ctx2.pop_blend_layer();
        ctx2.pop_clip();
        let (scene2, err2) = ctx2.finish();
        assert!(err2.is_none());
        let mut rec2 = Recording {
            scene: scene2,
            error: None,
            images: Vec::new(),
            groups: None,
            frame_clear: None,
            has_effects: true,
            #[cfg(not(target_os = "emscripten"))]
            present_blit: None,
        };
        rec2.render(&engine, texture.view(), width, height, true).unwrap();

        let px = texture.read();
        let sample = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * width + x) * 4) as usize;
            [px[i], px[i + 1], px[i + 2], px[i + 3]]
        };
        assert_eq!(sample(20, 64), [243, 243, 243, 255], "untouched left area must remain #F3F3F3");
        assert_eq!(sample(64, 64), [243, 243, 243, 255], "untouched center area must remain #F3F3F3");
        assert_eq!(sample(112, 40), [110, 110, 110, 255], "scrollbar thumb inside dirty rect must be drawn");
    }

    #[test]
    fn copy_texture_cleared_zeroes_uncovered_pixels_on_size_mismatch() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let src = GpuTexture::new(gpu.device(), 64, 64);
        let dst = GpuTexture::new(gpu.device(), 96, 96);

        // Fill `src` with solid red and pre-fill `dst` with bright magenta (#EA33F7) to simulate
        // uninitialized swapchain drawable memory on a size mismatch.
        let src_pixels: Vec<u8> = [255u8, 0, 0, 255].into_iter().cycle().take(64 * 64 * 4).collect();
        let dst_poison: Vec<u8> = [234u8, 51, 247, 255].into_iter().cycle().take(96 * 96 * 4).collect();
        src.write(&src_pixels);
        dst.write(&dst_poison);

        gpu.device().copy_texture_cleared(src.raw(), dst.raw(), dst.view(), 64, 64);

        let px = dst.read();
        let sample = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * 96 + x) * 4) as usize;
            [px[i], px[i + 1], px[i + 2], px[i + 3]]
        };
        assert_eq!(sample(0, 0), [255, 0, 0, 255], "top-left copied pixel must match src");
        assert_eq!(sample(63, 63), [255, 0, 0, 255], "bottom-right of copied region must match src");
        assert_eq!(sample(64, 32), [0, 0, 0, 0], "right uncovered strip must be cleared, not magenta");
        assert_eq!(sample(32, 64), [0, 0, 0, 0], "bottom uncovered strip must be cleared, not magenta");
        assert_eq!(sample(95, 95), [0, 0, 0, 0], "bottom-right uncovered corner must be cleared");
    }

    #[test]
    fn bgra_layer_engine_is_cached_across_layer_recreations() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let layer1 = ProGpuPipelinedLayer::new_with_mode(
            Some(gpu.clone()),
            PixelSize::new(320, 240),
            Vector::new(96.0, 96.0),
            PipeliningMode::Off,
        );
        let layer2 = ProGpuPipelinedLayer::new_with_mode(
            Some(gpu.clone()),
            PixelSize::new(640, 480),
            Vector::new(96.0, 96.0),
            PipeliningMode::Off,
        );
        let e1 = layer1.inner.engine.as_ref().expect("layer1 engine");
        let e2 = layer2.inner.engine.as_ref().expect("layer2 engine");
        assert!(
            Rc::ptr_eq(e1, e2),
            "recreating ProGpuPipelinedLayer on resize must reuse the cached BGRA8 ProGpuEngine"
        );
    }
}
