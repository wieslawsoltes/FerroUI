//! CameraX / AHardwareBuffer preview, consent, still capture and silent video recording.
//!
//! Automatically selects [`AndroidHardwareBufferSource`] (`"AndroidHardwareBuffer"`, API 29+)
//! when the active compositor advertises `ANDROID_HARDWARE_BUFFER` (e.g. ProGPU / Vulkan), and
//! falls back transparently to [`NativeGlFrameProducer`] (OpenGL ES `SurfaceTexture`) otherwise.
//! Preserves zero CPU preview readback on both routes.
#![cfg(target_os = "android")]
#![forbid(unsafe_code)]

use ferroui_android::{interop::java::*, FerroActivity, FerroAndroidApplication};
use ferroui_media::{frames::*, MediaError};
#[cfg(feature = "controls")]
pub use ferroui_media_android::{AndroidHardwareBufferImporter, NativeGlTextureImporter};
pub use ferroui_media_android::{
    AndroidHardwareBufferFrame, AndroidHardwareBufferFrameDescriptor, AndroidHardwareBufferSource,
    ANDROID_HARDWARE_BUFFER_HANDLE_TYPE, ANDROID_SYNC_FD_HANDLE_TYPE,
};
use ferroui_media_android::{
    poll_native, text, AndroidFrameStream, AndroidSurfaceSource, NativeGlFrameProducer,
};
use ferroui_media_camera::*;
use std::{cell::Cell, rc::Rc, task::Poll, time::Duration};

const DEFAULT_AHB_CAMERA_WIDTH: u32 = 1280;
const DEFAULT_AHB_CAMERA_HEIGHT: u32 = 720;
const DEFAULT_AHB_CAMERA_FPS: f64 = 30.0;

fn error(kind: CameraErrorKind, message: impl Into<String>) -> CameraError {
    CameraError::new(kind, message)
}
fn native(error: MediaError) -> CameraError {
    CameraError::new(
        match error.kind {
            ferroui_media::MediaErrorKind::Unsupported => CameraErrorKind::Unsupported,
            ferroui_media::MediaErrorKind::Cancelled => CameraErrorKind::Cancelled,
            ferroui_media::MediaErrorKind::DeviceLost => CameraErrorKind::DeviceLost,
            _ => CameraErrorKind::NativeFailure,
        },
        error.to_string(),
    )
}
fn class() -> JavaClass {
    JavaClass::find("org/ferroui/media/camera/CameraController")
}
fn json(text: &str) -> Result<serde_json::Value, CameraError> {
    serde_json::from_str(text).map_err(|e| error(CameraErrorKind::NativeFailure, e.to_string()))
}
fn facing(value: u64) -> CameraFacing {
    match value {
        1 => CameraFacing::Front,
        2 => CameraFacing::Rear,
        3 => CameraFacing::External,
        _ => CameraFacing::Unknown,
    }
}
fn dimensions(value: &serde_json::Value) -> CameraFormat {
    CameraFormat {
        width: value["width"].as_u64().unwrap_or(0) as u32,
        height: value["height"].as_u64().unwrap_or(0) as u32,
        frames_per_second: value["fps"].as_f64().unwrap_or(0.),
    }
}

/// Optional native camera-to-surface binder hook for zero-copy `AHardwareBuffer` sessions.
pub type AndroidAhbCameraBinder = Rc<
    dyn Fn(&JavaObject, &CameraStartOptions, &AndroidHardwareBufferSource) -> Result<CameraSettings, CameraError>,
>;

/// Zero-copy `AHardwareBuffer` (`ImageReader` + `HardwareBuffer`, API 29+) camera producer for
/// compositors advertising [`ANDROID_HARDWARE_BUFFER_HANDLE_TYPE`] (ProGPU / Vulkan).
#[derive(Clone)]
pub struct AndroidHardwareBufferCameraProducer {
    budget: FrameBudget,
    device: Option<DeviceIdentity>,
    device_generation: u64,
    binder: Option<AndroidAhbCameraBinder>,
}

impl AndroidHardwareBufferCameraProducer {
    /// Creates an AHB camera producer if Android API 29+ `HardwareBuffer` support is present.
    pub fn new(
        budget: FrameBudget,
        device: Option<DeviceIdentity>,
        device_generation: u64,
    ) -> Result<Self, CameraError> {
        if !AndroidHardwareBufferSource::is_supported() {
            return Err(error(
                CameraErrorKind::Unsupported,
                "Android AHardwareBuffer camera requires Android API 29+ and NDK AHardwareBuffer",
            ));
        }
        Ok(Self {
            budget,
            device,
            device_generation,
            binder: None,
        })
    }

