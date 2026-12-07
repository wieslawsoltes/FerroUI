//! The frames of the page on Android, for the `GpuSurface` and `Offscreen` modes (#1754).
//!
//! The web view stays attached to the window in a `FrameHost` (Java) that draws nothing on the
//! screen: each of its draws goes into the hardware canvas of the `Surface` of a `SurfaceTexture`
//! of ferroui-media-android (`AndroidSurfaceSource`). The latched image is converted on the render
//! thread of the window into a shared GLES texture (`AndroidFrameStream`, an external texture
//! drawn into immutable RGBA storage, no readback), published as a leased frame in the mailbox of
//! the control and imported by the GL renderer of the window (`NativeGlTextureImporter`). The
//! frame path therefore needs a renderer with a shared GL context (Skia on GLES); elsewhere the
//! engine reports only `Embedded`.

use super::android_input::{
    button_state, insert_text_script, key_code, meta_state, page_size, pointer_device, pointer_kind,
};
use crate::frames::{IWebViewFrameProducer, WebViewKeyEvent, WebViewPointerEvent, WebViewViewport};
use ferroui_android::interop::java::{call_boolean, call_void, JavaObject, JavaValue};
use ferroui_base::platform::KnownPlatformGraphicsExternalImageHandleTypes;
use ferroui_base::reactive::Subscription;
use ferroui_base::rendering::composition::frames::{FrameBudget, FrameBudgetLimits, FrameMailbox};
use ferroui_base::rendering::composition::{Compositor, ICompositionGpuInterop};
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_media_android::{
    AndroidFrameStream, AndroidSurfaceSource, NativeGlFrameProducer, NativeGlTextureImporter,
};
use ferroui_media_controls::TextureFrameImporter;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

/// The source number of the frames of web views in the frame identities.
const SOURCE: u64 = 0x5745_4256; // "WEBV"

/// The interval of the polls of the surface after a draw, until its image is converted.
const POLL: Duration = Duration::from_millis(8);

/// Whether the renderer of the window imports the frames: a native GL context shared with the
/// producers and the shared GL texture handle. Asked of the interop the compositor has already
/// made; before the first frame of the window it is not known, and the engine stays embedded.
pub(super) fn frames_supported() -> bool {
    let Some(compositor) = FerroLocator::current().get_service::<Compositor>() else {
        return false;
    };
    let mut interop = compositor.try_get_composition_gpu_interop();
    match interop.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(Some(interop)) => imports_shared_gl_textures(&*interop),
        _ => false,
    }
}

fn imports_shared_gl_textures(interop: &dyn ICompositionGpuInterop) -> bool {
    interop.shared_context_id().is_some_and(|context| context >= (1 << 32))
        && interop
            .supported_image_handle_types()
            .iter()
            .any(|handle| handle == KnownPlatformGraphicsExternalImageHandleTypes::SHARED_GL_TEXTURE)
}

/// The frames of one engine.
pub(super) struct AndroidFrames {
    /// The Java `WebViewEngine`, whose frame host draws the page.
    java: JavaObject,
    mailbox: Arc<FrameMailbox>,
    budget: FrameBudget,
    /// The surface source and its conversion into frames, once the GL producer is made.
    source: RefCell<Option<AndroidSurfaceSource>>,
    stream: RefCell<Option<AndroidFrameStream>>,
    viewport: Cell<Option<WebViewViewport>>,
    active: Cell<bool>,
    poll: RefCell<Option<Subscription>>,
    this: Weak<AndroidFrames>,
}

