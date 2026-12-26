//! Shared Android native SurfaceTexture output. No video/camera peer dependency.
#![cfg(target_os = "android")]
#![forbid(unsafe_code)]
use ferroui_android::interop::java::*;
use ferroui_android::HardwareBuffer;
use ferroui_base::{
    platform::{
        KnownPlatformGraphicsExternalImageHandleTypes,
        KnownPlatformGraphicsExternalSemaphoreHandleTypes,
    },
    reactive::Subscription,
    threading::{DispatcherPriority, DispatcherTimer},
};
use ferroui_media::{frames::*, *};
pub use ferroui_media_opengl::NativeGlFrameProducer;
#[cfg(feature = "controls")]
pub use ferroui_media_opengl::NativeGlTextureImporter;
use ferroui_media_opengl::ReadyGlFrame;
use ferroui_opengl::SharedGlTextureRetirementQueue;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    task::{Context, Poll, Waker},
    time::Duration,
};

/// External image handle type for zero-copy Android `AHardwareBuffer` imports (#1759, #2487).
pub const ANDROID_HARDWARE_BUFFER_HANDLE_TYPE: &str =
    KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER;

/// External semaphore handle type for Android kernel `sync_file` FD acquire/release (#1759, #2487).
pub const ANDROID_SYNC_FD_HANDLE_TYPE: &str =
    KnownPlatformGraphicsExternalSemaphoreHandleTypes::ANDROID_SYNC_FD;

/// Zero-copy Android `AHardwareBuffer` frame descriptor handed to Vulkan / Skia / Vello / ProGPU
/// external-object importers without CPU preview readback (#1759, #2487).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AndroidHardwareBufferFrameDescriptor {
    pub width: u32,
    pub height: u32,
    pub ahb_format: u32,
    pub external_format_resolve: bool,
    pub sync_fd: Option<i32>,
}

impl AndroidHardwareBufferFrameDescriptor {
    /// Returns the canonical FerroUI external image handle type (`"AndroidHardwareBuffer"`).
    pub const fn image_handle_type(&self) -> &'static str {
        ANDROID_HARDWARE_BUFFER_HANDLE_TYPE
    }

    /// Returns the canonical FerroUI external semaphore handle type (`"AndroidSyncFd"`).
    pub const fn semaphore_handle_type(&self) -> &'static str {
        ANDROID_SYNC_FD_HANDLE_TYPE
    }

    /// True iff this descriptor has valid non-zero dimensions and carries zero CPU readback.
    pub const fn is_valid_zero_copy(&self) -> bool {
        self.width > 0 && self.height > 0
    }
}

/// Independent producer used to verify sharing before attaching video/camera.
pub fn gpu_quadrants(
    producer: &NativeGlFrameProducer,
    identity: FrameIdentity,
    width: u32,
    height: u32,
) -> MediaFuture<Option<ReadyGlFrame>> {
    let class = JavaClass::find("org/ferroui/media/SurfaceFrames");
    let bytes = width as u64 * height as u64 * 4;
    let metadata = FrameMetadata {
        identity,
        width,
        height,
        visible: FrameRegion {
            x: 0,
            y: 0,
            width,
            height,
        },
        format: FrameFormat::Rgba8,
        color: FrameColor::Srgb,
        alpha: FrameAlpha::Opaque,
        rotation: FrameRotation::None,
        mirrored: false,
        top_left_origin: false,
        timestamp: Duration::ZERO,
        device: Some(producer.device()),
        device_generation: producer.device_generation(),
        planes: vec![FramePlane {
            offset: 0,
            stride: width as u64 * 4,
            length: bytes,
        }],
        retained_bytes: bytes,
    };
    producer.produce(metadata, move |_, output| {
        let error = call_static_object(
            &class,
            "quadrants",
            "(III)Ljava/lang/String;",
            &[
                JavaValue::Int(output as i32),
                JavaValue::Int(width as i32),
                JavaValue::Int(height as i32),
            ],
        )
        .map(|v| string_of(&v))
        .unwrap_or_else(|| "No independent producer result".into());
        if error.is_empty() {
            Ok(())
        } else {
            Err(native_error(error))
        }
    })
}

