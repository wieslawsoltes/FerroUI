//! Android Media3 / MediaPlayer native playback with zero-copy GPU texture output.
//!
//! Automatically selects [`AndroidHardwareBufferSource`] (`"AndroidHardwareBuffer"`, API 29+)
//! when the active compositor advertises `ANDROID_HARDWARE_BUFFER` (e.g. ProGPU / Vulkan), and
//! falls back transparently to [`NativeGlFrameProducer`] (OpenGL ES `SurfaceTexture`) otherwise.
//! Preserves zero CPU preview readback on both routes.
#![cfg(target_os = "android")]
#![forbid(unsafe_code)]

use ferroui_android::{interop::java::*, FerroAndroidApplication};
#[cfg(feature = "controls")]
pub use ferroui_media_android::{AndroidHardwareBufferImporter, NativeGlTextureImporter};
pub use ferroui_media_android::{
    AndroidHardwareBufferFrame, AndroidHardwareBufferFrameDescriptor, AndroidHardwareBufferSource,
    ANDROID_HARDWARE_BUFFER_HANDLE_TYPE, ANDROID_SYNC_FD_HANDLE_TYPE,
};
use ferroui_media_android::{
    native_error, poll_native, text, AndroidFrameStream, AndroidSurfaceSource,
    NativeGlFrameProducer,
};
use ferroui_media_video::{frames::*, *};
use std::{cell::Cell, path::PathBuf, rc::Rc, task::Poll, time::Duration};

const DEFAULT_AHB_VIDEO_WIDTH: u32 = 1280;
const DEFAULT_AHB_VIDEO_HEIGHT: u32 = 720;

fn resource_directory() -> Result<PathBuf, MediaError> {
    let directory = call_object(
        &FerroAndroidApplication::context(),
        "getCacheDir",
        "()Ljava/io/File;",
        &[],
    )
    .ok_or_else(|| native_error("No private resource cache"))?;
    call_object(&directory, "getAbsolutePath", "()Ljava/lang/String;", &[])
        .map(|v| PathBuf::from(string_of(&v)))
        .ok_or_else(|| native_error("No cache path"))
}

/// Zero-copy `AHardwareBuffer` (`ImageReader` + `HardwareBuffer`, API 29+) video producer for
/// compositors that advertise [`ANDROID_HARDWARE_BUFFER_HANDLE_TYPE`] (ProGPU / Vulkan).
#[derive(Clone)]
pub struct AndroidHardwareBufferVideoProducer {
    budget: FrameBudget,
    device: Option<DeviceIdentity>,
    device_generation: u64,
    initial_width: u32,
    initial_height: u32,
}

impl AndroidHardwareBufferVideoProducer {
    /// Creates an AHB video producer if Android API 29+ `HardwareBuffer` support is present.
    pub fn new(
        budget: FrameBudget,
        device: Option<DeviceIdentity>,
        device_generation: u64,
    ) -> Result<Self, MediaError> {
        if !AndroidHardwareBufferSource::is_supported() {
            return Err(MediaError::new(
                MediaErrorKind::Unsupported,
                "Android AHardwareBuffer video requires Android API 29+ and NDK AHardwareBuffer",
            ));
        }
        Ok(Self {
            budget,
            device,
            device_generation,
            initial_width: DEFAULT_AHB_VIDEO_WIDTH,
            initial_height: DEFAULT_AHB_VIDEO_HEIGHT,
        })
    }

    /// Creates an AHB video producer when the compositor advertises `ANDROID_HARDWARE_BUFFER`.
    pub fn from_supported_handles(
        supported_image_handle_types: &[String],
        budget: FrameBudget,
        device: Option<DeviceIdentity>,
        device_generation: u64,
    ) -> Result<Self, MediaError> {
        if !supported_image_handle_types
            .iter()
            .any(|handle_type| handle_type == ANDROID_HARDWARE_BUFFER_HANDLE_TYPE)
        {
            return Err(MediaError::new(
                MediaErrorKind::Unsupported,
                "Compositor does not advertise AndroidHardwareBuffer import",
            ));
        }
        Self::new(budget, device, device_generation)
    }