impl AndroidFrames {
    /// The frames of the engine `java`; the GL producer and the surface are made on the UI thread
    /// once the compositor gives its interop.
    pub(super) fn new(java: JavaObject) -> Rc<Self> {
        let frames = Rc::new_cyclic(|this| Self {
            java,
            mailbox: Arc::new(FrameMailbox::new(SOURCE, 1)),
            budget: FrameBudget::new(FrameBudgetLimits::default()),
            source: RefCell::new(None),
            stream: RefCell::new(None),
            viewport: Cell::new(None),
            active: Cell::new(false),
            poll: RefCell::new(None),
            this: this.clone(),
        });
        let weak = Rc::downgrade(&frames);
        Dispatcher::ui_thread().spawn_local(async move {
            let Some(compositor) = FerroLocator::current().get_service::<Compositor>() else { return };
            let Some(interop) = compositor.try_get_composition_gpu_interop().await else { return };
            let Some(budget) = weak.upgrade().map(|frames| frames.budget.clone()) else { return };
            let Ok(producer) = NativeGlFrameProducer::from_interop(&*interop, budget) else { return };
            let Ok(source) = AndroidSurfaceSource::create(&producer).await else { return };
            let Some(frames) = weak.upgrade() else { return };
            let Ok(surface) = source.surface() else { return };
            if let Some(viewport) = frames.viewport.get() {
                set_buffer_size(&source, viewport);
            }
            let stream = AndroidFrameStream::new(producer, source.clone(), SOURCE, 1);
            *frames.stream.borrow_mut() = Some(stream);
            *frames.source.borrow_mut() = Some(source);
            call_void(
                &frames.java,
                "setFrameSurface",
                "(Landroid/view/Surface;)V",
                &[JavaValue::Object(Some(&surface))],
            );
            frames.schedule_poll();
        });
        frames
    }

    /// The Java host drew the page into the surface: its image is converted on the next polls.
    pub(super) fn drawn(&self) {
        self.schedule_poll();
    }

    fn schedule_poll(&self) {
        if !self.active.get() || self.poll.borrow().is_some() {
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

    /// Takes the converted image of the surface, publishes it, and polls again while the surface
    /// has work.
    fn pump(&self) {
        let Some(viewport) = self.viewport.get() else { return };
        let (width, height) = page_size(viewport.size.width.max(0) as u32, viewport.size.height.max(0) as u32);
        let (frame, has_work) = {
            let stream = self.stream.borrow();
            let Some(stream) = stream.as_ref() else { return };
            (stream.take_frame(width as u32, height as u32), stream.has_pending_frame_work())
        };
        if let Ok(Some(lease)) = frame {
            if self.active.get() {
                // A frame of an older size or one a newer frame passed is refused; the next one
                // follows.
                let _ = self.mailbox.publish(lease);
            }
        }
        if has_work {
            self.schedule_poll();
        }
    }
}

/// The size of the buffers of the surface: the page in device pixels.
fn set_buffer_size(source: &AndroidSurfaceSource, viewport: WebViewViewport) {
    let (width, height) = page_size(viewport.size.width.max(0) as u32, viewport.size.height.max(0) as u32);
    call_void(&source.java(), "setSize", "(II)V", &[JavaValue::Int(width), JavaValue::Int(height)]);
}

impl IWebViewFrameProducer for AndroidFrames {
    fn frames(&self) -> Arc<FrameMailbox> {
        self.mailbox.clone()
    }

    fn importer(&self) -> Rc<dyn TextureFrameImporter> {
        Rc::new(NativeGlTextureImporter)
    }

    fn resize(&self, viewport: WebViewViewport) {
        if self.viewport.replace(Some(viewport)) == Some(viewport) {
            return;
        }
        if let Some(source) = self.source.borrow().as_ref() {
            set_buffer_size(source, viewport);
        }
        let (width, height) = page_size(viewport.size.width.max(0) as u32, viewport.size.height.max(0) as u32);
        call_void(&self.java, "setPageSize", "(II)V", &[JavaValue::Int(width), JavaValue::Int(height)]);
    }

    fn set_active(&self, active: bool) {
        if self.active.replace(active) == active {
            return;
        }
        call_void(&self.java, "setFramesActive", "(Z)V", &[JavaValue::Boolean(active)]);
        if active {
            self.schedule_poll();
        } else {
            self.poll.borrow_mut().take();
            if let Some(stream) = self.stream.borrow().as_ref() {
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