pub fn native_error(message: impl Into<String>) -> MediaError {
    MediaError::new(MediaErrorKind::NativeFailure, message)
}
/// Live native source objects, distinct from immutable output frame leases and
/// opaque codec/driver allocations. Destruction is counted after surface return.
pub fn live_surface_sources() -> u32 {
    call_static_int(
        &JavaClass::find("org/ferroui/media/SurfaceFrames"),
        "liveSources",
        "()I",
        &[],
    )
    .max(0) as u32
}
/// Poll native callbacks without busy-waiting or retaining canceled futures.
pub fn poll_native<T: 'static, E: 'static>(
    mut read: impl FnMut() -> Poll<Result<T, E>> + 'static,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<T, E>>>> {
    let mut timer: Option<Subscription> = None;
    Box::pin(std::future::poll_fn(move |cx| {
        timer.take();
        match read() {
            Poll::Ready(value) => Poll::Ready(value),
            Poll::Pending => {
                let waker = cx.waker().clone();
                timer = Some(DispatcherTimer::run_once(
                    move || waker.wake_by_ref(),
                    Duration::from_millis(16),
                    DispatcherPriority::NORMAL,
                ));
                Poll::Pending
            }
        }
    }))
}
pub fn text(object: &JavaObject, method: &str) -> String {
    call_object(object, method, "()Ljava/lang/String;", &[])
        .map(|s| string_of(&s))
        .unwrap_or_default()
}
struct SourceOwner {
    java: JavaObject,
    retirement: SharedGlTextureRetirementQueue,
    _wake: Arc<dyn Fn() + Send + Sync>,
}
impl Drop for SourceOwner {
    fn drop(&mut self) {
        let java = self.java.clone();
        self.retirement.defer_native(move |context| {
            call_boolean(
                &java,
                "release",
                "(Z)Z",
                &[JavaValue::Boolean(context.is_some())],
            )
        });
    }
}
/// One source acquisition shared by every 2D/3D consumer of its mailbox.
#[derive(Clone)]
pub struct AndroidSurfaceSource(Arc<SourceOwner>);
impl AndroidSurfaceSource {
    pub fn create(producer: &NativeGlFrameProducer) -> MediaFuture<Self> {
        // Cache application classes on the Android UI thread before JNI calls
        // from a native render thread (FindClass there has a system loader).
        let class = JavaClass::find("org/ferroui/media/SurfaceFrames");
        let wake = producer.retirement_wakeup();
        producer.invoke(move |context| {
            let java = new_object(&class, "()V", &[]).to_global();
            let error = text(&java, "error");
            if !error.is_empty() {
                return Err(native_error(error));
            }
            let retirement = context
                .shared_frame_retirement_queue()
                .ok_or_else(|| native_error("No native GL retirement"))?;
            let wake = retirement.register_wakeup(wake);
            Ok(Self(Arc::new(SourceOwner {
                java,
                retirement,
                _wake: wake,
            })))
        })
    }
    pub fn java(&self) -> JavaObject {
        self.0.java.clone()
    }
    pub fn surface(&self) -> Result<JavaObject, MediaError> {
        call_object(&self.0.java, "surface", "()Landroid/view/Surface;", &[])
            .map(|v| v.to_global())
            .ok_or_else(|| native_error("Surface source was released"))
    }
}
pub struct AndroidFrameStream {
    producer: NativeGlFrameProducer,
    source: RefCell<Option<AndroidSurfaceSource>>,
    identity: FrameIdentity,
    last_sequence: Arc<std::sync::atomic::AtomicU64>,
    job: RefCell<Option<MediaFuture<Option<ReadyGlFrame>>>>,
    pending: RefCell<Option<ReadyGlFrame>>,
    stopped: Cell<bool>,
    epoch: Arc<std::sync::atomic::AtomicU64>,
    job_epoch: Cell<u64>,
    frame_clock: Option<JavaObject>,
    capture_identity: bool,
    clock_nanoseconds: bool,
}
impl AndroidFrameStream {
    pub fn new(
        producer: NativeGlFrameProducer,
        source: AndroidSurfaceSource,
        id: u64,
        generation: u64,
    ) -> Self {
        Self {
            producer,
            source: RefCell::new(Some(source)),
            identity: FrameIdentity {
                source: id,
                generation,
                sequence: 0,
            },
            last_sequence: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            job: RefCell::new(None),
            pending: RefCell::new(None),
            stopped: Cell::new(false),
            epoch: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            job_epoch: Cell::new(0),
            frame_clock: None,
            capture_identity: false,
            clock_nanoseconds: false,
        }
    }
    /// A bounded native frame-clock mapper for playback. Camera streams keep
    /// their native capture timestamps and do not depend on a video crate.
    pub fn with_frame_clock(mut self, clock: JavaObject) -> Self {
        self.frame_clock = Some(clock);
        self
    }
    /// Camera streams share sensor-timestamp identity with their optional
    /// analysis stream; playback keeps monotonic acquisition sequence instead.
    pub fn with_capture_identity(mut self) -> Self {
        self.capture_identity = true;
        self
    }
    /// Camera2 capture-result metadata belongs to the acquired sensor timestamp,
    /// including across CameraX use-case rebinding. No guessed current size.
    pub fn with_capture_clock(mut self, clock: JavaObject) -> Self {
        self.frame_clock = Some(clock);
        self.clock_nanoseconds = true;
        self.capture_identity = true;
        self
    }
    // Keep the current conversion until its producer fence retires. Canceling
    // publication must not allow updateTexImage to reuse its input early.
    pub fn clear(&self) {
        self.epoch.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    }
    pub fn stop(&self) {
        self.stopped.set(true);
        self.clear();
        self.job.borrow_mut().take();
        self.pending.borrow_mut().take();
        self.source.borrow_mut().take();
    }
    pub fn has_pending_frame_work(&self) -> bool {
        !self.stopped.get()
            && (self.job.borrow().is_some()
                || self.pending.borrow().is_some()
                || self
                    .source
                    .borrow()
                    .as_ref()
                    .is_some_and(|source| call_boolean(&source.0.java, "pending", "()Z", &[])))
    }
    fn take_pending_frame(&self) -> Result<Option<FrameLease>, MediaError> {
        let ready = self
            .pending
            .borrow()
            .as_ref()
            .map(ReadyGlFrame::take_if_ready);
        if let Some(ready) = ready {
            let frame = ready?;
            if frame.is_none() {
                return Ok(None);
            }
            self.pending.replace(None);
            return Ok(
                if self.epoch.load(std::sync::atomic::Ordering::Acquire) == self.job_epoch.get() {
                    frame
                } else {
                    None
                },
            );
        }
        Ok(None)
    }

