//! Media pages shared by catalog hosts. Native providers are installed by each
//! host; constructing or navigating to a page never starts playback/capture.
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes,
    input::InputElementImpl,
    instantiate,
    interactivity::InteractiveImpl,
    layout::{HorizontalAlignment, LayoutableImpl, VerticalAlignment},
    media::{
        imaging::Bitmap, immutable::ImmutableSolidColorBrush, Color, FontWeight, Stretch,
        TextWrapping,
    },
    platform::storage::{
        FilePickerFileType, FilePickerFileTypes, FilePickerOpenOptions, IStorageFile, IStorageItem,
    },
    reactive::Subscription,
    rendering::composition::{frames::*, ElementComposition, ICompositionGpuInterop},
    threading::{Dispatcher, DispatcherPriority, DispatcherTimer},
    CornerRadius, FerroObjectImpl, Ref, StyledElementImpl, Thickness, VisualImpl, VisualImplExt,
    VisualTreeAttachmentEventArgs,
};
use ferroui_controls::{
    automation::AutomationProperties, primitives::TemplatedControlImpl, Border, Button,
    ColumnDefinitions, ContentPage, Control, ControlImpl, Grid, Image, Page, PageImpl,
    ScrollViewer, StackPanel, TextBlock, TextBox, TopLevel, WrapPanel,
};
use ferroui_media::{MediaError, MediaSubscription};
use ferroui_media_camera::{
    CameraCapture, CameraError, CameraErrorKind, CameraFormat, CameraProvider,
};
use ferroui_media_camera_controls::{
    CameraCaptureResult, CameraCaptureUI, CameraPreview, CameraProviderFactory, QrPreview,
};
use ferroui_media_controls::TextureFrameImporter;
use ferroui_media_qr::{QrAnalysis, QrAnalysisGate, QrCandidate, QrError};
use ferroui_media_video::{MediaPlayerProvider, MediaSource};
use ferroui_media_video_controls::MediaPlayerElement;
use std::{
    cell::{Cell, RefCell},
    io::{Cursor, Read},
    path::PathBuf,
    rc::{Rc, Weak},
    sync::{Arc, Mutex},
    time::Duration,
};

const MAX_PICKED_VIDEO_BYTES: u64 = 256 * 1024 * 1024;
const MAX_PICKED_QR_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

pub type VideoProvider =
    dyn Fn(
        &dyn ICompositionGpuInterop,
        FrameBudget,
    ) -> Result<(Rc<dyn MediaPlayerProvider>, Rc<dyn TextureFrameImporter>), MediaError>;
pub type CameraProviderBinding =
    dyn Fn(
        &dyn ICompositionGpuInterop,
        FrameBudget,
    ) -> Result<(Rc<dyn CameraProvider>, Rc<dyn TextureFrameImporter>), CameraError>;