    /// Creates an AHB camera producer when the compositor advertises `ANDROID_HARDWARE_BUFFER`.
    pub fn from_supported_handles(
        supported_image_handle_types: &[String],
        budget: FrameBudget,
        device: Option<DeviceIdentity>,
        device_generation: u64,
    ) -> Result<Self, CameraError> {
        if !supported_image_handle_types
            .iter()
            .any(|handle_type| handle_type == ANDROID_HARDWARE_BUFFER_HANDLE_TYPE)
        {
            return Err(error(
                CameraErrorKind::Unsupported,
                "Compositor does not advertise AndroidHardwareBuffer import",
            ));
        }
        Self::new(budget, device, device_generation)
    }

    /// Attaches a custom native Camera2/CameraX surface binder for this AHB producer.
    pub fn with_binder(mut self, binder: AndroidAhbCameraBinder) -> Self {
        self.binder = Some(binder);
        self
    }

    /// Creates an AHB camera producer bound to `binder` when the compositor advertises
    /// [`ANDROID_HARDWARE_BUFFER_HANDLE_TYPE`].
    pub fn from_supported_handles_with_binder(
        supported_image_handle_types: &[String],
        budget: FrameBudget,
        device: Option<DeviceIdentity>,
        device_generation: u64,
        binder: AndroidAhbCameraBinder,
    ) -> Result<Self, CameraError> {
        Self::from_supported_handles(
            supported_image_handle_types,
            budget,
            device,
            device_generation,
        )
        .map(|producer| producer.with_binder(binder))
    }

    /// Returns `true` when a native Camera2/CameraX surface binder is attached.
    pub fn has_binder(&self) -> bool {
        self.binder.is_some()
    }

    /// Clones this producer with a replacement [`FrameBudget`].
    pub fn with_budget(&self, budget: FrameBudget) -> Self {
        Self {
            budget,
            ..self.clone()
        }
    }

    /// Bounded frame lease budget for acquired `AHardwareBuffer` slots.
    pub fn budget(&self) -> FrameBudget {
        self.budget.clone()
    }

    /// Target GPU device identity stamped on leased frames.
    pub fn device(&self) -> Option<DeviceIdentity> {
        self.device.clone()
    }

    /// Compositor context generation stamped on leased frames.
    pub const fn device_generation(&self) -> u64 {
        self.device_generation
    }
}

/// GPU frame transport for [`AndroidCameraProvider`]: zero-copy [`AndroidHardwareBufferSource`]
/// (ProGPU / Vulkan) or OpenGL ES [`NativeGlFrameProducer`] fallback.
#[derive(Clone)]
pub enum AndroidCameraFrameSource {
    /// Zero-copy `AHardwareBuffer` frames (preferred when compositor advertises `ANDROID_HARDWARE_BUFFER`).
    HardwareBuffer(AndroidHardwareBufferCameraProducer),
    /// Shared OpenGL ES `SurfaceTexture` frames.
    Gl(NativeGlFrameProducer),
}

impl From<NativeGlFrameProducer> for AndroidCameraFrameSource {
    fn from(producer: NativeGlFrameProducer) -> Self {
        Self::Gl(producer)
    }
}

impl From<AndroidHardwareBufferCameraProducer> for AndroidCameraFrameSource {
    fn from(producer: AndroidHardwareBufferCameraProducer) -> Self {
        Self::HardwareBuffer(producer)
    }
}

impl AndroidCameraFrameSource {
    /// Returns `true` when the compositor advertises `ANDROID_HARDWARE_BUFFER` and the Android
    /// runtime supports API 29+ `HardwareBuffer` `ImageReader` frames.
    pub fn prefers_hardware_buffer(supported_image_handle_types: &[String]) -> bool {
        AndroidHardwareBufferSource::is_supported()
            && supported_image_handle_types
                .iter()
                .any(|handle_type| handle_type == ANDROID_HARDWARE_BUFFER_HANDLE_TYPE)
    }