    /// Overrides the initial `ImageReader` dimensions before video natural dimensions are known.
    pub fn with_initial_size(mut self, width: u32, height: u32) -> Self {
        self.initial_width = width.max(1);
        self.initial_height = height.max(1);
        self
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

/// GPU frame transport for [`AndroidVideoProvider`]: zero-copy [`AndroidHardwareBufferSource`]
/// (ProGPU / Vulkan) or OpenGL ES [`NativeGlFrameProducer`] fallback.
#[derive(Clone)]
pub enum AndroidVideoFrameSource {
    /// Zero-copy `AHardwareBuffer` frames (preferred when compositor advertises `ANDROID_HARDWARE_BUFFER`).
    HardwareBuffer(AndroidHardwareBufferVideoProducer),
    /// Shared OpenGL ES `SurfaceTexture` frames.
    Gl(NativeGlFrameProducer),
}

impl From<NativeGlFrameProducer> for AndroidVideoFrameSource {
    fn from(producer: NativeGlFrameProducer) -> Self {
        Self::Gl(producer)
    }
}

impl From<AndroidHardwareBufferVideoProducer> for AndroidVideoFrameSource {
    fn from(producer: AndroidHardwareBufferVideoProducer) -> Self {
        Self::HardwareBuffer(producer)
    }
}

impl AndroidVideoFrameSource {
    /// Returns `true` when the compositor advertises `ANDROID_HARDWARE_BUFFER` and the Android
    /// runtime supports API 29+ `HardwareBuffer` `ImageReader` frames.
    pub fn prefers_hardware_buffer(supported_image_handle_types: &[String]) -> bool {
        AndroidHardwareBufferSource::is_supported()
            && supported_image_handle_types
                .iter()
                .any(|handle_type| handle_type == ANDROID_HARDWARE_BUFFER_HANDLE_TYPE)
    }

    /// Automatically selects zero-copy `AHardwareBuffer` when the compositor advertises
    /// [`ANDROID_HARDWARE_BUFFER_HANDLE_TYPE`], otherwise falls back to `gl_fallback`.
    pub fn select(
        supported_image_handle_types: &[String],
        budget: FrameBudget,
        device: Option<DeviceIdentity>,
        device_generation: u64,
        gl_fallback: Option<NativeGlFrameProducer>,
    ) -> Result<Self, MediaError> {
        if let Ok(ahb) = AndroidHardwareBufferVideoProducer::from_supported_handles(
            supported_image_handle_types,
            budget,
            device,
            device_generation,
        ) {
            return Ok(Self::HardwareBuffer(ahb));
        }
        gl_fallback.map(Self::Gl).ok_or_else(|| {
            MediaError::new(
                MediaErrorKind::Unsupported,
                "Android video requires AndroidHardwareBuffer or an admitted OpenGL ES context",
            )
        })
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

/// Android native video playback provider supporting both zero-copy `AHardwareBuffer`
/// (ProGPU / Vulkan) and OpenGL ES `SurfaceTexture` (`NativeGlFrameProducer`) outputs.
///
/// The default type parameter `S = AndroidVideoFrameSource` keeps existing struct literals
/// `AndroidVideoProvider { frames: gl_producer }` source-compatible while enabling automatic
/// `AndroidHardwareBufferSource` selection via [`AndroidVideoProvider::from_supported_handles`].
pub struct AndroidVideoProvider<S = AndroidVideoFrameSource> {
    pub frames: S,
}

impl AndroidVideoProvider<AndroidVideoFrameSource> {
    /// Creates a provider from either [`AndroidHardwareBufferVideoProducer`] or [`NativeGlFrameProducer`].
    pub fn new(frames: impl Into<AndroidVideoFrameSource>) -> Self {
        Self {
            frames: frames.into(),
        }
    }

    /// Creates a provider that automatically selects zero-copy `AHardwareBuffer` when the
    /// compositor advertises [`ANDROID_HARDWARE_BUFFER_HANDLE_TYPE`], falling back to `gl_fallback`.
    pub fn from_supported_handles(
        supported_image_handle_types: &[String],
        budget: FrameBudget,
        device: Option<DeviceIdentity>,
        device_generation: u64,
        gl_fallback: Option<NativeGlFrameProducer>,
    ) -> Result<Self, MediaError> {
        let frames = AndroidVideoFrameSource::select(
            supported_image_handle_types,
            budget,
            device,
            device_generation,
            gl_fallback,
        )?;
        Ok(Self { frames })
    }
}

pub fn native_diagnostics() -> String {
    call_static_object(
        &JavaClass::find("org/ferroui/media/video/VideoPlayer"),
        "diagnostics",
        "()Ljava/lang/String;",
        &[],
    )
    .map(|v| string_of(&v))
    .unwrap_or_default()
}

pub fn live_native_players() -> u32 {
    call_static_int(
        &JavaClass::find("org/ferroui/media/video/VideoPlayer"),
        "livePlayers",
        "()I",
        &[],
    )
    .max(0) as u32
}

impl<S> MediaPlayerProvider for AndroidVideoProvider<S>
where
    S: Clone + Into<AndroidVideoFrameSource> + 'static,
{
    fn open(
        &self,
        source: MediaSource,
        id: u64,
        generation: u64,
        _: PresentationPolicy,
    ) -> MediaFuture<Rc<dyn NativeMediaSession>> {
        let frame_source: AndroidVideoFrameSource = self.frames.clone().into();
        let directory = if matches!(&source, MediaSource::Resource { .. }) {
            resource_directory().map(Some)
        } else {
            Ok(None)
        };
        match frame_source {
            AndroidVideoFrameSource::Gl(producer) => {
                // Resolve custom classes on the application class loader, before GL jobs.
                let class = JavaClass::find("org/ferroui/media/video/VideoPlayer");
                Box::pin(async move {
                    let PreparedMediaSource {
                        location,
                        temporary: resource,
                    } = source.prepare_native(directory?).await?;
                    let source = match location {
                        NativeMediaLocation::Url(url) => url,
                        NativeMediaLocation::File(path) => path
                            .to_str()
                            .map(str::to_owned)
                            .ok_or_else(|| native_error("Media path is not UTF-8"))?,
                    };
                    let surface = AndroidSurfaceSource::create(&producer).await?;
                    let java = new_object(
                        &class,
                        "(Landroid/content/Context;Lorg/ferroui/media/SurfaceFrames;Ljava/lang/String;)V",
                        &[
                            JavaValue::Object(Some(&FerroAndroidApplication::context())),
                            JavaValue::Object(Some(&surface.java())),
                            JavaValue::String(&source),
                        ],
                    )
                    .to_global();
                    let mut session = Some(AndroidSession {
                        stream: AndroidFrameStream::new(producer, surface, id, generation)
                            .with_frame_clock(java.clone()),
                        java,
                        _resource: resource,
                        seek: Cell::new(0),
                    });
                    poll_native(move || {
                        let value = session.as_ref().unwrap();
                        if let Err(error) = value.check() {
                            return Poll::Ready(Err(error));
                        }
                        if call_int(&value.java, "state", "()I", &[]) == 0 {
                            return Poll::Pending;
                        }
                        Poll::Ready(Ok(
                            Rc::new(session.take().unwrap()) as Rc<dyn NativeMediaSession>
                        ))
                    })
                    .await
                })
            }
            AndroidVideoFrameSource::HardwareBuffer(producer) => Box::pin(async move {
                let PreparedMediaSource {
                    location,
                    temporary: resource,
                } = source.prepare_native(directory?).await?;
                let source = match location {
                    NativeMediaLocation::Url(url) => url,
                    NativeMediaLocation::File(path) => path
                        .to_str()
                        .map(str::to_owned)
                        .ok_or_else(|| native_error("Media path is not UTF-8"))?,
                };
                let ahb = AndroidHardwareBufferSource::create(
                    producer.initial_width,
                    producer.initial_height,
                )?;
                let surface = ahb.surface()?;
                let player_class = JavaClass::find("android/media/MediaPlayer");
                let player = new_object(&player_class, "()V", &[]).to_global();
                call_void(
                    &player,
                    "setSurface",
                    "(Landroid/view/Surface;)V",
                    &[JavaValue::Object(Some(&surface))],
                );
                call_void(
                    &player,
                    "setDataSource",
                    "(Ljava/lang/String;)V",
                    &[JavaValue::String(&source)],
                );
                call_void(&player, "prepare", "()V", &[]);
                let video_w = call_int(&player, "getVideoWidth", "()I", &[]).max(0) as u32;
                let video_h = call_int(&player, "getVideoHeight", "()I", &[]).max(0) as u32;
                if video_w > 0 && video_h > 0 {
                    if let Some(resized_surface) = ahb.set_size(video_w, video_h)? {
                        call_void(
                            &player,
                            "setSurface",
                            "(Landroid/view/Surface;)V",
                            &[JavaValue::Object(Some(&resized_surface))],
                        );
                    }
                }
                Ok(Rc::new(AhbVideoSession {
                    player,
                    ahb,
                    producer,
                    source_id: id,
                    generation,
                    _resource: resource,
                    closed: Cell::new(false),
                }) as Rc<dyn NativeMediaSession>)
            }),
        }
    }
}

struct AhbVideoSession {
    player: JavaObject,
    ahb: AndroidHardwareBufferSource,
    producer: AndroidHardwareBufferVideoProducer,
    source_id: u64,
    generation: u64,
    _resource: Option<TemporaryMediaFile>,
    closed: Cell<bool>,
}

impl AhbVideoSession {
    fn sync_surface_size(&self) -> Result<(), MediaError> {
        let width = call_int(&self.player, "getVideoWidth", "()I", &[]).max(0) as u32;
        let height = call_int(&self.player, "getVideoHeight", "()I", &[]).max(0) as u32;
        if width > 0 && height > 0 {
            if let Some(new_surface) = self.ahb.set_size(width, height)? {
                call_void(
                    &self.player,
                    "setSurface",
                    "(Landroid/view/Surface;)V",
                    &[JavaValue::Object(Some(&new_surface))],
                );
            }
        }
        Ok(())
    }
}

impl Drop for AhbVideoSession {
    fn drop(&mut self) {
        if !self.closed.replace(true) {
            call_void(
                &self.player,
                "setSurface",
                "(Landroid/view/Surface;)V",
                &[JavaValue::Object(None)],
            );
            call_void(&self.player, "release", "()V", &[]);
            self.ahb.close();
        }
    }
}

impl NativeMediaSession for AhbVideoSession {
    fn has_pending_frame_work(&self) -> bool {
        !self.closed.get() && self.ahb.pending()
    }

    fn state(&self) -> Result<MediaPlaybackSession, MediaError> {
        if self.closed.get() {
            return Err(native_error("AHardwareBuffer video session was closed"));
        }
        let playing = call_boolean(&self.player, "isPlaying", "()Z", &[]);
        let position_ms = call_int(&self.player, "getCurrentPosition", "()I", &[]).max(0) as u64;
        let duration_ms = call_int(&self.player, "getDuration", "()I", &[]);
        let width = call_int(&self.player, "getVideoWidth", "()I", &[]).max(0) as u32;
        let height = call_int(&self.player, "getVideoHeight", "()I", &[]).max(0) as u32;
        let duration = (duration_ms >= 0).then(|| Duration::from_millis(duration_ms as u64));
        let ended = !playing && duration.is_some_and(|d| !d.is_zero() && position_ms >= d.as_millis() as u64);
        Ok(MediaPlaybackSession {
            state: if playing {
                MediaPlaybackState::Playing
            } else if ended {
                MediaPlaybackState::Ended
            } else {
                MediaPlaybackState::Paused
            },
            position: Duration::from_millis(position_ms),
            duration,
            natural_size: (width > 0 && height > 0).then_some((width, height)),
            seekable: duration_ms > 0,
            decode: Acceleration::Hardware,
            error: None,
        })
    }

    fn play(&self) -> MediaFuture<()> {
        if self.closed.get() {
            return Box::pin(async {
                Err(native_error("AHardwareBuffer video session was closed"))
            });
        }
        call_void(&self.player, "start", "()V", &[]);
        Box::pin(async { Ok(()) })
    }

    fn pause(&self) -> Result<(), MediaError> {
        if self.closed.get() {
            return Err(native_error("AHardwareBuffer video session was closed"));
        }
        if call_boolean(&self.player, "isPlaying", "()Z", &[]) {
            call_void(&self.player, "pause", "()V", &[]);
        }
        Ok(())
    }

    fn stop(&self) -> Result<(), MediaError> {
        self.pause()
    }

    fn seek(&self, position: Duration) -> MediaFuture<Duration> {
        if self.closed.get() {
            return Box::pin(async {
                Err(native_error("AHardwareBuffer video session was closed"))
            });
        }
        let target_ms = position.as_millis().min(i32::MAX as u128) as i32;
        call_void(&self.player, "seekTo", "(I)V", &[JavaValue::Int(target_ms)]);
        let actual_ms = call_int(&self.player, "getCurrentPosition", "()I", &[]).max(0) as u64;
        Box::pin(async move { Ok(Duration::from_millis(actual_ms)) })
    }

    fn set_audio(&self, volume: f64, muted: bool) -> Result<(), MediaError> {
        if self.closed.get() {
            return Err(native_error("AHardwareBuffer video session was closed"));
        }
        let gain = if muted {
            0.0f32
        } else {
            (volume as f32).clamp(0.0, 1.0)
        };
        call_void(
            &self.player,
            "setVolume",
            "(FF)V",
            &[JavaValue::Float(gain), JavaValue::Float(gain)],
        );
        Ok(())
    }

    fn take_frame(&self) -> Result<Option<FrameLease>, MediaError> {
        if self.closed.get() {
            return Err(native_error("AHardwareBuffer video session was closed"));
        }
        self.sync_surface_size()?;
        self.ahb.acquire_latest(
            &self.producer.budget,
            self.source_id,
            self.generation,
            self.producer.device.clone(),
            self.producer.device_generation,
        )
    }
}

struct AndroidSession {
    java: JavaObject,
    stream: AndroidFrameStream,
    _resource: Option<TemporaryMediaFile>,
    seek: Cell<i64>,
}

impl AndroidSession {
    fn check(&self) -> Result<(), MediaError> {
        let error = text(&self.java, "error");
        if error.is_empty() {
            Ok(())
        } else {
            Err(if call_boolean(&self.java, "unsupported", "()Z", &[]) {
                MediaError::new(MediaErrorKind::Unsupported, error)
            } else {
                native_error(error)
            })
        }
    }
}

impl Drop for AndroidSession {
    fn drop(&mut self) {
        self.stream.stop();
        call_void(&self.java, "close", "()V", &[]);
    }
}

impl NativeMediaSession for AndroidSession {
    fn has_pending_frame_work(&self) -> bool {
        self.stream.has_pending_frame_work()
    }
    fn state(&self) -> Result<MediaPlaybackSession, MediaError> {
        self.check()?;
        let state = match call_int(&self.java, "state", "()I", &[]) {
            0 => MediaPlaybackState::Opening,
            1 => MediaPlaybackState::Paused,
            2 => MediaPlaybackState::Playing,
            3 => MediaPlaybackState::Buffering,
            4 => MediaPlaybackState::Ended,
            _ => MediaPlaybackState::Failed,
        };
        let duration = call_long(&self.java, "duration", "()J", &[]);
        let width = call_int(&self.java, "naturalWidth", "()I", &[]).max(0) as u32;
        let height = call_int(&self.java, "naturalHeight", "()I", &[]).max(0) as u32;
        Ok(MediaPlaybackSession {
            state,
            position: Duration::from_millis(
                call_long(&self.java, "position", "()J", &[]).max(0) as u64
            ),
            duration: (duration >= 0).then(|| Duration::from_millis(duration as u64)),
            natural_size: (width > 0 && height > 0).then_some((width, height)),
            seekable: call_boolean(&self.java, "seekable", "()Z", &[]),
            decode: Acceleration::Unknown,
            error: None,
        })
    }
    fn play(&self) -> MediaFuture<()> {
        call_void(&self.java, "play", "()V", &[]);
        let result = self.check();
        Box::pin(async move { result })
    }
    fn pause(&self) -> Result<(), MediaError> {
        call_void(&self.java, "pause", "()V", &[]);
        self.check()
    }
    fn stop(&self) -> Result<(), MediaError> {
        self.stream.clear();
        self.pause()
    }
    fn seek(&self, position: Duration) -> MediaFuture<Duration> {
        self.stream.clear();
        let request = call_long(
            &self.java,
            "seek",
            "(J)J",
            &[JavaValue::Long(
                position.as_millis().min(i64::MAX as u128) as i64
            )],
        );
        self.seek.set(request);
        let java = self.java.clone();
        poll_native(move || {
            let error = text(&java, "error");
            if !error.is_empty() {
                return Poll::Ready(Err(native_error(error)));
            }
            if request == 0 {
                return Poll::Ready(Err(native_error("Native source is not prepared")));
            }
            if call_long(&java, "completedSeek", "()J", &[]) < request {
                return Poll::Pending;
            }
            Poll::Ready(Ok(Duration::from_millis(
                call_long(&java, "position", "()J", &[]).max(0) as u64,
            )))
        })
    }
    fn set_audio(&self, volume: f64, muted: bool) -> Result<(), MediaError> {
        call_void(
            &self.java,
            "audio",
            "(FZ)V",
            &[JavaValue::Float(volume as f32), JavaValue::Boolean(muted)],
        );
        self.check()
    }
    fn supports_playback_rate(&self) -> bool {
        true
    }
    fn set_playback_rate(&self, rate: f64) -> Result<(), MediaError> {
        self.check()?;
        call_void(&self.java, "rate", "(F)V", &[JavaValue::Float(rate as f32)]);
        Ok(())
    }
    fn tracks(&self, kind: MediaTrackKind) -> Vec<MediaTrack> {
        let Some(list) = call_object(
            &self.java,
            "tracks",
            "(I)Ljava/lang/String;",
            &[track_kind(kind)],
        ) else {
            return Vec::new();
        };
        serde_json::from_str::<Vec<serde_json::Value>>(&string_of(&list))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|value| {
                Some(MediaTrack {
                    id: value["id"].as_u64()?.try_into().ok()?,
                    label: value["label"].as_str()?.to_owned(),
                    selected: value["selected"].as_bool()?,
                })
            })
            .collect()
    }
    fn select_track(&self, kind: MediaTrackKind, id: Option<u32>) -> Result<(), MediaError> {
        self.check()?;
        let id = id
            .map(|id| i32::try_from(id))
            .transpose()
            .map_err(|_| MediaError::new(MediaErrorKind::InvalidSource, "Invalid track ID"))?
            .unwrap_or(-1);
        if call_boolean(
            &self.java,
            "selectTrack",
            "(II)Z",
            &[track_kind(kind), JavaValue::Int(id)],
        ) {
            Ok(())
        } else {
            Err(MediaError::new(
                MediaErrorKind::InvalidSource,
                "The selected track is unavailable",
            ))
        }
    }
    fn caption_text(&self) -> Option<String> {
        let captions = text(&self.java, "captions");
        (!captions.is_empty()).then_some(captions)
    }
    fn take_frame(&self) -> Result<Option<FrameLease>, MediaError> {
        self.check()?;
        if self.seek.get() > call_long(&self.java, "completedSeek", "()J", &[]) {
            return Ok(None);
        }
        self.stream.take_frame(
            call_int(&self.java, "width", "()I", &[]).max(0) as u32,
            call_int(&self.java, "height", "()I", &[]).max(0) as u32,
        )
    }
}

fn track_kind(kind: MediaTrackKind) -> JavaValue<'static> {
    JavaValue::Int(match kind {
        MediaTrackKind::Audio => 0,
        MediaTrackKind::Captions => 1,
    })
}
