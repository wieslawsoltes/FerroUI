//! The frames of the page on Android, for the `GpuSurface` and `Offscreen` modes (#1754).
//!
//! The web view stays attached to the window in a `FrameHost` (Java) that draws nothing on the
//! screen: each of its draws goes into the hardware canvas of a GPU `Surface`.
//!
//! Two GPU-only paths are supported (never CPU readback):
//! 1. **Zero-copy `AHardwareBuffer` (preferred, API 29+):** `HardwareBufferFrames` (`ImageReader`
//!    with `USAGE_GPU_SAMPLED_IMAGE | USAGE_GPU_COLOR_OUTPUT`) produces an `AHardwareBuffer*` per
//!    frame, leased to the compositor and imported directly via `EGL_ANDROID_image_native_buffer`
//!    (Skia Ganesh GLES, Vello GLES, ProGPU GLES) or
//!    `VK_ANDROID_external_memory_android_hardware_buffer` (Skia Ganesh Vulkan, Skia Graphite Vulkan).
//! 2. **Shared GLES texture fallback (`SurfaceTexture` + `SHARED_GL_TEXTURE`):** Used on Android
//!    API 26–28 or any driver lacking `AHardwareBuffer` external-image import when the renderer
//!    exposes a shared native GL context (`NativeGlFrameProducer` + `AndroidFrameStream`).

use super::android_input::{
    button_state, insert_text_script, key_code, meta_state, page_size, pointer_device, pointer_kind,
};
use crate::frames::{IWebViewFrameProducer, WebViewKeyEvent, WebViewPointerEvent, WebViewViewport};
use ferroui_android::interop::java::{call_boolean, call_void, JavaObject, JavaValue};
use ferroui_base::logging::{LogEventLevel, Logger};
use ferroui_base::platform::{IPlatformGraphics, KnownPlatformGraphicsExternalImageHandleTypes};
use ferroui_base::reactive::{IDisposable, Subscription};
use ferroui_base::rendering::composition::frames::{
    DeviceIdentity, FrameBudget, FrameBudgetLimits, FrameLease, FrameMailbox,
};
use ferroui_base::rendering::composition::{Compositor, ICompositionGpuInterop, RenderContextState};
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_media::{MediaError, MediaErrorKind};
use ferroui_media_android::{
    AndroidFrameStream, AndroidHardwareBufferFrame, AndroidHardwareBufferImporter,
    AndroidHardwareBufferSource, AndroidSurfaceSource, NativeGlFrameProducer,
    NativeGlTextureImporter,
};
use ferroui_media_controls::{ImportedTextureFrame, TextureFrameImporter};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

/// The source number of the frames of web views in the frame identities.
const SOURCE: u64 = 0x5745_4256; // "WEBV"

/// The interval of the polls of the surface after a draw, until its image is acquired/converted.
const POLL: Duration = Duration::from_millis(8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FramePath {
    HardwareBuffer,
    SharedGlTexture,
}

fn select_frame_path(interop: &dyn ICompositionGpuInterop) -> Option<FramePath> {
    let supported = interop.supported_image_handle_types();
    let force_gl = std::env::var("FERROUI_WEBVIEW_ANDROID_PATH")
        .is_ok_and(|value| value.trim().eq_ignore_ascii_case("gl"));
    if !force_gl
        && AndroidHardwareBufferSource::is_supported()
        && supported
            .iter()
            .any(|handle| handle == KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER)
    {
        return Some(FramePath::HardwareBuffer);
    }
    if imports_shared_gl_textures(interop, &supported) {
        return Some(FramePath::SharedGlTexture);
    }
    None
}

fn imports_shared_gl_textures(interop: &dyn ICompositionGpuInterop, supported: &[String]) -> bool {
    interop.shared_context_id().is_some_and(|context| context >= (1 << 32))
        && supported
            .iter()
            .any(|handle| handle == KnownPlatformGraphicsExternalImageHandleTypes::SHARED_GL_TEXTURE)
}

fn interop_device_identity(interop: &dyn ICompositionGpuInterop) -> Option<DeviceIdentity> {
    interop
        .device_luid()
        .map(DeviceIdentity::Luid)
        .or_else(|| interop.device_uuid().map(DeviceIdentity::Uuid))
        .or_else(|| interop.shared_context_id().map(DeviceIdentity::Context))
}

fn log_warning(message: &str) {
    if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "WebView") {
        logger.log(None, message);
    }
}