    /// Automatically selects zero-copy `AHardwareBuffer` when the compositor advertises
    /// [`ANDROID_HARDWARE_BUFFER_HANDLE_TYPE`] AND a Camera2/CameraX `binder` is supplied,
    /// otherwise falls back to `gl_fallback`.
    pub fn select_with_binder(
        supported_image_handle_types: &[String],
        budget: FrameBudget,
        device: Option<DeviceIdentity>,
        device_generation: u64,
        binder: Option<AndroidAhbCameraBinder>,
        gl_fallback: Option<NativeGlFrameProducer>,
    ) -> Result<Self, CameraError> {
        if let Some(binder) = binder {
            if let Ok(ahb) = AndroidHardwareBufferCameraProducer::from_supported_handles_with_binder(
                supported_image_handle_types,
                budget,
                device,
                device_generation,
                binder,
            ) {
                return Ok(Self::HardwareBuffer(ahb));
            }
        }
        gl_fallback.map(Self::Gl).ok_or_else(|| {
            error(
                CameraErrorKind::Unsupported,
                "Camera preview requires a bound AndroidHardwareBuffer binder or an admitted OpenGL ES context",
            )
        })
    }

    /// Selects an admitted camera frame source; prefers `gl_fallback` when no explicit AHB
    /// Camera2/CameraX binder was supplied (use [`Self::select_with_binder`] for AHB).
    pub fn select(
        supported_image_handle_types: &[String],
        budget: FrameBudget,
        device: Option<DeviceIdentity>,
        device_generation: u64,
        gl_fallback: Option<NativeGlFrameProducer>,
    ) -> Result<Self, CameraError> {
        Self::select_with_binder(
            supported_image_handle_types,
            budget,
            device,
            device_generation,
            None,
            gl_fallback,
        )
    }

    /// Whether this source uses the zero-copy `AHardwareBuffer` path.
    pub const fn is_hardware_buffer(&self) -> bool {
        matches!(self, Self::HardwareBuffer(_))
    }

    /// Returns a cloned source using `budget`.
    pub fn with_budget(&self, budget: FrameBudget) -> Self {
        match self {
            Self::HardwareBuffer(ahb) => Self::HardwareBuffer(ahb.with_budget(budget)),
            Self::Gl(gl) => Self::Gl(gl.with_budget(budget)),
        }
    }
}

/// Discovery can be used without graphics; starting requires an admitted active
/// compositor context (`AndroidHardwareBuffer` or OpenGL ES). No CPU preview fallback is declared.
///
/// The default type parameter `S = AndroidCameraFrameSource` preserves full source compatibility
/// with existing `AndroidCameraProvider { frames: Some(gl_producer), untagged_sdr_color }` literals
/// while enabling automatic `AndroidHardwareBufferSource` selection.
pub struct AndroidCameraProvider<S = AndroidCameraFrameSource> {
    pub frames: Option<S>,
    /// Explicit source contract for untagged SDR buffers only. Native color
    /// tags take priority. None rejects missing metadata rather than guessing.
    pub untagged_sdr_color: Option<FrameColor>,
}

impl AndroidCameraProvider<AndroidCameraFrameSource> {
    /// Creates a provider using automatic `AndroidHardwareBuffer` selection when the compositor
    /// advertises [`ANDROID_HARDWARE_BUFFER_HANDLE_TYPE`] and a Camera2/CameraX `binder` is
    /// provided, falling back to `gl_fallback`.
    pub fn from_supported_handles_with_binder(
        supported_image_handle_types: &[String],
        budget: FrameBudget,
        device: Option<DeviceIdentity>,
        device_generation: u64,
        binder: Option<AndroidAhbCameraBinder>,
        gl_fallback: Option<NativeGlFrameProducer>,
        untagged_sdr_color: Option<FrameColor>,
    ) -> Self {
        let frames = AndroidCameraFrameSource::select_with_binder(
            supported_image_handle_types,
            budget,
            device,
            device_generation,
            binder,
            gl_fallback,
        )
        .ok();
        Self {
            frames,
            untagged_sdr_color,
        }
    }

    /// Creates a provider from supported handles and optional GL fallback (without a custom
    /// AHB binder, uses `gl_fallback` rather than creating an unbound dead `ImageReader`).
    pub fn from_supported_handles(
        supported_image_handle_types: &[String],
        budget: FrameBudget,
        device: Option<DeviceIdentity>,
        device_generation: u64,
        gl_fallback: Option<NativeGlFrameProducer>,
        untagged_sdr_color: Option<FrameColor>,
    ) -> Self {
        Self::from_supported_handles_with_binder(
            supported_image_handle_types,
            budget,
            device,
            device_generation,
            None,
            gl_fallback,
            untagged_sdr_color,
        )
    }
}