pub type QrRecognizer = dyn Fn(
    QrAnalysis,
) -> std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<Vec<QrCandidate>, QrError>>>,
>;
#[derive(Clone)]
pub struct MediaSampleProviders {
    pub video: Rc<VideoProvider>,
    pub camera: Rc<CameraProviderBinding>,
    pub qr: Option<Rc<QrRecognizer>>,
}
ferroui_base::ferro_thread_local! { static LAST_PAGE: RefCell<Weak<State>> = const { RefCell::new(Weak::new()) }; }
ferroui_base::ferro_thread_local! { static LAST_CAPTURE: RefCell<Weak<CaptureSmoke>> = const { RefCell::new(Weak::new()) }; }
ferroui_base::ferro_thread_local! { static CAPTURE_SMOKE: Cell<bool> = const { Cell::new(false) }; }
ferroui_base::ferro_thread_local! { static PROVIDERS: RefCell<Option<MediaSampleProviders>> = const { RefCell::new(None) }; }
/// Install on the host UI thread before opening pages. Missing providers are
/// displayed as unavailable; the offline QR fixture remains usable everywhere.
pub fn install(providers: MediaSampleProviders) {
    PROVIDERS.with(|p| *p.borrow_mut() = Some(providers));
}
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Video,
    Camera,
    Qr,
}
struct State {
    mode: Mode,
    providers: Option<MediaSampleProviders>,
    budget: FrameBudget,
    video: Ref<MediaPlayerElement>,
    camera: Ref<CameraPreview>,
    qr_preview: Option<Ref<QrPreview>>,
    qr_image: Option<Ref<Image>>,
    status: Ref<TextBlock>,
    photo: Ref<Image>,
    photo_card: Ref<Border>,
    photo_pending: Cell<bool>,
    source: Ref<TextBox>,
    picked_file: RefCell<Option<Rc<dyn IStorageFile>>>,
    attached: Cell<bool>,
    epoch: Cell<u64>,
    clock: std::time::Instant,
    timer: RefCell<Option<Subscription>>,
    subscriptions: RefCell<Vec<MediaSubscription>>,
    gate: QrAnalysisGate,
    qr_source: Cell<Option<(u64, u64)>>,
}
impl State {
    fn status(&self, text: impl AsRef<str>) {
        self.status.set_text(Some(text.as_ref()));
    }
    fn stop(&self) {
        self.epoch.set(self.epoch.get() + 1);
        self.gate.stop();
        if let Some(preview) = &self.qr_preview {
            preview.set_detections(&[]);
        }
        self.qr_source.set(None);
        if let Some(timer) = self.timer.borrow_mut().take() {
            timer.dispose();
        }
        self.camera.stop();
        self.video.set_source_uri(None);
        self.video.set_media_player(None, None);
        self.picked_file.borrow_mut().take();
    }
    fn active(&self, epoch: u64) -> bool {
        self.attached.get() && self.epoch.get() == epoch
    }
    fn load(self: &Rc<Self>, bundled: bool) {
        if !self.attached.get() {
            return;
        }
        self.stop();
        let Some(providers) = self.providers.clone() else {
            self.status("Video is unavailable in this host.");
            return;
        };
        if !bundled {
            let value = self.source.text().unwrap_or_default();
            if value.trim().is_empty() {
                self.status("Browse for a media file or enter a path / supported media URL.");
                return;
            }
            self.video.set_source_uri(Some(value));
            self.status("Preparing media. Press Play when ready.");
            return;
        }
        self.load_source(
            providers,
            sample_source(),
            "Preparing bundled video. Playback starts with Play.",
            "Bundled video ready. Use Play to start and More playback controls for additional actions.",
        );
    }
    fn load_source(
        self: &Rc<Self>,
        providers: MediaSampleProviders,
        source: MediaSource,
        preparing: &str,
        ready: &str,
    ) {
        let epoch = self.epoch.get();
        let weak = Rc::downgrade(self);
        let view = self.video.downgrade();
        let budget = self.budget.clone();
        let ready_message = ready.to_owned();
        self.status(preparing);
        Dispatcher::ui_thread().spawn_local(async move {
            let result = async {
                let view = view.upgrade().ok_or_else(MediaError::cancelled)?;
                let visual = ElementComposition::get_element_visual(&view)
                    .ok_or_else(MediaError::cancelled)?;
                let interop = visual
                    .compositor()
                    .try_get_composition_gpu_interop()
                    .await
                    .ok_or_else(|| {
                        MediaError::new(
                            ferroui_media::MediaErrorKind::Unsupported,
                            "This renderer does not provide GPU media presentation.",
                        )
                    })?;
                if !weak.upgrade().is_some_and(|s| s.active(epoch)) {
                    return Err(MediaError::cancelled());
                }
                let (provider, importer) = (providers.video)(&*interop, budget)?;
                view.set_source(source, provider, importer).await
            }
            .await;
            if let Some(s) = weak.upgrade().filter(|s| s.active(epoch)) {
                match result {
                    Ok(()) => s.status(ready_message),
                    Err(e) => s.status(e.to_string()),
                }
            }
        });
    }
    fn browse_video(self: &Rc<Self>) {
        if !self.attached.get() {
            return;
        }
        let Some(providers) = self.providers.clone() else {
            self.status("Video is unavailable in this host.");
            return;
        };
        let Some(storage) = TopLevel::get_top_level(Some(&self.video)).map(|t| t.storage_provider())
        else {
            self.status("File picker is unavailable without an attached window.");
            return;
        };
        if !storage.can_open() {
            self.status("File picker is unavailable on this host.");
            return;
        }
        let types = video_file_types();
        let mut options = FilePickerOpenOptions::new();
        options.set_title(Some("Open media file".to_owned()));
        options.set_allow_multiple(false);
        options.set_suggested_file_type(types.first().cloned());
        options.set_file_type_filter(Some(types));
        let epoch = self.epoch.get();
        let weak = Rc::downgrade(self);
        let pending = storage.open_file_picker_async(options);
        Dispatcher::ui_thread().spawn_local(async move {
            let result = pending.await;
            let Some(state) = weak.upgrade().filter(|s| s.active(epoch)) else {
                return;
            };
            let files = match result {
                Ok(files) => files,
                Err(error) => {
                    state.status(format!("Could not open file picker: {error}"));
                    return;
                }
            };
            let Some(file) = files.into_iter().next() else {
                return;
            };
            state.open_picked_video(providers, file);
        });
    }
    fn open_picked_video(self: &Rc<Self>, providers: MediaSampleProviders, file: Rc<dyn IStorageFile>) {
        self.stop();
        let display_name = file.name();
        let storage_item: Rc<dyn IStorageItem> = file.clone();
        let local_path = storage_item.try_get_local_path();
        if let Some(path) = &local_path {
            self.source.set_text(Some(path));
        } else {
            self.source.set_text(Some(&display_name));
        }
        // Keep the security-scoped file handle alive until unloaded or detached.
        *self.picked_file.borrow_mut() = Some(file.clone());
        if let Some(path) = local_path {
            self.load_source(
                providers,
                MediaSource::File(PathBuf::from(path)),
                &format!("Preparing {display_name}…"),
                &format!("Loaded {display_name}. Press Play to start."),
            );
            return;
        }
        let uri = file.path();
        if let Some(url) = uri.as_url() {
            if matches!(url.scheme(), "content" | "http" | "https" | "file") {
                self.load_source(
                    providers,
                    MediaSource::Url(url.as_str().to_owned()),
                    &format!("Preparing {display_name}…"),
                    &format!("Loaded {display_name}. Press Play to start."),
                );
                return;
            }
        }
        let epoch = self.epoch.get();
        let weak = Rc::downgrade(self);
        self.status(format!("Reading {display_name}…"));
        Dispatcher::ui_thread().spawn_local(async move {
            let read_result = read_storage_file_capped(&*file, MAX_PICKED_VIDEO_BYTES).await;
            let Some(state) = weak.upgrade().filter(|s| s.active(epoch)) else {
                return;
            };
            match read_result {
                Ok(bytes) => {
                    let content_type = guess_media_content_type(&display_name).to_owned();
                    let source = MediaSource::Resource {
                        name: display_name.clone(),
                        content_type,
                        encoded: Arc::from(bytes),
                    };
                    state.load_source(
                        providers,
                        source,
                        &format!("Preparing {display_name}…"),
                        &format!("Loaded {display_name}. Press Play to start."),
                    );
                }
                Err(message) => state.status(message),
            }
        });
    }
    fn start_camera(self: &Rc<Self>, discover: bool) {
        if !self.attached.get() {
            return;
        }
        self.stop();
        let Some(providers) = self.providers.clone() else {
            self.status("Camera capture is unavailable in this host.");
            return;
        };
        let weak = Rc::downgrade(self);
        let epoch = self.epoch.get();
        self.status(if discover {
            "Discovering cameras; no hardware is acquired."
        } else {
            "Waiting for camera permission and capture."
        });
        Dispatcher::ui_thread().spawn_local(async move {
            let result = async {
                let s = weak
                    .upgrade()
                    .filter(|s| s.active(epoch))
                    .ok_or_else(cancelled)?;
                let visual =
                    ElementComposition::get_element_visual(&s.camera).ok_or_else(cancelled)?;
                let interop = visual
                    .compositor()
                    .try_get_composition_gpu_interop()
                    .await
                    .ok_or_else(|| {
                        CameraError::new(
                            ferroui_media_camera::CameraErrorKind::Unsupported,
                            "This renderer does not provide GPU camera presentation.",
                        )
                    })?;
                if !s.active(epoch) {
                    return Err(cancelled());
                }
                let (provider, importer) = (providers.camera)(&*interop, s.budget.clone())?;
                let capture = CameraCapture::new(provider, s.budget.clone());
                if discover {
                    let devices = capture.devices().await?;
                    if s.active(epoch) {
                        s.status(format!(
                            "{} camera(s); permission {:?}. {}",
                            devices.len(),
                            capture.permission(),
                            devices
                                .iter()
                                .map(|d| d.label.as_deref().unwrap_or("Unnamed camera"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                } else {
                    let mut options = ferroui_media_camera::CameraStartOptions::default();
                    options.enable_analysis = s.mode == Mode::Qr;
                    if std::env::var("FERROUI_SMOKE_MEDIA_SYNTHETIC_CAMERA").as_deref() != Ok("1") {
                        options.selection.format = Some(CameraFormat {
                            width: 640,
                            height: 480,
                            frames_per_second: 30.,
                        });
                    }
                    s.camera.start(capture, options, importer).await?;
                    if !s.active(epoch) {
                        return Err(cancelled());
                    }
                    if let Some(session) = s.camera.session() {
                        let settings = session.settings();
                        s.status(format!(
                            "{} × {} at {} fps; {:?}",
                            settings.format.width,
                            settings.format.height,
                            settings.format.frames_per_second,
                            settings.device.label
                        ));
                    }
                    if s.mode == Mode::Qr {
                        s.scan();
                    }
                }
                Ok(())
            }
            .await;
            if let Err(error) = result {
                if let Some(s) = weak.upgrade().filter(|s| s.active(epoch)) {
                    s.status(error.to_string());
                }
            }
        });
    }
    fn scan(self: &Rc<Self>) {
        let Some(recognize) = self.providers.as_ref().and_then(|p| p.qr.clone()) else {
            return;
        };
        let weak = Rc::downgrade(self);
        let epoch = self.epoch.get();
        *self.timer.borrow_mut() = Some(DispatcherTimer::run(
            move || {
                let Some(s) = weak.upgrade().filter(|s| s.active(epoch)) else {
                    return false;
                };
                let Some(frame) = s.camera.session().and_then(|v| v.frames().latest()) else {
                    return true;
                };
                let id = frame.metadata().identity;
                if s.qr_source.get() != Some((id.source, id.generation)) {
                    s.gate.activate(id.source, id.generation);
                    s.qr_source.set(Some((id.source, id.generation)));
                }
                if let Ok(analysis) = s.gate.begin(frame, s.clock.elapsed()) {
                    let pending = recognize(analysis);
                    let weak = weak.clone();
                    Dispatcher::ui_thread().spawn_local(async move {
                        let result = pending.await;
                        if let Some(s) = weak.upgrade().filter(|s| s.active(epoch)) {
                            match result {
                                Ok(values) => {
                                    if let Some(preview) = &s.qr_preview {
                                        preview.set_detections(&values);
                                    }
                                    if !values.is_empty() {
                                        s.status(format!("Last detected: {}", results_text(&values)));
                                    }
                                }
                                Err(QrError::StaleFrame | QrError::Cancelled | QrError::Busy) => {}
                                Err(e) => s.status(format!("QR analysis: {e:?}")),
                            }
                        }
                    });
                }
                true
            },
            Duration::from_millis(100),
            DispatcherPriority::BACKGROUND,
        ));
    }
    fn photo(self: &Rc<Self>) {
        let Some(session) = self.camera.session() else {
            self.status("Start the camera before taking a photo.");
            return;
        };
        if self.photo_pending.replace(true) {
            self.status("A photo capture is already pending.");
            return;
        }
        let pending = session.photo();
        let weak = Rc::downgrade(self);
        let epoch = self.epoch.get();
        Dispatcher::ui_thread().spawn_local(async move {
            let result = pending.await;
            if let Some(s) = weak.upgrade() {
                s.photo_pending.set(false);
            }
            if let Some(s) = weak.upgrade().filter(|s| s.active(epoch)) {
                match result {
                    Ok(photo) => {
                        match Bitmap::from_stream(&mut Cursor::new(photo.encoded.as_ref())) {
                            Ok(bitmap) => {
                                s.photo.set_source(Some(Rc::new(bitmap)));
                                s.photo.set_is_visible(true);
                                s.photo_card.set_is_visible(true);
                                s.status(format!(
                                    "Photo {} × {}, {} bytes, {:?}",
                                    photo.width,
                                    photo.height,
                                    photo.encoded.len(),
                                    photo.origin
                                ));
                            }
                            Err(e) => s.status(e.to_string()),
                        }
                    }
                    Err(e) => s.status(e.to_string()),
                }
            }
        });
    }
    fn decode(self: &Rc<Self>) {
        let bytes: Arc<[u8]> = Arc::from(include_bytes!("Assets/Media/qr-multiple.png").as_slice());
        if let (Some(image), Ok(bitmap)) = (
            &self.qr_image,
            Bitmap::from_stream(&mut Cursor::new(bytes.as_ref())),
        ) {
            image.set_source(Some(Rc::new(bitmap)));
        }
        self.decode_image_bytes(bytes, "the bundled QR image");
    }
    fn browse_qr_image(self: &Rc<Self>) {
        if !self.attached.get() {
            return;
        }
        let Some(storage) = TopLevel::get_top_level(Some(&self.camera)).map(|t| t.storage_provider())
        else {
            self.status("File picker is unavailable without an attached window.");
            return;
        };
        if !storage.can_open() {
            self.status("File picker is unavailable on this host.");
            return;
        }
        let types = image_file_types();
        let mut options = FilePickerOpenOptions::new();
        options.set_title(Some("Open QR image".to_owned()));
        options.set_allow_multiple(false);
        options.set_suggested_file_type(types.first().cloned());
        options.set_file_type_filter(Some(types));
        let epoch = self.epoch.get();
        let weak = Rc::downgrade(self);
        let pending = storage.open_file_picker_async(options);
        Dispatcher::ui_thread().spawn_local(async move {
            let result = pending.await;
            let Some(state) = weak.upgrade().filter(|s| s.active(epoch)) else {
                return;
            };
            let files = match result {
                Ok(files) => files,
                Err(error) => {
                    state.status(format!("Could not open file picker: {error}"));
                    return;
                }
            };
            let Some(file) = files.into_iter().next() else {
                return;
            };
            let name = file.name();
            state.status(format!("Reading {name}…"));
            match read_storage_file_capped(&*file, MAX_PICKED_QR_IMAGE_BYTES).await {
                Ok(bytes) => {
                    let Some(state) = weak.upgrade().filter(|s| s.active(epoch)) else {
                        return;
                    };
                    if let (Some(image), Ok(bitmap)) = (
                        &state.qr_image,
                        Bitmap::from_stream(&mut Cursor::new(bytes.as_slice())),
                    ) {
                        image.set_source(Some(Rc::new(bitmap)));
                    }
                    state.decode_image_bytes(Arc::from(bytes), &name);
                }
                Err(message) => {
                    if let Some(state) = weak.upgrade().filter(|s| s.active(epoch)) {
                        state.status(message);
                    }
                }
            }
        });
    }
    fn decode_image_bytes(self: &Rc<Self>, encoded: Arc<[u8]>, label: &str) {
        let Some(slot) = ImageAnalysisSlot::acquire() else {
            self.status("QR image analysis is already running.");
            return;
        };
        self.stop();
        let gate = self.gate.clone();
        let weak = Rc::downgrade(self);
        let epoch = self.epoch.get();
        self.status(format!("Decoding {label}…"));
        let result = Arc::new(Mutex::new(None));
        let output = result.clone();
        #[cfg(not(target_arch = "wasm32"))]
        if std::thread::Builder::new()
            .name("Catalog QR image".into())
            .spawn(move || {
                let _slot = slot;
                *output.lock().unwrap() = Some(decode_image_bytes_with_gate(&encoded, gate));
            })
            .is_err()
        {
            self.status("Could not start QR analysis.");
            return;
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _slot = slot;
            *output.lock().unwrap() = Some(decode_image_bytes_with_gate(&encoded, gate));
        }
        DispatcherTimer::run(
            move || {
                let Some(s) = weak.upgrade().filter(|s| s.active(epoch)) else {
                    return false;
                };
                let Some(result) = result.lock().unwrap().take() else {
                    return true;
                };
                match result {
                    Ok(values) if values.is_empty() => {
                        s.status("No QR codes detected in image.")
                    }
                    Ok(values) => s.status(format!(
                        "Decoded {} QR code(s): {}",
                        values.len(),
                        results_text(&values)
                    )),
                    Err(e) => s.status(format!("QR image: {e:?}")),
                }
                false
            },
            Duration::from_millis(25),
            DispatcherPriority::BACKGROUND,
        )
        .detach();
    }
}

fn video_file_types() -> Vec<Rc<FilePickerFileType>> {
    let media = FilePickerFileType::new(Some("Media files"))
        .with_patterns(&[
            "*.mp4", "*.m4v", "*.mov", "*.webm", "*.mkv", "*.avi", "*.mp3", "*.m4a", "*.wav",
            "*.ogg", "*.flac",
        ])
        .with_mime_types(&[
            "video/mp4",
            "video/quicktime",
            "video/webm",
            "video/x-matroska",
            "video/*",
            "audio/*",
        ])
        .with_apple_uniform_type_identifiers(&[
            "public.movie",
            "public.mpeg-4",
            "com.apple.quicktime-movie",
            "public.audio",
        ]);
    vec![media, FilePickerFileTypes::all()]
}

fn image_file_types() -> Vec<Rc<FilePickerFileType>> {
    vec![FilePickerFileTypes::image_all(), FilePickerFileTypes::all()]
}

fn guess_media_content_type(name: &str) -> &'static str {
    let ext = name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        _ => "application/octet-stream",
    }
}

async fn read_storage_file_capped(file: &dyn IStorageFile, max_bytes: u64) -> Result<Vec<u8>, String> {
    let stream = file
        .open_read_async()
        .await
        .map_err(|error| format!("Could not open file: {error}"))?;
    let mut bytes = Vec::new();
    stream
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read file: {error}"))?;
    if bytes.len() as u64 > max_bytes {
        return Err(format!(
            "Selected file exceeds the {} MiB in-memory limit.",
            max_bytes / (1024 * 1024)
        ));
    }
    Ok(bytes)
}

fn subtle_card(padding: Thickness) -> Ref<Border> {
    let card = Border::new();
    card.set_corner_radius(CornerRadius::uniform(8.));
    card.set_border_thickness(Thickness::uniform(1.));
    card.set_border_brush(Some(Rc::new(ImmutableSolidColorBrush::new(
        Color::from_argb(40, 128, 128, 128),
    ))));
    card.set_background(Some(Rc::new(ImmutableSolidColorBrush::new(
        Color::from_argb(14, 128, 128, 128),
    ))));
    card.set_padding(padding);
    card
}

fn preview_stage(child: Ref<Control>) -> Ref<Border> {
    let stage = Border::new();
    stage.set_corner_radius(CornerRadius::uniform(8.));
    stage.set_border_thickness(Thickness::uniform(1.));
    stage.set_border_brush(Some(Rc::new(ImmutableSolidColorBrush::new(
        Color::from_argb(56, 128, 128, 128),
    ))));
    stage.set_background(Some(Rc::new(ImmutableSolidColorBrush::new(
        Color::from_rgb(14, 14, 18),
    ))));
    stage.set_padding(Thickness::uniform(4.));
    stage.set_child(Some(child));
    stage
}

fn section_caption(text: &str) -> Ref<TextBlock> {
    let caption = TextBlock::new();
    caption.set_text(Some(text));
    caption.set_font_size(12.5);
    caption.set_font_weight(FontWeight::SemiBold);
    caption.set_opacity(0.78);
    caption
}

fn cancelled() -> CameraError {
    CameraError::new(
        ferroui_media_camera::CameraErrorKind::Cancelled,
        "Camera page detached",
    )
}
fn sample_source() -> MediaSource {
    // Keep encoded video out of WebAssembly and out of catalog asset prefetch.
    // HTMLMediaElement requests this same-origin file only after Load is chosen.
    #[cfg(target_arch = "wasm32")]
    {
        MediaSource::Url("./media/sintel-sample.mp4".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        MediaSource::Resource {
            name: "sintel-sample.mp4".into(),
            content_type: "video/mp4".into(),
            encoded: Arc::from(include_bytes!("Media/sintel-sample.mp4").as_slice()),
        }
    }
}
fn results_text(values: &[QrCandidate]) -> String {
    values
        .iter()
        .map(|v| v.text.clone().unwrap_or_else(|| "Binary QR payload".into()))
        .collect::<Vec<_>>()
        .join(" · ")
}
#[cfg(test)]
fn decode_fixture() -> Result<Vec<QrCandidate>, QrError> {
    decode_image_bytes_with_gate(
        include_bytes!("Assets/Media/qr-multiple.png"),
        QrAnalysisGate::new(Default::default()),
    )
}
static IMAGE_ANALYSIS_BUSY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
struct ImageAnalysisSlot;
impl ImageAnalysisSlot {
    fn acquire() -> Option<Self> {
        IMAGE_ANALYSIS_BUSY
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .ok()
            .map(|_| Self)
    }
}
impl Drop for ImageAnalysisSlot {
    fn drop(&mut self) {
        IMAGE_ANALYSIS_BUSY.store(false, std::sync::atomic::Ordering::Release);
    }
}
fn decode_image_bytes_with_gate(
    encoded: &[u8],
    gate: QrAnalysisGate,
) -> Result<Vec<QrCandidate>, QrError> {
    let image = image::load_from_memory(encoded)
        .map_err(|_| QrError::InvalidPlane)?
        .to_rgba8();
    let (width, height) = image.dimensions();
    let bytes = image.into_raw();
    let size = bytes.len() as u64;
    let id = ferroui_media::allocate_source_id();
    let budget = FrameBudget::new(Default::default());
    let frame = budget
        .lease(
            FrameMetadata {
                identity: FrameIdentity {
                    source: id,
                    generation: 1,
                    sequence: 1,
                },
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
                top_left_origin: true,
                timestamp: Duration::ZERO,
                device: None,
                device_generation: 1,
                planes: vec![FramePlane {
                    offset: 0,
                    stride: width as u64 * 4,
                    length: size,
                }],
                retained_bytes: size,
            },
            bytes,
        )
        .map_err(|_| QrError::InvalidPlane)?;
    gate.activate(id, 1);
    let analysis = gate.begin(frame, Duration::ZERO)?;
    ferroui_media_qr::decode(
        &analysis,
        ferroui_media_qr::AnalysisPlane {
            data: analysis
                .frame
                .resource::<Vec<u8>>()
                .ok_or(QrError::InvalidPlane)?,
            width,
            height,
            row_stride: width as usize * 4,
            pixel_stride: 4,
        },
    )
}
#[repr(C)]
struct MediaSamplePage {
    base: ContentPage,
    state: Rc<State>,
}
ferro_class!(MediaSamplePage:ContentPage);
ferro_class_info!(MediaSamplePage {});
ferro_impl_classes!(MediaSamplePage:FerroObjectImpl,StyledElementImpl,LayoutableImpl,InteractiveImpl,InputElementImpl,ControlImpl,TemplatedControlImpl,PageImpl);
#[ferroui_base::ferro_override]
impl VisualImpl for MediaSamplePage {
    fn on_attached_to_visual_tree(this: &Self, args: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, args);
        this.state.attached.set(true);
    }
    fn on_detached_from_visual_tree(this: &Self, args: &VisualTreeAttachmentEventArgs) {
        this.state.attached.set(false);
        this.state.stop();
        Self::parent_on_detached_from_visual_tree(this, args);
    }
}
impl Drop for State {
    fn drop(&mut self) {
        self.stop();
    }
}
pub fn video_page() -> Ref<Page> {
    page(Mode::Video)
}
pub fn camera_page() -> Ref<Page> {
    page(Mode::Camera)
}
pub fn qr_page() -> Ref<Page> {
    page(Mode::Qr)
}
fn page(mode: Mode) -> Ref<Page> {
    page_named(mode, None)
}
fn page_named(mode: Mode, control_name: Option<&str>) -> Ref<Page> {
    let providers = PROVIDERS.with(|p| p.borrow().clone());
    let qr_preview = (mode == Mode::Qr).then(QrPreview::new);
    let qr_image = (mode == Mode::Qr).then(Image::new);
    let camera = qr_preview
        .as_ref()
        .map_or_else(CameraPreview::new, |view| view.clone().upcast());
    let photo_card = subtle_card(Thickness::uniform(12.));
    photo_card.set_is_visible(false);
    let state = Rc::new(State {
        mode,
        providers,
        budget: FrameBudget::new(Default::default()),
        video: MediaPlayerElement::new(),
        camera,
        qr_preview,
        qr_image: qr_image.clone(),
        status: TextBlock::new(),
        photo: Image::new(),
        photo_card: photo_card.clone(),
        photo_pending: Cell::new(false),
        source: TextBox::new(),
        picked_file: RefCell::new(None),
        attached: Cell::new(false),
        epoch: Cell::new(0),
        clock: std::time::Instant::now(),
        timer: RefCell::new(None),
        subscriptions: RefCell::new(Vec::new()),
        gate: QrAnalysisGate::new(Default::default()),
        qr_source: Cell::new(None),
    });
    LAST_PAGE.with(|p| *p.borrow_mut() = Rc::downgrade(&state));
    let page = instantiate(MediaSamplePage {
        base: ContentPage::construct(),
        state: state.clone(),
    });
    let header = match mode {
        Mode::Video => "Video",
        Mode::Camera => "Camera",
        Mode::Qr => "QR codes",
    };
    page.set_header(Some(Rc::new(control_name.unwrap_or(header).to_owned())));
    let content = StackPanel::new();
    content.set_spacing(14.);
    content.set_margin(Thickness::new(24., 16., 24., 24.));
    content.set_max_width(960.);
    content.set_horizontal_alignment(HorizontalAlignment::Stretch);

    let description = TextBlock::new();
    description.set_text(Some(match mode {
        Mode::Video => "Play the bundled sample, browse for a local media file, or open a supported URL. Autoplay is off, and navigating away closes the player.",
        Mode::Camera => "Discover devices without acquiring a camera. Start requests consent; Stop or navigation releases capture. Captured photos stay in memory.",
        Mode::Qr => "Decode the bundled two-symbol fixture or pick an image file offline, or start live camera scanning where this host supports it.",
    }));
    description.set_text_wrapping(TextWrapping::Wrap);
    description.set_opacity(0.82);
    content.children().add(&description);

    state.status.set_text_wrapping(TextWrapping::Wrap);
    let status_card = subtle_card(Thickness::new(12., 8., 12., 8.));
    status_card.set_child(Some(state.status.clone().upcast()));
    content.children().add(&status_card);

    let actions = WrapPanel::new();
    actions.set_item_spacing(8.);
    actions.set_line_spacing(8.);
    let make_button = |label: &str, callback: fn(&Rc<State>)| {
        let button = Button::new();
        button.set_content(Some(Rc::new(label.to_owned())));
        AutomationProperties::set_name(&button, Some(label));
        let weak = Rc::downgrade(&state);
        button.click(move |_, _| {
            if let Some(state) = weak.upgrade() {
                callback(&state)
            }
        });
        button
    };
    let action = |label: &str, callback: fn(&Rc<State>)| {
        let button = make_button(label, callback);
        actions.children().add(&button);
        button
    };

    if mode == Mode::Video {
        if let Some(providers) = state.providers.clone() {
            let budget = state.budget.clone();
            state
                .video
                .set_provider_factory(Some(Rc::new(move |interop| {
                    (providers.video)(interop, budget.clone())
                })));
        }
        state.video.set_are_transport_controls_enabled(true);
        state
            .video
            .set_background(Some(Rc::new(ImmutableSolidColorBrush::new(
                Color::from_rgb(14, 14, 18),
            ))));
        state.video.set_height(360.);
        let placeholder = TextBlock::new();
        placeholder.set_foreground(Some(Rc::new(ImmutableSolidColorBrush::new(
            Color::from_rgb(190, 194, 204),
        ))));
        placeholder.set_horizontal_alignment(HorizontalAlignment::Center);
        placeholder.set_vertical_alignment(VerticalAlignment::Center);
        placeholder.set_text(Some("Load the bundled clip or browse for a local media file."));
        state.video.set_placeholder(Some(placeholder.upcast()));

        state
            .source
            .set_placeholder_text(Some("Browse for a media file or enter a path / supported URL"));
        AutomationProperties::set_name(&state.source, Some("Media file path or URL"));

        let source_row = Grid::new();
        source_row.set_column_spacing(8.);
        if let Ok(cols) = ColumnDefinitions::parse("*, Auto, Auto") {
            source_row.set_column_definitions(cols);
        }
        let browse_btn = make_button("Browse…", |s| s.browse_video());
        let open_btn = make_button("Open file or URL", |s| s.load(false));
        Grid::set_column(&state.source, 0);
        Grid::set_column(&browse_btn, 1);
        Grid::set_column(&open_btn, 2);
        source_row.children().add(&state.source);
        source_row.children().add(&browse_btn);
        source_row.children().add(&open_btn);
        content.children().add(&source_row);

        action("Load bundled video", |s| s.load(true));
        action("Unload video", |s| {
            s.stop();
            s.status("Video closed.")
        });
        action("Toggle fit / fill", |s| {
            s.video
                .set_stretch(if s.video.stretch() == Stretch::Uniform {
                    Stretch::UniformToFill
                } else {
                    Stretch::Uniform
                })
        });
        content.children().add(&actions);

        let weak = Rc::downgrade(&state);
        state
            .subscriptions
            .borrow_mut()
            .push(state.video.errors().subscribe(move |e| {
                if let Some(s) = weak.upgrade() {
                    s.status(e.to_string())
                }
            }));
        content.children().add(preview_stage(state.video.clone().upcast()));

        if let Some(name) = control_name {
            if name == "MediaTransportControls" {
                state.video.transport_controls().set_is_compact(true);
            }
            let options_card = subtle_card(Thickness::uniform(12.));
            let options_stack = StackPanel::new();
            options_stack.set_spacing(8.);
            options_stack.children().add(section_caption("Transport controls"));
            options_stack
                .children()
                .add(transport_options(state.video.transport_controls()));
            options_card.set_child(Some(options_stack.upcast()));
            content.children().add(&options_card);
        }

        let credit = TextBlock::new();
        credit.set_text(Some("Sintel trailer excerpt · Durian Open Movie Team · © Blender Foundation | durian.blender.org · CC BY 3.0 (creativecommons.org/licenses/by/3.0). Trimmed and re-encoded for this sample."));
        credit.set_text_wrapping(TextWrapping::Wrap);
        credit.set_font_size(11.5);
        credit.set_opacity(0.65);
        content.children().add(&credit);
        state.status("Choose media, then press Play.");
    } else {
        if let Some(providers) = state.providers.clone() {
            let budget = state.budget.clone();
            let factory: Rc<CameraProviderFactory> =
                Rc::new(move |interop| (providers.camera)(interop, budget.clone()));
            state.camera.set_provider_factory(Some(factory));
        }
        action("Discover cameras", |s| s.start_camera(true));
        let start = action(
            if mode == Mode::Qr {
                "Start scanning"
            } else {
                "Start camera"
            },
            |s| s.start_camera(false),
        );
        if mode == Mode::Qr
            && state
                .providers
                .as_ref()
                .and_then(|p| p.qr.as_ref())
                .is_none()
        {
            start.set_is_enabled(false);
        }
        action("Stop camera", |s| {
            s.stop();
            s.status("Camera stopped.")
        });
        if mode == Mode::Camera {
            action("Capture photo", |s| s.photo());
        }
        if mode == Mode::Qr {
            action("Decode bundled QR image", |s| s.decode());
            action("Open QR image…", |s| s.browse_qr_image());
        }
        content.children().add(&actions);

        state.camera.set_height(340.);
        content.children().add(preview_stage(state.camera.clone().upcast()));

        if mode == Mode::Camera {
            state.photo.set_height(220.);
            state.photo.set_stretch(Stretch::Uniform);
            state.photo.set_is_visible(false);
            let photo_stack = StackPanel::new();
            photo_stack.set_spacing(8.);
            photo_stack.children().add(section_caption("Captured photo"));
            photo_stack.children().add(&state.photo);
            state.photo_card.set_child(Some(photo_stack.upcast()));
            content.children().add(&state.photo_card);
        }
        if let Some(image) = &qr_image {
            image.set_height(180.);
            image.set_stretch(Stretch::Uniform);
            if let Ok(bitmap) = Bitmap::from_stream(&mut Cursor::new(include_bytes!(
                "Assets/Media/qr-multiple.png"
            ))) {
                image.set_source(Some(Rc::new(bitmap)));
            }
            let qr_card = subtle_card(Thickness::uniform(12.));
            let qr_stack = StackPanel::new();
            qr_stack.set_spacing(8.);
            qr_stack.children().add(section_caption("Offline QR image"));
            qr_stack.children().add(image);
            qr_card.set_child(Some(qr_stack.upcast()));
            content.children().add(&qr_card);
        }

        let weak = Rc::downgrade(&state);
        state
            .subscriptions
            .borrow_mut()
            .push(state.camera.errors().subscribe(move |e| {
                if let Some(s) = weak.upgrade() {
                    s.status(e.to_string())
                }
            }));
        state.status(if mode == Mode::Qr {
            "QR decoding is opt-in. Live scanning requires a supported camera provider."
        } else {
            "Camera stopped. Discovery does not request permission."
        });
    }
    let scroll = ScrollViewer::new();
    scroll.set_content(Some(Control::boxed(content)));
    page.set_content(Some(Control::boxed(scroll)));
    page.upcast()
}
#[cfg(test)]
mod tests {
    #[test]
    fn bundled_qr_image_decodes_two_independent_symbols() {
        let values = super::decode_fixture().unwrap();
        let mut payloads: Vec<_> = values.iter().map(|v| v.text.as_deref().unwrap()).collect();
        payloads.sort();
        assert_eq!(
            payloads,
            ["ferroui-native-qr-left", "ferroui-native-qr-right"]
        );
    }

    #[test]
    fn file_picker_filters_and_content_types_cover_media_and_images() {
        let video_filters = super::video_file_types();
        assert_eq!(video_filters.len(), 2);
        let patterns = video_filters[0].patterns().unwrap();
        assert!(patterns.iter().any(|p| p == "*.mp4"));
        assert!(patterns.iter().any(|p| p == "*.mov"));
        let image_filters = super::image_file_types();
        assert_eq!(image_filters.len(), 2);
        assert_eq!(super::guess_media_content_type("clip.MP4"), "video/mp4");
        assert_eq!(super::guess_media_content_type("sample.mov"), "video/quicktime");
        assert_eq!(super::guess_media_content_type("stream.webm"), "video/webm");
    }
}

pub(crate) fn register_types() {
    ferroui_base::TypeInfo::register(MediaSamplePage::TYPE);
}

/// Development-only actions used by the desktop's explicitly requested media smoke.
#[doc(hidden)]
pub fn smoke_on_frame_presented(
    callback: impl Fn(&FrameMetadata) + 'static,
) -> Option<MediaSubscription> {
    LAST_PAGE.with(|p| {
        let state = p.borrow().upgrade().filter(|s| s.attached.get())?;
        Some(state.video.presenter().frame_presented().subscribe(callback))
    })
}

#[doc(hidden)]
pub fn smoke_video_element() -> Option<Ref<MediaPlayerElement>> {
    LAST_PAGE.with(|page| {
        page.borrow()
            .upgrade()
            .filter(|page| page.attached.get() && page.mode == Mode::Video)
            .map(|page| page.video.clone())
    })
}

#[doc(hidden)]
pub fn smoke_load_video_uri(uri: &str) -> bool {
    LAST_PAGE.with(|page| {
        let Some(page) = page
            .borrow()
            .upgrade()
            .filter(|page| page.attached.get() && page.mode == Mode::Video)
        else {
            return false;
        };
        page.source.set_text(Some(uri));
        page.load(false);
        true
    })
}

#[doc(hidden)]
pub fn smoke_transport_item(path: &[&str]) -> bool {
    use ferroui_controls::{
        automation::peers::{ButtonAutomationPeer, MenuItemAutomationPeer},
        ItemCollection, MenuFlyout, MenuItem,
    };
    fn find(items: ItemCollection, label: &str) -> Option<Ref<MenuItem>> {
        (0..items.count())
            .filter_map(|index| Control::from_boxed(&items.get_at(index)?)?.cast::<MenuItem>())
            .find(|item| {
                item.header()
                    .and_then(|header| header.downcast_ref::<String>().cloned())
                    .as_deref()
                    == Some(label)
            })
    }
    let Some(view) = smoke_video_element() else {
        return false;
    };
    let transport = view.transport_controls();
    let part = |name: &str| {
        transport
            .get_visual_descendants()
            .find_map(|visual| visual.cast::<Button>().filter(|button| button.name().as_deref() == Some(name)))
    };
    // WinUI's template has a button for each action (and a menu for the rate and the tracks);
    // the 0.5.0 template has them in its MediaMore menu.
    let (button, path) = match path.split_first() {
        Some((&"Skip back 10 seconds", [])) if part("SkipBackwardButton").is_some() => {
            (part("SkipBackwardButton"), &[][..])
        }
        Some((&"Skip forward 30 seconds", [])) if part("SkipForwardButton").is_some() => {
            (part("SkipForwardButton"), &[][..])
        }
        Some((&("Zoom to fill" | "Fit video"), [])) if part("ZoomButton").is_some() => {
            (part("ZoomButton"), &[][..])
        }
        Some((&"Playback speed", rest)) if part("PlaybackRateButton").is_some() => {
            (part("PlaybackRateButton"), rest)
        }
        Some((&"Closed captions", rest)) if part("CCSelectionButton").is_some() => {
            (part("CCSelectionButton"), rest)
        }
        Some((&"Audio tracks", rest)) if part("AudioTracksSelectionButton").is_some() => {
            (part("AudioTracksSelectionButton"), rest)
        }
        _ => (part("MediaMore"), path),
    };
    let Some(button) = button else { return false };
    if path.is_empty() {
        return ButtonAutomationPeer::new(&button).invoke().is_ok();
    }
    let Some(menu) = button.flyout().and_then(|flyout| flyout.cast::<MenuFlyout>()) else {
        return false;
    };
    let result = (|| {
        ButtonAutomationPeer::new(&button).invoke().ok()?;
        let (last, parents) = path.split_last()?;
        let mut items = menu.items();
        for parent in parents {
            items = find(items, parent)?.items();
        }
        let item = find(items, last)?;
        MenuItemAutomationPeer::new(&item).invoke().ok()
    })();
    menu.hide();
    result.is_some()
}

#[doc(hidden)]
pub fn smoke_action(action: &str) -> bool {
    LAST_PAGE.with(|p| {
        let Some(s) = p.borrow().upgrade().filter(|s| s.attached.get()) else {
            return false;
        };
        match action {
            "load" => s.load(true),
            "discover" => s.start_camera(true),
            "start_camera" => s.start_camera(false),
            "decode" => s.decode(),
            "play" => {
                let Some(player) = s.video.media_player() else {
                    return false;
                };
                let mut options = player.options();
                options.muted = true;
                let _ = player.set_options(options);
                Dispatcher::ui_thread().spawn_local(async move {
                    let _ = player.play().await;
                });
            }
            _ => return false,
        }
        true
    })
}
#[doc(hidden)]
pub struct MediaSampleSnapshot {
    pub title: &'static str,
    pub attached: bool,
    pub status: String,
    pub budget: FrameBudget,
    pub playing: bool,
    pub paused: bool,
    pub frame: bool,
    pub camera_active: bool,
}
#[doc(hidden)]
pub fn smoke_snapshot() -> Option<MediaSampleSnapshot> {
    LAST_PAGE.with(|p| {
        p.borrow().upgrade().map(|s| {
            let player = s.video.media_player();
            let state = player.as_ref().map(|p| p.playback_session().state);
            MediaSampleSnapshot {
                title: match s.mode {
                    Mode::Video => "Video",
                    Mode::Camera => "Camera",
                    Mode::Qr => "QR codes",
                },
                attached: s.attached.get(),
                status: s.status.text().unwrap_or_default(),
                budget: s.budget.clone(),
                playing: state == Some(ferroui_media_video::MediaPlaybackState::Playing),
                paused: state == Some(ferroui_media_video::MediaPlaybackState::Paused),
                frame: player.is_some_and(|p| p.frames().latest().is_some())
                    || s.camera
                        .session()
                        .is_some_and(|c| c.frames().latest().is_some()),
                camera_active: s.camera.session().is_some(),
            }
        })
    })
}

#[doc(hidden)]
pub struct CaptureSmoke {
    pub control: Ref<CameraCaptureUI>,
    pub budget: FrameBudget,
    pub photo: Ref<Image>,
    pub movie_valid: Cell<bool>,
    pub error: Cell<Option<CameraErrorKind>>,
}

#[doc(hidden)]
pub fn smoke_capture() -> Option<Rc<CaptureSmoke>> {
    LAST_CAPTURE.with(|p| {
        p.borrow()
            .upgrade()
            .filter(|s| s.control.is_attached_to_visual_tree())
    })
}

#[doc(hidden)]
pub fn enable_capture_smoke() {
    CAPTURE_SMOKE.with(|enabled| enabled.set(true));
}

/// Dedicated control pages reuse the existing video demonstration and its one
/// player/presenter/transport graph. No additional decoder or polling is created.
pub fn media_player_element_page() -> Ref<Page> {
    video_control_page("MediaPlayerElement")
}
pub fn media_player_presenter_page() -> Ref<Page> {
    video_control_page("MediaPlayerPresenter")
}
pub fn media_transport_controls_page() -> Ref<Page> {
    video_control_page("MediaTransportControls")
}
fn video_control_page(name: &str) -> Ref<Page> {
    page_named(Mode::Video, Some(name))
}
fn transport_options(
    controls: Ref<ferroui_media_video_controls::MediaTransportControls>,
) -> Ref<WrapPanel> {
    let options = WrapPanel::new();
    options.set_item_spacing(14.);
    options.set_line_spacing(8.);
    for (label, initial, option) in [
        ("Compact transport", controls.is_compact(), 0),
        ("Show seek bar", true, 1),
        ("Show volume", true, 2),
        ("Show full window", true, 3),
        ("Show skip actions", true, 4),
        ("Show zoom", true, 5),
        ("Show playback speed", true, 6),
    ] {
        let check = ferroui_controls::CheckBox::new();
        check.set_content(Some(Rc::new(label.to_owned())));
        check.set_is_checked(Some(initial));
        let weak = controls.downgrade();
        let weak_check = check.downgrade();
        check.is_checked_changed(move |_, _| {
            if let (Some(controls), Some(check)) = (weak.upgrade(), weak_check.upgrade()) {
                let visible = check.is_checked() == Some(true);
                match option {
                    0 => controls.set_is_compact(visible),
                    1 => controls.set_is_seek_bar_visible(visible),
                    2 => {
                        controls.set_is_volume_button_visible(visible);
                        controls.set_is_volume_slider_visible(visible);
                    }
                    3 => controls.set_is_full_window_button_visible(visible),
                    4 => {
                        controls.set_is_skip_backward_button_visible(visible);
                        controls.set_is_skip_forward_button_visible(visible);
                    }
                    5 => controls.set_is_zoom_button_visible(visible),
                    _ => controls.set_is_playback_rate_button_visible(visible),
                }
            }
        });
        options.children().add(check);
    }
    options
}
pub fn camera_capture_ui_page() -> Ref<Page> {
    let page = ContentPage::new();
    page.set_header(Some(Rc::new("CameraCaptureUI".to_owned())));
    let capture = CameraCaptureUI::new();
    let budget = FrameBudget::new(Default::default());
    if let Some(providers) = PROVIDERS.with(|slot| slot.borrow().clone()) {
        let factory_budget = budget.clone();
        capture.set_provider_factory(
            Some(Rc::new(move |interop| {
                (providers.camera)(interop, factory_budget.clone())
            })),
            budget.clone(),
        );
    }
    let content = StackPanel::new();
    content.set_spacing(14.);
    content.set_margin(Thickness::new(24., 16., 24., 24.));
    content.set_max_width(960.);
    content.set_horizontal_alignment(HorizontalAlignment::Stretch);

    let description = TextBlock::new();
    description.set_text_wrapping(TextWrapping::Wrap);
    description.set_opacity(0.82);
    description.set_text(Some(
        "Start explicitly to request camera permission. Photos and silent video are owned encoded results. \
         Recording is enabled only on providers with a native recording profile (60 seconds / 256 MiB at most). \
         Stop or navigation cancels acquisition and rejects late results.",
    ));
    content.children().add(description);

    let capture_card = subtle_card(Thickness::uniform(12.));
    capture_card.set_child(Some(capture.clone().upcast()));
    content.children().add(&capture_card);

    let result = TextBlock::new();
    result.set_text_wrapping(TextWrapping::Wrap);
    result.set_text(Some("Camera idle. Press Start camera to begin."));
    let result_card = subtle_card(Thickness::new(12., 8., 12., 8.));
    result_card.set_child(Some(result.clone().upcast()));
    content.children().add(&result_card);

    let photo = Image::new();
    photo.set_height(220.);
    photo.set_stretch(Stretch::Uniform);
    let photo_card = subtle_card(Thickness::uniform(12.));
    let photo_stack = StackPanel::new();
    photo_stack.set_spacing(8.);
    photo_stack.children().add(section_caption("Captured photo"));
    photo_stack.children().add(&photo);
    photo_card.set_child(Some(photo_stack.upcast()));
    photo_card.set_is_visible(false);

    let weak_photo = photo.downgrade();
    let weak_photo_card = photo_card.downgrade();
    let weak_result = result.downgrade();
    let subscription = capture.completed().subscribe(move |value| {
        if let Some(result) = weak_result.upgrade() {
            match value {
                CameraCaptureResult::Photo(value) => {
                    match Bitmap::from_stream(&mut Cursor::new(value.encoded.as_ref())) {
                        Ok(bitmap) => {
                            if let Some(photo) = weak_photo.upgrade() {
                                photo.set_source(Some(Rc::new(bitmap)));
                            }
                            if let Some(card) = weak_photo_card.upgrade() {
                                card.set_is_visible(true);
                            }
                            result.set_text(Some(&format!(
                                "{} × {} photo ({:?})",
                                value.width, value.height, value.origin
                            )));
                        }
                        Err(error) => result.set_text(Some(&error.to_string())),
                    }
                }
                CameraCaptureResult::Video(value) => result.set_text(Some(&format!(
                    "{} × {} video, {:.2} seconds, {} bytes",
                    value.width,
                    value.height,
                    value.duration.as_secs_f64(),
                    value.encoded.len()
                ))),
            }
        }
    });
    page.detached_from_visual_tree(move |_| {
        let _ = &subscription;
    })
    .detach();
    if CAPTURE_SMOKE.with(Cell::get) || std::env::var("FERROUI_SMOKE_MEDIA").as_deref() == Ok("1") {
        let smoke = Rc::new(CaptureSmoke {
            control: capture.clone(),
            budget,
            photo: photo.clone(),
            movie_valid: Cell::new(false),
            error: Cell::new(None),
        });
        LAST_CAPTURE.with(|last| last.replace(Rc::downgrade(&smoke)));
        let weak = Rc::downgrade(&smoke);
        let completed = capture.completed().subscribe(move |result| {
            if let (Some(smoke), CameraCaptureResult::Video(video)) = (weak.upgrade(), result) {
                smoke.movie_valid.set(
                    video.content_type == "video/mp4"
                        && video.encoded.get(4..8) == Some(b"ftyp")
                        && video.width > 0
                        && video.height > 0
                        && !video.duration.is_zero(),
                );
            }
        });
        let weak = Rc::downgrade(&smoke);
        let errors = capture.errors().subscribe(move |error| {
            if let Some(smoke) = weak.upgrade() {
                smoke.error.set(Some(error.kind));
            }
        });
        page.detached_from_visual_tree(move |_| {
            let _ = (&smoke, &completed, &errors);
        })
        .detach();
    }
    content.children().add(&photo_card);
    let scroll = ScrollViewer::new();
    scroll.set_content(Some(Control::boxed(content)));
    page.set_content(Some(Control::boxed(scroll)));
    page.upcast()
}