/// Whether the renderer of the window can import WebView frames without CPU readback.
///
/// Before the first compositor frame finishes, `try_get_composition_gpu_interop()` is pending;
/// in that window we report supported whenever GPU platform graphics (EGL or Vulkan) are
/// registered so startup-created controls do not permanently downgrade to `Embedded`.
pub(super) fn frames_supported() -> bool {
    let Some(compositor) = FerroLocator::current().get_service::<Compositor>() else {
        return false;
    };
    let mut interop = compositor.try_get_composition_gpu_interop();
    match interop.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(Some(interop)) => select_frame_path(&*interop).is_some(),
        Poll::Ready(None) => false,
        Poll::Pending => FerroLocator::current()
            .get_service::<Arc<dyn IPlatformGraphics>>()
            .is_some(),
    }
}

/// Active GPU transport behind [`AndroidFrames`].
enum FrameTransport {
    HardwareBuffer {
        source: AndroidHardwareBufferSource,
        device: Option<DeviceIdentity>,
        device_generation: u64,
        generation: u64,
    },
    SharedGl {
        source: AndroidSurfaceSource,
        stream: AndroidFrameStream,
        buffer_size: (u32, u32),
    },
}

/// Unified importer accepting both zero-copy `AHardwareBuffer` frames and `SHARED_GL_TEXTURE` frames.
struct AndroidWebViewImporter;

impl TextureFrameImporter for AndroidWebViewImporter {
    fn import(
        &self,
        interop: &dyn ICompositionGpuInterop,
        frame: &FrameLease,
    ) -> Result<ImportedTextureFrame, MediaError> {
        if frame.resource::<AndroidHardwareBufferFrame>().is_some() {
            AndroidHardwareBufferImporter.import(interop, frame)
        } else {
            NativeGlTextureImporter.import(interop, frame)
        }
    }
}

/// The frames of one Android WebView engine.
pub(super) struct AndroidFrames {
    /// The Java `WebViewEngine`, whose frame host draws the page.
    java: JavaObject,
    mailbox: Arc<FrameMailbox>,
    budget: FrameBudget,
    /// Active frame transport (recreated automatically if the GPU render context is recreated).
    transport: RefCell<Option<FrameTransport>>,
    viewport: Cell<Option<WebViewViewport>>,
    active: Cell<bool>,
    closed: Cell<bool>,
    generation: Cell<u64>,
    setup_epoch: Cell<u64>,
    poll: RefCell<Option<Subscription>>,
    context_sub: RefCell<Option<Rc<dyn IDisposable>>>,
    this: Weak<AndroidFrames>,
}

impl AndroidFrames {
    /// Creates the frame producer for `java`; attaches the GPU surface once the compositor interop
    /// is ready and recovers automatically across GPU render-context recreation.
    pub(super) fn new(java: JavaObject) -> Rc<Self> {
        let frames = Rc::new_cyclic(|this| Self {
            java,
            mailbox: Arc::new(FrameMailbox::new(SOURCE, 1)),
            budget: FrameBudget::new(FrameBudgetLimits::default()),
            transport: RefCell::new(None),
            viewport: Cell::new(None),
            active: Cell::new(false),
            closed: Cell::new(false),
            generation: Cell::new(1),
            setup_epoch: Cell::new(0),
            poll: RefCell::new(None),
            context_sub: RefCell::new(None),
            this: this.clone(),
        });

        if let Some(compositor) = FerroLocator::current().get_service::<Compositor>() {
            let weak = Rc::downgrade(&frames);
            let sub = compositor.render_context_changed(move |state| {
                let Some(frames) = weak.upgrade() else { return };
                frames.on_render_context_changed(state);
            });
            *frames.context_sub.borrow_mut() = Some(sub);
        }

        frames.start_setup();
        frames
    }