/// Narrow native analysis extension for GL CameraX sessions. A clone keeps its bridge object alive,
/// while stopping/dropping the originating CameraSession still closes capture.
#[derive(Clone)]
pub struct AndroidCameraContext {
    java: JavaObject,
    source: u64,
    generation: u64,
    counters: FrameTransferCounters,
    untagged_sdr_color: Option<FrameColor>,
}
impl AndroidCameraContext {
    pub fn java(&self) -> JavaObject {
        self.java.clone()
    }
    pub fn source(&self) -> u64 {
        self.source
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn declared_untagged_color(&self) -> Option<FrameColor> {
        self.untagged_sdr_color
    }
    pub fn counters(&self) -> FrameTransferCounters {
        self.counters.clone()
    }
}

/// Narrow native extension exposed by zero-copy `AHardwareBuffer` camera sessions, giving Camera2 /
/// NDK producers direct access to the `android.view.Surface` and [`AndroidHardwareBufferSource`].
#[derive(Clone)]
pub struct AndroidAhbCameraContext {
    ahb: AndroidHardwareBufferSource,
    source: u64,
    generation: u64,
    counters: FrameTransferCounters,
    untagged_sdr_color: Option<FrameColor>,
}

impl AndroidAhbCameraContext {
    /// Underlying zero-copy `ImageReader` + `HardwareBuffer` source.
    pub fn hardware_buffer_source(&self) -> &AndroidHardwareBufferSource {
        &self.ahb
    }

    /// Producer `android.view.Surface` backed by `AHardwareBuffer`.
    pub fn surface(&self) -> Result<JavaObject, CameraError> {
        self.ahb.surface().map_err(native)
    }

