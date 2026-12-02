//! Adaptive async-worker pipelined layer for Metal window targets, matching Skia Graphite's
//! `PipelinedLayer` policy: light frames (`< 4 ms`) draw directly with zero added latency, while
//! sustained heavy frames overlap Rust scene recording on the render thread with ProGPU C++ scene
//! compilation, WebGPU encoding, and Metal GPU execution on a dedicated worker thread.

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
use std::ffi::{c_char, c_void, CStr};
use std::io;
use std::ptr;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const STREAM_GAP: Duration = Duration::from_millis(100);
const MIN_LATE_COST: Duration = Duration::from_millis(4);
const LATE_FRAMES: u32 = 4;
const LIGHT_FRAMES: u32 = 90;

const REGISTRATION_OUTLINES: usize = 4096;
const REGISTRATION_SEGMENTS: usize = 1 << 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PipeliningMode {
    Off,
    On,
    Adaptive,
}

fn pipelining_mode() -> PipeliningMode {
    static MODE: std::sync::OnceLock<PipeliningMode> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("FERROUI_PROGPU_PIPELINING").ok().as_deref().map(str::trim) {
        Some("off" | "0" | "false") => PipeliningMode::Off,
        Some("on" | "1" | "true") => PipeliningMode::On,
        _ => PipeliningMode::Adaptive,
    })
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