    fn on_render_context_changed(&self, state: RenderContextState) {
        if self.closed.get() {
            return;
        }
        match state {
            RenderContextState::Lost => {
                self.teardown_transport();
            }
            RenderContextState::Created => {
                self.teardown_transport();
                let next_gen = self.generation.get().saturating_add(1);
                self.generation.set(next_gen);
                let _ = self.mailbox.replace_generation(next_gen);
                self.start_setup();
            }
        }
    }

    fn teardown_transport(&self) {
        self.poll.borrow_mut().take();
        self.setup_epoch.set(self.setup_epoch.get().saturating_add(1));
        call_void(&self.java, "setFrameSurface", "(Landroid/view/Surface;)V", &[JavaValue::Object(None)]);
        if let Some(transport) = self.transport.borrow_mut().take() {
            match transport {
                FrameTransport::HardwareBuffer { source, .. } => source.close(),
                FrameTransport::SharedGl { stream, .. } => stream.stop(),
            }
        }
        self.mailbox.clear();
    }

    fn start_setup(&self) {
        if self.closed.get() {
            return;
        }
        let epoch = self.setup_epoch.get().saturating_add(1);
        self.setup_epoch.set(epoch);
        let generation = self.generation.get();
        let weak = self.this.clone();
        Dispatcher::ui_thread().spawn_local(async move {
            let Some(compositor) = FerroLocator::current().get_service::<Compositor>() else {
                log_warning("Android WebView frames unavailable: no Compositor service");
                return;
            };
            let Some(interop) = compositor.try_get_composition_gpu_interop().await else {
                log_warning("Android WebView frames unavailable: renderer provides no GPU interop");
                return;
            };
            let Some(frames) = weak.upgrade() else { return };
            if frames.closed.get() || frames.setup_epoch.get() != epoch {
                return;
            }
            let Some(path) = select_frame_path(&*interop) else {
                log_warning(&format!(
                    "Android WebView frames unavailable: renderer handles {:?} lack AHardwareBuffer and SharedGlTexture",
                    interop.supported_image_handle_types()
                ));
                return;
            };
            match path {
                FramePath::HardwareBuffer => {
                    let (width, height) = frames.current_page_size();
                    let source = match AndroidHardwareBufferSource::create(width, height) {
                        Ok(source) => source,
                        Err(error) => {
                            log_warning(&format!("Android WebView AHardwareBuffer source failed: {error}"));
                            return;
                        }
                    };
                    let surface = match source.surface() {
                        Ok(surface) => surface,
                        Err(error) => {
                            log_warning(&format!("Android WebView AHardwareBuffer surface failed: {error}"));
                            source.close();
                            return;
                        }
                    };
                    let device = interop_device_identity(&*interop);
                    let device_generation = interop.shared_context_generation();
                    *frames.transport.borrow_mut() = Some(FrameTransport::HardwareBuffer {
                        source,
                        device,
                        device_generation,
                        generation,
                    });
                    call_void(
                        &frames.java,
                        "setFrameSurface",
                        "(Landroid/view/Surface;)V",
                        &[JavaValue::Object(Some(&surface))],
                    );
                    if frames.active.get() {
                        call_void(&frames.java, "invalidateFrames", "()V", &[]);
                        frames.schedule_poll();
                    }
                }
                FramePath::SharedGlTexture => {
                    let budget = frames.budget.clone();
                    let producer = match NativeGlFrameProducer::from_interop(&*interop, budget) {
                        Ok(producer) => producer,
                        Err(error) => {
                            log_warning(&format!("Android WebView NativeGlFrameProducer failed: {error}"));
                            return;
                        }
                    };
                    let source = match AndroidSurfaceSource::create(&producer).await {
                        Ok(source) => source,
                        Err(error) => {
                            log_warning(&format!("Android WebView SurfaceTexture source failed: {error}"));
                            return;
                        }
                    };
                    let Some(frames) = weak.upgrade() else { return };
                    if frames.closed.get() || frames.setup_epoch.get() != epoch {
                        return;
                    }
                    let surface = match source.surface() {
                        Ok(surface) => surface,
                        Err(error) => {
                            log_warning(&format!("Android WebView SurfaceTexture surface failed: {error}"));
                            return;
                        }
                    };
                    let (width, height) = frames.current_page_size();
                    set_surface_texture_size(&source, width, height);
                    let stream = AndroidFrameStream::new(producer, source.clone(), SOURCE, generation);
                    *frames.transport.borrow_mut() = Some(FrameTransport::SharedGl {
                        source,
                        stream,
                        buffer_size: (width, height),
                    });
                    call_void(
                        &frames.java,
                        "setFrameSurface",
                        "(Landroid/view/Surface;)V",
                        &[JavaValue::Object(Some(&surface))],
                    );
                    if frames.active.get() {
                        call_void(&frames.java, "invalidateFrames", "()V", &[]);
                        frames.schedule_poll();
                    }
                }
            }
        });
    }