    pub fn source(&self) -> u64 {
        self.source
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn declared_untagged_color(&self) -> Option<FrameColor> {
        self.untagged_sdr_color
    }

    pub fn counters(&self) -> FrameTransferCounters {
        self.counters.clone()
    }
}

fn discover_devices_sync() -> Result<Vec<CameraDevice>, CameraError> {
    let result = call_static_object(
        &class(),
        "devices",
        "(Landroid/content/Context;)Ljava/lang/String;",
        &[JavaValue::Object(Some(&FerroAndroidApplication::context()))],
    )
    .map(|v| string_of(&v))
    .ok_or_else(|| error(CameraErrorKind::NativeFailure, "No discovery result"))?;
    let value = json(&result)?;
    let values = value
        .as_array()
        .ok_or_else(|| error(CameraErrorKind::NativeFailure, "Camera discovery failed"))?;
    Ok(values
        .iter()
        .map(|v| CameraDevice {
            id: v["id"].as_str().unwrap_or_default().into(),
            label: None,
            facing: facing(v["facing"].as_u64().unwrap_or(0)),
            formats: v["formats"]
                .as_array()
                .map(|v| v.iter().map(dimensions).collect())
                .unwrap_or_default(),
        })
        .collect())
}

impl<S> CameraProvider for AndroidCameraProvider<S>
where
    S: Clone + Into<AndroidCameraFrameSource> + 'static,
{
    fn devices(&self) -> CameraFuture<Vec<CameraDevice>> {
        let discovered = discover_devices_sync();
        Box::pin(async move { discovered })
    }
    fn permission(&self) -> CameraPermission {
        match call_static_int(
            &class(),
            "permission",
            "(Landroid/content/Context;)I",
            &[JavaValue::Object(Some(&FerroAndroidApplication::context()))],
        ) {
            1 => CameraPermission::Granted,
            2 => CameraPermission::Denied,
            _ => CameraPermission::NotDetermined,
        }
    }
    fn start(
        &self,
        options: CameraStartOptions,
        id: u64,
        generation: u64,
        budget: FrameBudget,
    ) -> CameraFuture<Rc<dyn NativeCameraSession>> {
        let Some(frame_source) = self
            .frames
            .as_ref()
            .map(|v| v.clone().into().with_budget(budget.clone()))
        else {
            return Box::pin(async {
                Err(error(
                    CameraErrorKind::Unsupported,
                    "Camera preview needs an admitted AHardwareBuffer or GL context",
                ))
            });
        };
        let Some(activity) =
            FerroActivity::current_main_activity().map(|v| v.java_object().clone())
        else {
            return Box::pin(async {
                Err(error(
                    CameraErrorKind::Disconnected,
                    "No active Android activity",
                ))
            });
        };
        let untagged_sdr_color = self.untagged_sdr_color;
        let color_profile = match untagged_sdr_color {
            None => 0,
            Some(FrameColor::Srgb) => 1,
            Some(FrameColor::Rec709Full) => 2,
            _ => {
                return Box::pin(async {
                    Err(error(
                        CameraErrorKind::Unsupported,
                        "Unsupported declared camera color profile",
                    ))
                })
            }
        };
        let selection = options.selection.clone();
        if selection.exact && selection.format.is_some() {
            return Box::pin(async {
                Err(error(
                    CameraErrorKind::Unsupported,
                    "Exact FPS/size negotiation is not admitted on this CameraX profile",
                ))
            });
        }

        match frame_source {
            AndroidCameraFrameSource::Gl(frames) => {
                let class = class();
                Box::pin(async move {
                    let source = AndroidSurfaceSource::create(&frames)
                        .await
                        .map_err(native)?;
                    let format = selection.format;
                    let java = new_object(
                        &class,
                        "(Landroid/app/Activity;Lorg/ferroui/media/SurfaceFrames;Ljava/lang/String;IIIIZI)V",
                        &[
                            JavaValue::Object(Some(&activity)),
                            JavaValue::Object(Some(&source.java())),
                            JavaValue::String(selection.device_id.as_deref().unwrap_or("")),
                            JavaValue::Int(match selection.preferred_facing {
                                Some(CameraFacing::Front) => 1,
                                Some(CameraFacing::Rear) => 2,
                                _ => 0,
                            }),
                            JavaValue::Int(format.map(|v| v.width as i32).unwrap_or(0)),
                            JavaValue::Int(format.map(|v| v.height as i32).unwrap_or(0)),
                            JavaValue::Int(
                                format.map(|v| v.frames_per_second.round() as i32).unwrap_or(0),
                            ),
                            JavaValue::Boolean(selection.exact),
                            JavaValue::Int(color_profile),
                        ],
                    )
                    .to_global();
                    let mut session = Some(Session {
                        context: AndroidCameraContext {
                            java: java.clone(),
                            source: id,
                            generation,
                            counters: budget.counters(),
                            untagged_sdr_color,
                        },
                        java: java.clone(),
                        stream: AndroidFrameStream::new(frames, source, id, generation)
                            .with_capture_clock(java),
                        budget,
                    });
                    poll_native(move || {
                        let value = session.as_ref().unwrap();
                        if let Err(error) = value.check() {
                            return Poll::Ready(Err(error));
                        }
                        if !call_boolean(&value.java, "ready", "()Z", &[]) {
                            return Poll::Pending;
                        }
                        Poll::Ready(Ok(
                            Rc::new(session.take().unwrap()) as Rc<dyn NativeCameraSession>
                        ))
                    })
                    .await
                })
            }
            AndroidCameraFrameSource::HardwareBuffer(producer) => {
                let perm = self.permission();
                Box::pin(async move {
                    match perm {
                        CameraPermission::Granted => {}
                        CameraPermission::Denied => {
                            return Err(error(CameraErrorKind::Denied, "Camera permission denied"));
                        }
                        CameraPermission::NotDetermined => {
                            return Err(error(
                                CameraErrorKind::NotDetermined,
                                "Camera permission not granted; request consent before starting AHardwareBuffer preview",
                            ));
                        }
                        CameraPermission::Restricted => {
                            return Err(error(
                                CameraErrorKind::Restricted,
                                "Camera access is restricted on this Android device",
                            ));
                        }
                    }
                    let Some(binder) = producer.binder.as_ref() else {
                        return Err(error(
                            CameraErrorKind::Unsupported,
                            "Android AHardwareBuffer camera requires an explicit Camera2/CameraX surface binder via AndroidHardwareBufferCameraProducer::with_binder",
                        ));
                    };
                    let devices = discover_devices_sync().unwrap_or_default();
                    if let Some(wanted) = selection.device_id.as_deref().filter(|id| !id.is_empty()) {
                        if !devices.is_empty() && !devices.iter().any(|d| d.id == wanted) {
                            return Err(error(
                                CameraErrorKind::NoDevice,
                                format!("Requested camera device '{wanted}' was not found"),
                            ));
                        }
                    }
                    let chosen_device = devices
                        .iter()
                        .find(|d| {
                            selection
                                .device_id
                                .as_deref()
                                .is_some_and(|wanted| !wanted.is_empty() && d.id == wanted)
                        })
                        .or_else(|| {
                            selection.preferred_facing.and_then(|wanted| {
                                devices.iter().find(|d| d.facing == wanted)
                            })
                        })
                        .or_else(|| devices.first())
                        .cloned()
                        .unwrap_or(CameraDevice {
                            id: selection.device_id.clone().unwrap_or_default(),
                            label: None,
                            facing: selection.preferred_facing.unwrap_or(CameraFacing::Unknown),
                            formats: Vec::new(),
                        });
                    let chosen_format = selection
                        .format
                        .or_else(|| chosen_device.formats.first().copied())
                        .filter(|f| f.width > 0 && f.height > 0)
                        .unwrap_or(CameraFormat {
                            width: DEFAULT_AHB_CAMERA_WIDTH,
                            height: DEFAULT_AHB_CAMERA_HEIGHT,
                            frames_per_second: DEFAULT_AHB_CAMERA_FPS,
                        });
                    let ahb = AndroidHardwareBufferSource::create(
                        chosen_format.width,
                        chosen_format.height,
                    )
                    .map_err(native)?;
                    let settings = match binder(&activity, &options, &ahb) {
                        Ok(settings)
                            if settings.format.width > 0 && settings.format.height > 0 =>
                        {
                            settings
                        }
                        Ok(_) => {
                            ahb.close();
                            return Err(error(
                                CameraErrorKind::NativeFailure,
                                "Android AHardwareBuffer camera binder returned empty frame dimensions",
                            ));
                        }
                        Err(err) => {
                            ahb.close();
                            return Err(err);
                        }
                    };
                    let context = AndroidAhbCameraContext {
                        ahb: ahb.clone(),
                        source: id,
                        generation,
                        counters: budget.counters(),
                        untagged_sdr_color,
                    };
                    Ok(Rc::new(AhbCameraSession {
                        context,
                        ahb,
                        producer,
                        source_id: id,
                        generation,
                        settings,
                        stopped: Cell::new(false),
                    }) as Rc<dyn NativeCameraSession>)
                })
            }
        }
    }
}

struct AhbCameraSession {
    context: AndroidAhbCameraContext,
    ahb: AndroidHardwareBufferSource,
    producer: AndroidHardwareBufferCameraProducer,
    source_id: u64,
    generation: u64,
    settings: CameraSettings,
    stopped: Cell<bool>,
}

impl Drop for AhbCameraSession {
    fn drop(&mut self) {
        self.stop();
    }
}

impl NativeCameraSession for AhbCameraSession {
    fn platform_context(&self) -> Option<&dyn std::any::Any> {
        Some(&self.context)
    }