    fn poll_frame_job(&self) -> Result<(), MediaError> {
        let result = {
            let mut job = self.job.borrow_mut();
            job.as_mut()
                .map(|job| job.as_mut().poll(&mut Context::from_waker(Waker::noop())))
        };
        if let Some(Poll::Ready(result)) = result {
            self.job.borrow_mut().take();
            self.pending.replace(result?);
        }
        Ok(())
    }

    pub fn take_frame(&self, width: u32, height: u32) -> Result<Option<FrameLease>, MediaError> {
        self.take_oriented_frame(width, height, FrameRotation::None, false)
    }

    pub fn take_oriented_frame(
        &self,
        width: u32,
        height: u32,
        rotation: FrameRotation,
        mirrored: bool,
    ) -> Result<Option<FrameLease>, MediaError> {
        if width == 0 || height == 0 {
            return Ok(None);
        }
        self.take_frame_inner(Some((width, height, rotation, mirrored)))
    }

    /// Reads geometry from the native clock for the acquired frame. Live
    /// capture does not need to serialize session settings on each UI poll.
    pub fn take_clocked_frame(&self) -> Result<Option<FrameLease>, MediaError> {
        self.take_frame_inner(None)
    }

    fn take_frame_inner(
        &self,
        fallback: Option<(u32, u32, FrameRotation, bool)>,
    ) -> Result<Option<FrameLease>, MediaError> {
        if self.stopped.get() || (self.frame_clock.is_none() && fallback.is_none()) {
            return Ok(None);
        }
        self.poll_frame_job()?;
        let ready = self.take_pending_frame()?;
        if self.pending.borrow().is_some() || self.job.borrow().is_some() {
            return Ok(ready);
        }
        let Some(source) = self.source.borrow().clone() else {
            return Ok(ready);
        };
        if !call_boolean(&source.0.java, "pending", "()Z", &[]) {
            return Ok(ready);
        }
        let producer = self.producer.clone();
        let last = self.last_sequence.clone();
        let mut identity = self.identity;
        let frame_clock = self.frame_clock.clone();
        let capture_identity = self.capture_identity;
        let clock_nanoseconds = self.clock_nanoseconds;
        let requested_epoch = self.epoch.load(std::sync::atomic::Ordering::Acquire);
        self.job_epoch.set(requested_epoch);
        let epoch = self.epoch.clone();
        let device = producer.device();
        let device_generation = producer.device_generation();
        let counters = producer.budget().counters();
        let owner = source.clone();
        self.job.replace(Some(producer.produce_prepared_owned(owner, move || {
            // An obsolete queued job must not consume a newly sought paused
            // frame. There may never be another frame callback.
            if epoch.load(std::sync::atomic::Ordering::Acquire) != requested_epoch
                || !call_boolean(&source.0.java, "pending", "()Z", &[])
            {
                return Ok(None);
            }
            let error = text(&source.0.java, "acquire");
            if !error.is_empty() {
                return Err(if call_boolean(&source.0.java, "unsupported", "()Z", &[]) {
                    MediaError::new(MediaErrorKind::Unsupported, error)
                } else {
                    native_error(error)
                });
            }
            let sequence = call_long(&source.0.java, "sequence", "()J", &[]) as u64;
            let timestamp = call_long(&source.0.java, "timestamp", "()J", &[]).max(0) as u64;
            let swaps_axes = call_boolean(&source.0.java, "swapsAxes", "()Z", &[]);
            if sequence <= last.load(std::sync::atomic::Ordering::Acquire) {
                return Ok(None);
            }
            identity.sequence = if capture_identity {
                timestamp
            } else {
                sequence
            };
            let (timestamp, width, height, color, rotation, mirrored, visible) =
                if let Some(clock) = frame_clock {
                    let value = call_object(
                        &clock,
                        "frameInfo",
                        "(J)Ljava/lang/String;",
                        &[JavaValue::Long(timestamp as i64)],
                    )
                    .map(|v| string_of(&v))
                    .unwrap_or_default();
                    if value.is_empty() {
                        return Ok(None);
                    }
                    let values = value
                        .split(',')
                        .map(str::parse::<u64>)
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|_| native_error("Invalid native frame-clock metadata"))?;
                    if values.len() != if clock_nanoseconds { 6 } else { 10 }
                        || values[1] > u32::MAX as u64
                        || values[2] > u32::MAX as u64
                    {
                        return Err(native_error("Invalid native frame dimensions"));
                    }
                    (
                        values[0]
                            .checked_mul(if clock_nanoseconds { 1 } else { 1000 })
                            .ok_or_else(|| native_error("Native timestamp overflow"))?,
                        values[1] as u32,
                        values[2] as u32,
                        match values[3] {
                            1 => FrameColor::Srgb,
                            2 => FrameColor::Rec709Full,
                            _ => return Err(native_error("Unsupported native video color")),
                        },
                        {
                            match values[4] {
                                0 => FrameRotation::None,
                                90 => FrameRotation::Clockwise90,
                                180 => FrameRotation::Clockwise180,
                                270 => FrameRotation::Clockwise270,
                                _ => {
                                    return Err(native_error(
                                        "Unsupported native frame orientation",
                                    ))
                                }
                            }
                        },
                        {
                            match values[5] {
                                0 => false,
                                1 => true,
                                _ => return Err(native_error("Invalid native mirror flag")),
                            }
                        },
                        if clock_nanoseconds {
                            None
                        } else {
                            if values[6..].iter().any(|v| *v > u32::MAX as u64) {
                                return Err(native_error("Native crop overflow"));
                            }
                            Some(FrameRegion {
                                x: values[6] as u32,
                                y: values[7] as u32,
                                width: values[8] as u32,
                                height: values[9] as u32,
                            })
                        },
                    )
                } else if let Some((width, height, rotation, mirrored)) = fallback {
                    (
                        timestamp,
                        width,
                        height,
                        FrameColor::Srgb,
                        rotation,
                        mirrored,
                        None,
                    )
                } else {
                    return Ok(None);
                };
            // A seek can race acquisition. Leave an image latched but undrawn
            // so the next job can match it against the new playback clock,
            // even if there is no later frame callback while paused.
            if epoch.load(std::sync::atomic::Ordering::Acquire) != requested_epoch {
                return Ok(None);
            }
            // SurfaceTexture's native transform may already orient the image.
            // Preserve its aspect instead of rotating it again in composition.
            let (width, height) = if swaps_axes {
                (height, width)
            } else {
                (width, height)
            };
            let bytes = width as u64 * height as u64 * 4;
            let metadata = FrameMetadata {
                identity,
                width,
                height,
                visible: visible.unwrap_or(FrameRegion {
                    x: 0,
                    y: 0,
                    width,
                    height,
                }),
                format: FrameFormat::Rgba8,
                color,
                alpha: FrameAlpha::Opaque,
                rotation,
                mirrored,
                top_left_origin: false,
                timestamp: Duration::from_nanos(timestamp),
                device: Some(device),
                device_generation,
                planes: vec![FramePlane {
                    offset: 0,
                    stride: width as u64 * 4,
                    length: bytes,
                }],
                retained_bytes: bytes,
            };
            let normalize_color = call_boolean(&source.0.java, "colorConversion", "()Z", &[]);
            let draw = move |_: &Rc<dyn ferroui_opengl::IGlContext>, output| {
                counters.gpu_conversion(GpuTransferReason::PixelFormatConversion);
                if normalize_color {
                    counters.gpu_conversion(GpuTransferReason::ColorSpaceConversion);
                }
                let error = call_object(
                    &source.0.java,
                    "draw",
                    "(III)Ljava/lang/String;",
                    &[
                        JavaValue::Int(output as i32),
                        JavaValue::Int(width as i32),
                        JavaValue::Int(height as i32),
                    ],
                )
                .map(|v| string_of(&v))
                .unwrap_or_default();
                if error.is_empty() {
                    last.store(sequence, std::sync::atomic::Ordering::Release);
                    Ok(())
                } else {
                    Err(native_error(error))
                }
            };
            Ok(Some((metadata, draw)))
        })));
        self.poll_frame_job()?;
        if ready.is_some() {
            return Ok(ready);
        }
        self.take_pending_frame()
    }
}