    fn current_page_size(&self) -> (u32, u32) {
        let Some(viewport) = self.viewport.get() else {
            return (1, 1);
        };
        let (w, h) = page_size(viewport.size.width.max(0) as u32, viewport.size.height.max(0) as u32);
        (w.max(1) as u32, h.max(1) as u32)
    }

    /// The Java host drew the page into the surface: its image is acquired/converted on the next polls.
    pub(super) fn drawn(&self) {
        self.schedule_poll();
    }

    /// Resumes frame rendering after the host Activity returns to foreground.
    pub(super) fn resume(&self) {
        if self.closed.get() || !self.active.get() {
            return;
        }
        call_void(&self.java, "invalidateFrames", "()V", &[]);
        self.schedule_poll();
    }

    /// Releases all Java/NDK frame resources and compositor subscriptions.
    pub(super) fn close(&self) {
        if self.closed.replace(true) {
            return;
        }
        self.active.set(false);
        if let Some(sub) = self.context_sub.borrow_mut().take() {
            sub.dispose();
        }
        self.teardown_transport();
    }

    fn schedule_poll(&self) {
        if self.closed.get() || !self.active.get() || self.poll.borrow().is_some() {
            return;
        }
        let this = self.this.clone();
        let timer = DispatcherTimer::run_once(
            move || {
                if let Some(frames) = this.upgrade() {
                    frames.poll.borrow_mut().take();
                    frames.pump();
                }
            },
            POLL,
            DispatcherPriority::RENDER,
        );
        *self.poll.borrow_mut() = Some(timer);
    }

    /// Acquires or converts the latest GPU frame, publishes it, and polls again while pending work exists.
    fn pump(&self) {
        if self.closed.get() || !self.active.get() {
            return;
        }
        let Some(_viewport) = self.viewport.get() else { return };
        let (frame, has_work) = {
            let transport = self.transport.borrow();
            let Some(transport) = transport.as_ref() else { return };
            match transport {
                FrameTransport::HardwareBuffer { source, device, device_generation, generation } => {
                    let lease = if source.pending() {
                        source.acquire_latest(&self.budget, SOURCE, *generation, device.clone(), *device_generation)
                    } else {
                        Ok(None)
                    };
                    (lease, source.pending())
                }
                FrameTransport::SharedGl { stream, buffer_size, .. } => {
                    let (width, height) = *buffer_size;
                    (stream.take_frame(width, height), stream.has_pending_frame_work())
                }
            }
        };
        match frame {
            Ok(Some(lease)) => {
                if self.active.get() && !self.closed.get() {
                    let _ = self.mailbox.publish(lease);
                }
            }
            Ok(None) => {}
            Err(error) if error.kind != MediaErrorKind::Unsupported => {
                log_warning(&format!("Android WebView frame acquire failed: {error}"));
            }
            Err(error) => {
                log_warning(&format!("Android WebView frame unsupported: {error}"));
            }
        }
        if has_work {
            self.schedule_poll();
        }
    }
}

impl Drop for AndroidFrames {
    fn drop(&mut self) {
        self.close();
    }
}