    fn settings(&self) -> CameraSettings {
        self.settings.clone()
    }

    fn take_frame(&self) -> Result<Option<FrameLease>, CameraError> {
        if self.stopped.get() {
            return Err(error(
                CameraErrorKind::Disconnected,
                "AHardwareBuffer camera session stopped",
            ));
        }
        self.ahb
            .acquire_latest(
                &self.producer.budget,
                self.source_id,
                self.generation,
                self.producer.device.clone(),
                self.producer.device_generation,
            )
            .map_err(native)
    }

    fn photo(&self) -> CameraFuture<CameraPhoto> {
        Box::pin(async {
            Err(error(
                CameraErrorKind::Unsupported,
                "Still JPEG capture requires a bound native CameraX/Camera2 pipeline",
            ))
        })
    }

    fn set_control(&self, _control: CameraControl) -> Result<(), CameraError> {
        Err(error(
            CameraErrorKind::Unsupported,
            "Camera controls are unavailable on unbound AHardwareBuffer sessions",
        ))
    }

    fn stop(&self) {
        if !self.stopped.replace(true) {
            self.ahb.close();
        }
    }
}

struct Session {
    context: AndroidCameraContext,
    java: JavaObject,
    stream: AndroidFrameStream,
    budget: FrameBudget,
}
impl Session {
    fn check(&self) -> Result<(), CameraError> {
        if call_boolean(&self.java, "closed", "()Z", &[]) {
            return Err(error(
                CameraErrorKind::Disconnected,
                "Camera activity/session closed",
            ));
        }
        let message = text(&self.java, "error");
        if message.is_empty() {
            return Ok(());
        }
        Err(error(
            match call_int(&self.java, "errorKind", "()I", &[]) {
                4 => CameraErrorKind::Denied,
                6 => CameraErrorKind::Disconnected,
                7 => CameraErrorKind::Unsupported,
                _ => CameraErrorKind::NativeFailure,
            },
            message,
        ))
    }
    fn info(&self) -> serde_json::Value {
        json(&text(&self.java, "settings")).unwrap_or_default()
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}
impl NativeCameraSession for Session {
    fn platform_context(&self) -> Option<&dyn std::any::Any> {
        Some(&self.context)
    }
    fn settings(&self) -> CameraSettings {
        let info = self.info();
        let format = dimensions(&info);
        CameraSettings {
            device: CameraDevice {
                id: info["id"].as_str().unwrap_or_default().into(),
                label: None,
                facing: facing(info["facing"].as_u64().unwrap_or(0)),
                formats: vec![format],
            },
            format,
            native_still: true,
            torch: info["torch"].as_bool().unwrap_or(false),
            zoom: info["minZoom"].as_f64().zip(info["maxZoom"].as_f64()),
        }
    }
    fn take_frame(&self) -> Result<Option<FrameLease>, CameraError> {
        self.check()?;
        self.stream.take_clocked_frame().map_err(native)
    }
    fn photo(&self) -> CameraFuture<CameraPhoto> {
        let Some(java) = call_object(
            &self.java,
            "capture",
            "()Lorg/ferroui/media/camera/CapturedPhoto;",
            &[],
        )
        .map(|v| v.to_global()) else {
            return Box::pin(async {
                Err(error(
                    CameraErrorKind::NativeFailure,
                    "No native photo request",
                ))
            });
        };
        struct Request {
            java: JavaObject,
        }
        impl Drop for Request {
            fn drop(&mut self) {
                call_void(&self.java, "abandon", "()V", &[]);
            }
        }
        let request = Request { java };
        let counters = self.budget.counters();
        let mut copied: Option<
            std::sync::Arc<std::sync::Mutex<Option<Result<CameraPhoto, CameraError>>>>,
        > = None;
        poll_native(move || {
            if let Some(copied) = copied.as_ref() {
                return copied
                    .lock()
                    .unwrap()
                    .take()
                    .map(Poll::Ready)
                    .unwrap_or(Poll::Pending);
            }
            let java = &request.java;
            if call_boolean(java, "pending", "()Z", &[]) {
                return Poll::Pending;
            }
            let failure = text(java, "error");
            if !failure.is_empty() {
                return Poll::Ready(Err(error(CameraErrorKind::NativeFailure, failure)));
            }
            let length = call_int(java, "length", "()I", &[]);
            if length <= 0 || length > 64 * 1024 * 1024 {
                return Poll::Ready(Err(error(
                    CameraErrorKind::Cancelled,
                    "Photo unavailable or exceeds limit",
                )));
            }
            let info = text(java, "info")
                .split(',')
                .map(|v| v.parse::<u64>().unwrap_or(0))
                .collect::<Vec<_>>();
            let java = java.clone();
            let counters = counters.clone();
            let result = std::sync::Arc::new(std::sync::Mutex::new(None));
            let output = result.clone();
            let spawned = std::thread::Builder::new()
                .name("FerroUI.Media.Camera.Photo".into())
                .spawn(move || {
                    let value = (|| {
                        let Some(bytes) = call_object(&java, "takeBytes", "()[B", &[]) else {
                            return Err(error(CameraErrorKind::Cancelled, "Photo canceled"));
                        };
                        if let Err(e) = counters.cpu_transfer(
                            PixelTransferPurpose::Photo,
                            length as u64,
                            PresentationRoute::SharedTexture,
                        ) {
                            return Err(error(CameraErrorKind::NativeFailure, e.to_string()));
                        }
                        let Some(bytes) = bounded_byte_array_of(&bytes, 64 * 1024 * 1024) else {
                            return Err(error(
                                CameraErrorKind::NativeFailure,
                                "Photo exceeds limit",
                            ));
                        };
                        Ok(CameraPhoto {
                            encoded: bytes.into(),
                            content_type: "image/jpeg".into(),
                            width: info.first().copied().unwrap_or(0) as u32,
                            height: info.get(1).copied().unwrap_or(0) as u32,
                            rotation_degrees: info.get(2).copied().unwrap_or(0) as u16,
                            timestamp: Duration::from_nanos(info.get(3).copied().unwrap_or(0)),
                            mirrored: false,
                            origin: PhotoOrigin::NativeStill,
                        })
                    })();
                    *output.lock().unwrap() = Some(value);
                });
            if let Err(failure) = spawned {
                return Poll::Ready(Err(error(
                    CameraErrorKind::NativeFailure,
                    failure.to_string(),
                )));
            }
            copied = Some(result);
            Poll::Pending
        })
    }
    fn supports_video_recording(&self) -> bool {
        call_boolean(&self.java, "supportsRecording", "()Z", &[])
    }
    fn start_recording(&self) -> CameraFuture<Rc<dyn NativeCameraRecording>> {
        let Some(java) = call_object(
            &self.java,
            "startRecording",
            "()Lorg/ferroui/media/camera/CameraRecordingRequest;",
            &[],
        )
        .map(|request| request.to_global()) else {
            return Box::pin(async {
                Err(error(
                    CameraErrorKind::NativeFailure,
                    "No native recording request",
                ))
            });
        };
        let recording = Rc::new(AndroidRecording(java));
        poll_native(move || {
            if call_boolean(&recording.0, "startPending", "()Z", &[]) {
                return Poll::Pending;
            }
            let failure = text(&recording.0, "error");
            if !failure.is_empty() {
                return Poll::Ready(Err(recording_error(failure)));
            }
            Poll::Ready(Ok(recording.clone() as Rc<dyn NativeCameraRecording>))
        })
    }
    fn set_control(&self, control: CameraControl) -> Result<(), CameraError> {
        self.check()?;
        let (kind, value) = match control {
            CameraControl::Torch(value) => (0, if value { 1. } else { 0. }),
            CameraControl::Zoom(value) => (1, value as f32),
            _ => {
                return Err(error(
                    CameraErrorKind::Unsupported,
                    "Camera control not implemented",
                ))
            }
        };
        let message = call_object(
            &self.java,
            "control",
            "(IF)Ljava/lang/String;",
            &[JavaValue::Int(kind), JavaValue::Float(value)],
        )
        .map(|v| string_of(&v))
        .unwrap_or_default();
        if message.is_empty() {
            Ok(())
        } else {
            Err(error(CameraErrorKind::Unsupported, message))
        }
    }
    fn stop(&self) {
        self.stream.stop();
        call_void(&self.java, "close", "()V", &[]);
    }
}

struct AndroidRecording(JavaObject);

fn recording_error(message: String) -> CameraError {
    let kind = if message == "Recording cancelled" {
        CameraErrorKind::Cancelled
    } else {
        CameraErrorKind::NativeFailure
    };
    error(kind, message)
}

impl NativeCameraRecording for AndroidRecording {
    fn finish(&self) -> CameraFuture<CameraVideo> {
        const MAX_BYTES: usize = 256 * 1024 * 1024;
        call_void(&self.0, "finish", "()V", &[]);
        let java = self.0.clone();
        let mut worker = None::<std::thread::JoinHandle<Result<CameraVideo, CameraError>>>;
        poll_native(move || {
            if worker.as_ref().is_some_and(|worker| worker.is_finished()) {
                return Poll::Ready(worker.take().unwrap().join().unwrap_or_else(|_| {
                    Err(error(
                        CameraErrorKind::NativeFailure,
                        "Recording copy worker failed",
                    ))
                }));
            }
            if worker.is_some() || call_boolean(&java, "pending", "()Z", &[]) {
                return Poll::Pending;
            }
            let failure = text(&java, "error");
            if !failure.is_empty() {
                return Poll::Ready(Err(recording_error(failure)));
            }
            let java = java.clone();
            match std::thread::Builder::new()
                .name("FerroUI.Media.Camera.Recording".into())
                .spawn(move || {
                    let Some(bytes) = call_object(&java, "takeBytes", "()[B", &[]) else {
                        let failure = text(&java, "error");
                        return Err(recording_error(if failure.is_empty() {
                            "Recording output unavailable".into()
                        } else {
                            failure
                        }));
                    };
                    let encoded = bounded_byte_array_of(&bytes, MAX_BYTES).ok_or_else(|| {
                        error(
                            CameraErrorKind::NativeFailure,
                            "Recording exceeds size limit",
                        )
                    })?;
                    let info = text(&java, "info");
                    let mut fields = info.split(',');
                    let width = fields.next().and_then(|value| value.parse().ok());
                    let height = fields.next().and_then(|value| value.parse().ok());
                    let duration = fields.next().and_then(|value| value.parse().ok());
                    let (Some(width), Some(height), Some(duration)) = (width, height, duration)
                    else {
                        return Err(error(
                            CameraErrorKind::NativeFailure,
                            "Invalid recording metadata",
                        ));
                    };
                    Ok(CameraVideo {
                        encoded: encoded.into(),
                        content_type: "video/mp4".into(),
                        width,
                        height,
                        duration: Duration::from_micros(duration),
                    })
                }) {
                Ok(thread) => {
                    worker = Some(thread);
                    Poll::Pending
                }
                Err(failure) => Poll::Ready(Err(error(
                    CameraErrorKind::NativeFailure,
                    failure.to_string(),
                ))),
            }
        })
    }

    fn cancel(&self) {
        call_void(&self.0, "cancel", "()V", &[]);
    }
}

impl Drop for AndroidRecording {
    fn drop(&mut self) {
        self.cancel();
    }
}