/// Owned NDK `AHardwareBuffer` paired with its Java `HardwareBufferFrames.AcquiredFrame` slot.
///
/// Dropping releases the NDK reference first and then closes the Java `HardwareBuffer` + `Image`
/// so the `ImageReader` slot returns to its `BufferQueue` only after GPU reads retire.
pub struct AndroidHardwareBufferFrame {
    buffer: Option<HardwareBuffer>,
    acquired: JavaObject,
    handle: isize,
}

impl AndroidHardwareBufferFrame {
    /// Raw `AHardwareBuffer*` pointer as `isize` for `LeasedPlatformHandle`.
    pub fn handle(&self) -> isize {
        self.handle
    }
}

impl Drop for AndroidHardwareBufferFrame {
    fn drop(&mut self) {
        self.buffer.take();
        call_void(&self.acquired, "close", "()V", &[]);
    }
}

struct AhbSourceOwner {
    java: JavaObject,
}

impl Drop for AhbSourceOwner {
    fn drop(&mut self) {
        call_void(&self.java, "close", "()V", &[]);
    }
}

/// Zero-copy Android `ImageReader` + `HardwareBuffer` frame source (API 29+, #1754).
#[derive(Clone)]
pub struct AndroidHardwareBufferSource(Arc<AhbSourceOwner>);