struct WorkerJob {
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

struct WorkerResult {
    outcome: Result<(), String>,
    recycled_stream: Vec<u8>,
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
    fn spawn(instance: usize, device: usize, queue: usize, format: TargetFormat) -> Option<Self> {
        let shared = Arc::new((
            Mutex::new(WorkerShared { job: None, result: None, shutdown: false }),
            Condvar::new(),
        ));
        let ready = Arc::new((Mutex::new(Option::<bool>::None), Condvar::new()));
        let worker_shared = shared.clone();
        let worker_ready = ready.clone();
        let handle = thread::Builder::new()
            .name("progpu-pipeline".into())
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
            TargetFormat::Rgba8 => PROGPU_NATIVE_TEXTURE_FORMAT_RGBA8_UNORM as u32,
            TargetFormat::Bgra8 => PROGPU_NATIVE_TEXTURE_FORMAT_BGRA8_UNORM as u32,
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

            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            guard.result = Some(WorkerResult { outcome, recycled_stream: job.stream, elapsed });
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

        let perf_started = crate::perf::enabled().then(Instant::now);
        let mut scene_metrics: progpu_native_scene_metrics = unsafe { std::mem::zeroed() };
        scene_metrics.struct_size = std::mem::size_of::<progpu_native_scene_metrics>() as u32;
        let status = unsafe {
            progpu_native_engine_update_scene(
                engine,
                job.stream.as_ptr() as *const c_void,
                job.stream.len(),
                &mut scene_metrics,
            )
        };
        if status != PROGPU_NATIVE_STATUS_SUCCESS {
            return Err(format!(
                "the pipelined engine refused the scene (status {status}): {}",
                Self::last_error(engine)
            ));
        }
        let perf_updated = perf_started.map(|_| Instant::now());

        bindings.clear();
        for img in &job.images {
            bindings.push(progpu_native_scene_external_image_binding {
                struct_size: std::mem::size_of::<progpu_native_scene_external_image_binding>() as u32,
                flags: PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_PRIMARY as u32,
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
        frame.scene_id = job.scene_id;
        frame.generation = job.generation;
        frame.width = job.width;
        frame.height = job.height;
        frame.dpi_scale = 1.0;
        frame.target_view = job.target_view;
        match job.frame_clear {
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
                if job.preserve {
                    frame.flags |= PROGPU_NATIVE_SCENE_FRAME_PRESERVE_TARGET as u32;
                }
            }
        }
        if crate::perf::stages() {
            frame.flags |= PROGPU_NATIVE_SCENE_FRAME_CAPTURE_CPU_STAGES as u32;
        }
        let mut frame_metrics: progpu_native_scene_frame_metrics = unsafe { std::mem::zeroed() };
        frame_metrics.struct_size = std::mem::size_of::<progpu_native_scene_frame_metrics>() as u32;
        let render_status = unsafe { progpu_native_engine_render_scene(engine, &frame, &mut frame_metrics) };
        if render_status != PROGPU_NATIVE_STATUS_SUCCESS {
            return Err(format!(
                "the pipelined engine did not render the scene (status {render_status}): {}",
                Self::last_error(engine)
            ));
        }
        if let (Some(started), Some(updated), Some(rendering)) = (perf_started, perf_updated, perf_rendering) {
            crate::perf::scene(job.stream.len(), updated - started, &scene_metrics, rendering.elapsed(), &frame_metrics);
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
    job: WorkerJob,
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
    /// Dedicated worker thread spawned lazily when pipelining activates.
    /// Dropped BEFORE `texture` and `gpu` so the GPU device outlives the worker.
    worker: RefCell<Option<ProGpuWorker>>,
    worker_busy: Cell<bool>,
    /// Sampled textures kept alive on the render thread while the worker runs a frame.
    in_flight_images: RefCell<Vec<SampledTexture>>,
    /// Frame recorded on the render thread waiting for the previous frame's blit before
    /// being dispatched to the worker thread.
    staged: RefCell<Option<StagedFrame>>,
    /// Direct-mode recording deferred until `blit_replacing` so the dirty-rect render pass and
    /// present copy encode into ONE single WebGPU command buffer (`set_present_copy`).
    staged_direct: RefCell<Option<(Recording, Instant)>>,
    has_rendered_once: Cell<bool>,
    size: PixelSize,
    dpi: Vector,
    failed: Cell<bool>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Ensure the worker finishes and exits before GPU textures and device drop.
        if self.worker_busy.get() {
            if let Some(worker) = self.worker.borrow().as_ref() {
                let _ = worker.wait();
            }
            self.worker_busy.set(false);
        }
        self.staged.borrow_mut().take();
        self.staged_direct.borrow_mut().take();
        self.in_flight_images.borrow_mut().clear();
        self.worker.borrow_mut().take();
    }
}

impl Inner {
    fn finish_worker(&self) -> Option<Duration> {
        if !self.worker_busy.get() {
            return None;
        }
        let result = self.worker.borrow().as_ref().map(|worker| worker.wait());
        self.worker_busy.set(false);
        self.in_flight_images.borrow_mut().clear();
        if let Some(res) = result {
            *self.recycled_stream.borrow_mut() = res.recycled_stream;
            match res.outcome {
                Ok(()) => {
                    if let Some(tex) = &self.texture {
                        tex.changed();
                    }
                }
                Err(error) => {
                    self.failed.set(true);
                    notes::failure(&format!("a pipelined layer frame failed: {error}"));
                }
            }
            return Some(res.elapsed);
        }
        None
    }

    fn ensure_worker(&self) -> bool {
        if self.worker.borrow().is_some() {
            return true;
        }
        let Some(gpu) = &self.gpu else { return false };
        let (instance, device, queue) = gpu.device().raw_handles();
        if let Some(worker) = ProGpuWorker::spawn(instance, device, queue, TargetFormat::Bgra8) {
            *self.worker.borrow_mut() = Some(worker);
            true
        } else {
            false
        }
    }

    fn dispatch_staged(&self) {
        let Some(staged) = self.staged.borrow_mut().take() else { return };
        if !self.ensure_worker() {
            self.failed.set(true);
            return;
        }
        *self.in_flight_images.borrow_mut() = staged.images;
        if let Some(worker) = self.worker.borrow().as_ref() {
            worker.dispatch(staged.job);
            self.worker_busy.set(true);
        }
    }

    fn execute_staged_direct(&self, present_dst: Option<WGPUTexture>) {
        let Some((mut recording, started)) = self.staged_direct.borrow_mut().take() else {
            return;
        };
        if let (Some(engine), Some(texture)) = (&self.engine, &self.texture) {
            if let Some(dst) = present_dst {
                engine.set_present_copy(texture.raw(), dst);
            }
            match recording.render(engine, texture.view(), texture.width(), texture.height(), true) {
                Ok(()) => {
                    texture.changed();
                    self.has_rendered_once.set(true);
                }
                Err(error) => {
                    self.failed.set(true);
                    notes::failure(&format!("a layer was not drawn: {error}"));
                }
            }
            self.last_frame_cost.set(Some(started.elapsed()));
        }
        *self.scene.borrow_mut() = Some(recording.scene);
    }
}

/// A `BGRA8Unorm` window backing layer for `MetalRenderTarget` that runs directly on light frames
/// and pipelines scene compilation + WebGPU encoding + GPU execution on a worker thread for
/// sustained heavy frames.
pub(crate) struct ProGpuPipelinedLayer {
    inner: Rc<Inner>,
}

impl ProGpuPipelinedLayer {
    pub(crate) fn new(gpu: Option<Rc<Gpu>>, size: PixelSize, dpi: Vector) -> Self {
        let engine = gpu.as_ref().and_then(|g| g.engine(TargetFormat::Bgra8));
        let texture = gpu.as_ref().filter(|_| engine.is_some()).map(|g| {
            GpuTexture::new_with_format(
                g.device(),
                size.width.max(1) as u32,
                size.height.max(1) as u32,
                WGPUTextureFormat_BGRA8Unorm,
            )
        });
        Self {
            inner: Rc::new(Inner {
                gpu,
                engine,
                texture,
                scene: RefCell::new(None),
                recycled_stream: RefCell::new(Vec::new()),
                policy: RefCell::new(PipelinePolicy::new(pipelining_mode())),
                last_frame_cost: Cell::new(None),
                worker: RefCell::new(None),
                worker_busy: Cell::new(false),
                in_flight_images: RefCell::new(Vec::new()),
                staged: RefCell::new(None),
                staged_direct: RefCell::new(None),
                has_rendered_once: Cell::new(false),
                size,
                dpi,
                failed: Cell::new(false),
            }),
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
        encode(&texture.read(), width, height, width as usize * 4, PixelFormat::BGRA8888, AlphaFormat::Premul, stream, options)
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
            let inner = self.inner.clone();
            progpu_ctx.set_present_blit(PresentBlit::RenderAndCopy(Box::new(move |drawable| {
                inner.execute_staged_direct(Some(drawable));
            })));
            return true;
        }
        // Ensure the frame currently being rendered into `texture` (if any) has finished
        // submitting to the shared Metal command queue before we enqueue the blit.
        let _ = self.inner.finish_worker();
        let inner = self.inner.clone();
        progpu_ctx.set_present_blit(PresentBlit::Copy(texture, Box::new(move || inner.dispatch_staged())));
        true
    }

    fn is_corrupted(&self) -> bool {
        self.inner.failed.get()
    }

    fn has_pending_frame(&self) -> bool {
        self.inner.staged.borrow().is_some() || self.inner.worker_busy.get()
    }

    fn draws_ahead_of_target(&self) -> bool {
        self.inner.texture.is_some() && self.inner.policy.borrow().is_pipelined()
    }

    fn complete_pending_frame(&self) {
        self.inner.execute_staged_direct(None);
        if self.inner.staged.borrow().is_some() {
            let _ = self.inner.finish_worker();
            self.inner.dispatch_staged();
        }
        let _ = self.inner.finish_worker();
    }

    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
        let started = Instant::now();
        let policy_wants = self.inner.policy.borrow_mut().frame_begins(started, self.inner.last_frame_cost.get());
        // Always draw the very first frame directly so `texture` holds valid pixels before the
        // first pipelined tick blits it while holding the next frame back.
        let pipelined = self.inner.has_rendered_once.get() && policy_wants && self.inner.ensure_worker();
        if !pipelined {
            // Make sure any previously pipelined work finishes before direct rendering touches `texture`.
            self.complete_pending_frame();
        }
        let scene = self.inner.scene.borrow_mut().take().unwrap_or_default();
        let inner = self.inner.clone();
        Box::new(
            ProGpuDrawingContext::with_gpu(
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
                            let recycle = inner.recycled_stream.borrow_mut().split_off(0);
                            match recording.scene.take_built_stream(recycle) {
                                Ok(stream) => {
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
                                    let job = WorkerJob {
                                        stream,
                                        scene_id,
                                        generation,
                                        images: raw_images,
                                        target_view: texture.view() as usize,
                                        width: texture.width(),
                                        height: texture.height(),
                                        preserve: true,
                                        frame_clear: recording.frame_clear,
                                    };
                                    // Wait for the previous in-flight frame to finish submitting so `texture`
                                    // is ready for `blit_replacing`; the new frame stays staged and will be
                                    // dispatched to the worker thread immediately after `blit_replacing`
                                    // presents the previous frame.
                                    let worker_elapsed = inner.finish_worker().unwrap_or_default();
                                    inner.last_frame_cost.set(Some(record_elapsed + worker_elapsed));
                                    *inner.staged.borrow_mut() = Some(StagedFrame { job, images: recording.images });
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
            .with_viewport(self.inner.size),
        )
    }

    fn create_shared_snapshot(&self) -> Arc<SharedBitmapImpl> {
        self.complete_pending_frame();
        let size = self.inner.size;
        let bitmap = ProGpuBitmap::new(size, self.inner.dpi, PixelFormat::BGRA8888, AlphaFormat::Premul);
        if let Some(texture) = &self.inner.texture {
            if texture.width() == size.width as u32 && texture.height() == size.height as u32 {
                bitmap.set_pixels(&texture.read());
            }
        }
        Arc::new(bitmap)
    }
}