fn set_surface_texture_size(source: &AndroidSurfaceSource, width: u32, height: u32) {
    call_void(
        &source.java(),
        "setSize",
        "(II)V",
        &[JavaValue::Int(width.max(1) as i32), JavaValue::Int(height.max(1) as i32)],
    );
}

impl IWebViewFrameProducer for AndroidFrames {
    fn frames(&self) -> Arc<FrameMailbox> {
        self.mailbox.clone()
    }

    fn importer(&self) -> Rc<dyn TextureFrameImporter> {
        Rc::new(AndroidWebViewImporter)
    }

    fn resize(&self, viewport: WebViewViewport) {
        if self.viewport.replace(Some(viewport)) == Some(viewport) {
            return;
        }
        let (width, height) = self.current_page_size();
        let mut new_ahb_surface: Option<JavaObject> = None;
        if let Some(transport) = self.transport.borrow_mut().as_mut() {
            match transport {
                FrameTransport::HardwareBuffer { source, .. } => {
                    match source.set_size(width, height) {
                        Ok(surface) => new_ahb_surface = surface,
                        Err(error) => log_warning(&format!("Android WebView AHB resize failed: {error}")),
                    }
                }
                FrameTransport::SharedGl { source, stream, buffer_size } => {
                    if *buffer_size != (width, height) {
                        *buffer_size = (width, height);
                        stream.clear();
                        set_surface_texture_size(source, width, height);
                    }
                }
            }
        }
        if let Some(surface) = new_ahb_surface {
            call_void(
                &self.java,
                "setFrameSurface",
                "(Landroid/view/Surface;)V",
                &[JavaValue::Object(Some(&surface))],
            );
        }
        call_void(
            &self.java,
            "setPageSize",
            "(II)V",
            &[JavaValue::Int(width as i32), JavaValue::Int(height as i32)],
        );
    }

    fn set_active(&self, active: bool) {
        if self.closed.get() || self.active.replace(active) == active {
            return;
        }
        call_void(&self.java, "setFramesActive", "(Z)V", &[JavaValue::Boolean(active)]);
        if active {
            self.schedule_poll();
        } else {
            self.poll.borrow_mut().take();
            if let Some(FrameTransport::SharedGl { stream, .. }) = self.transport.borrow().as_ref() {
                stream.clear();
            }
            self.mailbox.clear();
        }
    }

    fn pointer_input(&self, event: &WebViewPointerEvent) -> bool {
        let scale = self.viewport.get().map_or(1.0, |viewport| viewport.scale);
        call_boolean(
            &self.java,
            "framePointer",
            "(IIFFIFFFI)Z",
            &[
                JavaValue::Int(pointer_kind(event.kind)),
                JavaValue::Int(pointer_device(event.pointer_type)),
                JavaValue::Float((event.position.x * scale) as f32),
                JavaValue::Float((event.position.y * scale) as f32),
                JavaValue::Int(button_state(event)),
                JavaValue::Float(event.wheel_delta.x as f32),
                JavaValue::Float(event.wheel_delta.y as f32),
                JavaValue::Float(event.pressure),
                JavaValue::Int(meta_state(event.modifiers)),
            ],
        )
    }

    fn key_input(&self, event: &WebViewKeyEvent) -> bool {
        let Some(code) = key_code(event.key) else { return false };
        call_boolean(
            &self.java,
            "frameKey",
            "(ZII)Z",
            &[
                JavaValue::Boolean(event.is_down),
                JavaValue::Int(code),
                JavaValue::Int(meta_state(event.modifiers)),
            ],
        )
    }

    fn text_input(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        let script = insert_text_script(text);
        call_void(&self.java, "evaluate", "(Ljava/lang/String;)V", &[JavaValue::String(&script)]);
    }

    /// The composition is not shown in the page: the text arrives when it is committed.
    fn set_composition(&self, _text: Option<&str>, _cursor: Option<i32>) {}

    fn focus_changed(&self, focused: bool) {
        call_void(&self.java, "frameFocus", "(Z)V", &[JavaValue::Boolean(focused)]);
    }
}