impl AndroidHardwareBufferSource {
    const CLASS: &'static str = "org/ferroui/media/HardwareBufferFrames";

    /// Whether the device API level (29+) and NDK `AHardwareBuffer` functions are available.
    pub fn is_supported() -> bool {
        HardwareBuffer::is_supported()
            && JavaClass::try_find(Self::CLASS)
                .is_some_and(|class| call_static_boolean(&class, "isSupported", "()Z", &[]))
    }

    /// Count of live `HardwareBufferFrames` sources (for leak verification).
    pub fn live_sources() -> u32 {
        JavaClass::try_find(Self::CLASS)
            .map(|class| call_static_int(&class, "liveSources", "()I", &[]).max(0) as u32)
            .unwrap_or(0)
    }

    /// Count of currently leased `AcquiredFrame` slots (for leak verification).
    pub fn live_frames() -> u32 {
        JavaClass::try_find(Self::CLASS)
            .map(|class| call_static_int(&class, "liveFrames", "()I", &[]).max(0) as u32)
            .unwrap_or(0)
    }

    /// Creates a new `HardwareBufferFrames` source at `width x height` pixels.
    pub fn create(width: u32, height: u32) -> Result<Self, MediaError> {
        if !Self::is_supported() {
            return Err(MediaError::new(
                MediaErrorKind::Unsupported,
                "HardwareBuffer ImageReader requires Android API 29+ and NDK AHardwareBuffer",
            ));
        }
        let class = JavaClass::find(Self::CLASS);
        let java = new_object(
            &class,
            "(II)V",
            &[JavaValue::Int(width.max(1) as i32), JavaValue::Int(height.max(1) as i32)],
        )
        .to_global();
        Ok(Self(Arc::new(AhbSourceOwner { java })))
    }

    /// Current producer `android.view.Surface`.
    pub fn surface(&self) -> Result<JavaObject, MediaError> {
        call_object(&self.0.java, "surface", "()Landroid/view/Surface;", &[])
            .map(|v| v.to_global())
            .ok_or_else(|| native_error("HardwareBuffer surface source was closed"))
    }

    /// Resizes the backing `ImageReader`. Returns `Ok(Some(new_surface))` if the dimensions changed
    /// (the caller must rebind the producer to the new surface), or `Ok(None)` if unchanged.
    pub fn set_size(&self, width: u32, height: u32) -> Result<Option<JavaObject>, MediaError> {
        Ok(call_object(
            &self.0.java,
            "setSize",
            "(II)Landroid/view/Surface;",
            &[JavaValue::Int(width.max(1) as i32), JavaValue::Int(height.max(1) as i32)],
        )
        .map(|v| v.to_global()))
    }

    /// Whether a newly rendered image is waiting in the active `ImageReader`.
    pub fn pending(&self) -> bool {
        call_boolean(&self.0.java, "pending", "()Z", &[])
    }

    /// Closes this source and retires its `ImageReader` once in-flight frames drop.
    pub fn close(&self) {
        call_void(&self.0.java, "close", "()V", &[]);
    }

    /// Acquires the newest available GPU `HardwareBuffer` as a leased [`FrameLease`], carrying its
    /// exact acquired dimensions (`top_left_origin: true`, `FrameFormat::Rgba8`).
    pub fn acquire_latest(
        &self,
        budget: &FrameBudget,
        source_id: u64,
        generation: u64,
        device: Option<DeviceIdentity>,
        device_generation: u64,
    ) -> Result<Option<FrameLease>, MediaError> {
        let Some(acquired_local) = call_object(
            &self.0.java,
            "acquireLatest",
            "()Lorg/ferroui/media/HardwareBufferFrames$AcquiredFrame;",
            &[],
        ) else {
            return Ok(None);
        };
        let acquired = acquired_local.to_global();
        let hb_java = match call_object(&acquired, "hardwareBuffer", "()Landroid/hardware/HardwareBuffer;", &[]) {
            Some(v) => v.to_global(),
            None => {
                call_void(&acquired, "close", "()V", &[]);
                return Err(native_error("Acquired Image had no HardwareBuffer"));
            }
        };
        let Some(buffer) = HardwareBuffer::from_java(&hb_java) else {
            call_void(&acquired, "close", "()V", &[]);
            return Err(native_error("AHardwareBuffer_fromHardwareBuffer returned null"));
        };
        let handle = buffer.handle();
        let desc = buffer.describe();
        let width = call_int(&acquired, "width", "()I", &[]).max(0) as u32;
        let height = call_int(&acquired, "height", "()I", &[]).max(0) as u32;
        let width = if width > 0 { width } else { desc.width };
        let height = if height > 0 { height } else { desc.height };
        if width == 0 || height == 0 {
            drop(buffer);
            call_void(&acquired, "close", "()V", &[]);
            return Err(native_error("Acquired HardwareBuffer has zero dimensions"));
        }
        let sequence = call_long(&acquired, "sequence", "()J", &[]).max(0) as u64;
        let timestamp = call_long(&acquired, "timestamp", "()J", &[]).max(0) as u64;
        let stride_px = desc.stride.max(width);
        let stride = u64::from(stride_px) * 4;
        let bytes = stride * u64::from(height);
        let metadata = FrameMetadata {
            identity: FrameIdentity { source: source_id, generation, sequence },
            width,
            height,
            visible: FrameRegion { x: 0, y: 0, width, height },
            format: FrameFormat::Rgba8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Premultiplied,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: Duration::from_nanos(timestamp),
            device,
            device_generation,
            planes: vec![FramePlane { offset: 0, stride, length: bytes }],
            retained_bytes: bytes,
        };
        let owner = AndroidHardwareBufferFrame { buffer: Some(buffer), acquired, handle };
        budget
            .lease(metadata, owner)
            .map(Some)
            .map_err(|e| native_error(e.to_string()))
    }
}

/// Zero-copy [`ferroui_media_controls::TextureFrameImporter`] for `ANDROID_HARDWARE_BUFFER` frames.
#[cfg(feature = "controls")]
pub struct AndroidHardwareBufferImporter;

#[cfg(feature = "controls")]
impl ferroui_media_controls::TextureFrameImporter for AndroidHardwareBufferImporter {
    fn import(
        &self,
        interop: &dyn ferroui_base::rendering::composition::ICompositionGpuInterop,
        frame: &FrameLease,
    ) -> Result<ferroui_media_controls::ImportedTextureFrame, MediaError> {
        use ferroui_base::platform::{
            KnownPlatformGraphicsExternalImageHandleTypes, LeasedPlatformHandle,
            PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
        };
        let handle_type = KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER;
        if !interop.supported_image_handle_types().iter().any(|t| t == handle_type) {
            return Err(MediaError::new(
                MediaErrorKind::Unsupported,
                "Renderer does not support AndroidHardwareBuffer import",
            ));
        }
        let Some(ahb) = frame.resource::<AndroidHardwareBufferFrame>() else {
            return Err(MediaError::new(
                MediaErrorKind::Unsupported,
                "Frame does not carry an AndroidHardwareBufferFrame",
            ));
        };
        let m = frame.metadata();
        if m.device_generation != interop.shared_context_generation() {
            return Err(MediaError::new(
                MediaErrorKind::Unsupported,
                "Frame generation does not match renderer context generation",
            ));
        }
        let format = match m.format {
            FrameFormat::Rgba8 => PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
            FrameFormat::Bgra8 => PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
            _ => {
                return Err(MediaError::new(
                    MediaErrorKind::Unsupported,
                    "Unsupported AndroidHardwareBuffer pixel format",
                ));
            }
        };
        let image = interop.import_image(
            Rc::new(LeasedPlatformHandle::new(ahb.handle(), Some(handle_type), frame.clone())),
            PlatformGraphicsExternalImageProperties {
                width: m.width as i32,
                height: m.height as i32,
                format,
                top_left_origin: m.top_left_origin,
                memory_size: m.retained_bytes,
                ..Default::default()
            },
        );
        let producer_ready = GpuCompletion::new();
        producer_ready.complete();
        Ok(ferroui_media_controls::ImportedTextureFrame { image, producer_ready })
    }
}
