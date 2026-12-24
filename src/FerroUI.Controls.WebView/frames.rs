//! The GPU frame path of the `GpuSurface` and `Offscreen` airspace modes (#1751).
//!
//! An engine with a frame path renders the page into textures of the platform and publishes them
//! as frames of the media stack (docs/media/README.md): leased, immutable, with the GPU completion
//! of the producer, through one [`FrameMailbox`] (latest-frame publication). The control shows
//! them with a `TexturePresenter` in FerroUI's scene, so popups, flyouts, clips, transforms and
//! opacity apply to the page, and it gives the engine the input of the control. Each platform
//! engine only supplies its native frames and the importer of its handle type.

use crate::web_view2::WebView2;
use ferroui_base::input::text_input::{
    TextInputMethodClient, TextInputMethodClientEvents, TextSelection,
};
use ferroui_base::input::{Key, KeyModifiers, MouseButton, PhysicalKey, PointerType};
use ferroui_base::rendering::composition::frames::{FrameMailbox, FrameMailboxSubscription};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::ThreadBound;
use ferroui_base::{PixelSize, Point, Rect, Ref, Size, Vector, Visual, WeakRef};
use ferroui_media_controls::TextureFrameImporter;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The size of the page in device pixels, and the scale of the window it is shown in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WebViewViewport {
    /// The size of the page in device pixels: the bounds of the control times `scale`, rounded.
    pub size: PixelSize,
    /// Device pixels per device-independent pixel.
    pub scale: f64,
}

/// What happened to a pointer over the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WebViewPointerEventKind {
    /// The pointer entered the page.
    Entered,
    /// The pointer left the page.
    Exited,
    /// The pointer moved.
    Moved,
    /// A button was pressed or a contact went down.
    Pressed,
    /// A button was released or a contact went up.
    Released,
    /// The wheel turned.
    Wheel,
    /// The control lost the capture of the pointer: the page ends what the pointer was doing.
    CaptureLost,
}

/// A pointer event of the control, for the page.
#[derive(Clone, Debug, PartialEq)]
pub struct WebViewPointerEvent {
    /// What happened.
    pub kind: WebViewPointerEventKind,
    /// The pointer, as FerroUI numbers it.
    pub pointer_id: i32,
    /// The kind of device.
    pub pointer_type: PointerType,
    /// Where the pointer is, in device-independent pixels from the top-left corner of the page.
    pub position: Point,
    /// The button whose state changed (`Pressed`, `Released`).
    pub button: Option<MouseButton>,
    /// Whether the left button is down (or a touch or pen contact).
    pub is_left_button_pressed: bool,
    /// Whether the middle button is down.
    pub is_middle_button_pressed: bool,
    /// Whether the right button is down (or the barrel button of a pen).
    pub is_right_button_pressed: bool,
    /// The modifier keys.
    pub modifiers: KeyModifiers,
    /// The number of clicks of a press (`Pressed`), else 0.
    pub click_count: i32,
    /// How far the wheel turned (`Wheel`), in lines as FerroUI reports it; else zero.
    pub wheel_delta: Vector,
    /// The pressure of a pen or touch contact, from 0 to 1 (0.5 for a mouse button).
    pub pressure: f32,
}

/// A key event of the control, for the page.
#[derive(Clone, Debug, PartialEq)]
pub struct WebViewKeyEvent {
    /// `true` when the key went down, `false` when it went up.
    pub is_down: bool,
    /// The key of the layout.
    pub key: Key,
    /// The key on the keyboard, whatever the layout.
    pub physical_key: PhysicalKey,
    /// The text the key types, when it types one.
    pub key_symbol: Option<String>,
    /// The modifier keys.
    pub modifiers: KeyModifiers,
}

/// The GPU frame path of an engine: what the control asks of an engine that renders the page into
/// textures of the platform (the `GpuSurface` and `Offscreen` modes). Called on the UI thread.
pub trait IWebViewFrameProducer {
    /// Where the engine publishes its frames. The mailbox is the same for the life of the engine;
    /// a frame is published once the GPU has finished writing it (`FrameMailbox::publish`), and
    /// its storage is counted by the engine's `FrameBudget`.
    fn frames(&self) -> Arc<FrameMailbox>;
    /// Imports a frame of the engine into the renderer of the window (the handle type of the
    /// platform: an IOSurface, a D3D11 texture, a DMA-BUF, an external GLES texture).
    fn importer(&self) -> Rc<dyn TextureFrameImporter>;
    /// Binds the active compositor GPU interop identity and generation so published frames carry
    /// the renderer's expected device identity and context generation. Called once interop is
    /// available and after renderer context recovery.
    fn configure_interop(&self, _interop: &dyn ferroui_base::rendering::composition::ICompositionGpuInterop) {}
    /// Called on the UI thread once the compositor has accepted and presented frame `sequence`.
    /// Engines that pace rendering by compositor presentation (such as WPE WebKit on Linux) use
    /// this signal to release the next frame without fixed-timer lag.
    fn frame_presented(&self, _sequence: u64) {}
    /// The page has a new size (layout, DPI). The engine renders at that size from now on and
    /// publishes the frame when it is ready; until then the control shows the last frame at its
    /// own size, never stretched.
    fn resize(&self, viewport: WebViewViewport);
    /// The control is shown (`true`) or hidden or detached (`false`). Hidden, the engine stops
    /// rendering and clears its mailbox, so that its frames go back to its budget; shown again,
    /// it renders the page anew.
    fn set_active(&self, active: bool);
    /// A pointer event over the page. Returns whether the page handled it.
    fn pointer_input(&self, event: &WebViewPointerEvent) -> bool;
    /// A key event while the page has the focus. Returns whether the page handled it.
    fn key_input(&self, event: &WebViewKeyEvent) -> bool;
    /// Text typed into the page (committed text of a key or of the input method).
    fn text_input(&self, text: &str);
    /// The text the input method is composing, and the cursor in it (in UTF-16 units); `None`
    /// ends the composition.
    fn set_composition(&self, text: Option<&str>, cursor: Option<i32>);
    /// The control got (`true`) or lost (`false`) the keyboard focus.
    fn focus_changed(&self, focused: bool);
}

/// Brings the publications of the engine, made on any thread, to the UI thread: one wake at a
/// time, coalesced, like the wake of a renderer host.
pub(crate) struct FrameWake {
    dispatcher: Arc<Dispatcher>,
    owner: ThreadBound<RefCell<Option<WeakRef<WebView2>>>>,
    queued: AtomicBool,
}

impl FrameWake {
    fn signal(self: &Arc<Self>) {
        if self.queued.swap(true, Ordering::AcqRel) {
            return;
        }
        let wake = self.clone();
        self.dispatcher.post(
            move || {
                wake.queued.store(false, Ordering::Release);
                let owner = wake.owner.get().borrow().clone();
                if let Some(view) = owner.and_then(|weak| weak.upgrade()) {
                    view.present_frames();
                }
            },
            DispatcherPriority::RENDER,
        );
    }

    /// Ends the wakes: called on the UI thread before the subscription is dropped.
    fn cancel(&self) {
        self.owner.get().borrow_mut().take();
    }
}

/// The frame path of one engine, open while the engine is.
pub(crate) struct FramePath {
    pub(crate) producer: Rc<dyn IWebViewFrameProducer>,
    pub(crate) presenter: Ref<ferroui_media_controls::TexturePresenter>,
    pub(crate) viewport: Cell<Option<WebViewViewport>>,
    pub(crate) active: Cell<bool>,
    pub(crate) text_client: Rc<FrameTextClient>,
    wake: Arc<FrameWake>,
    subscription: FrameMailboxSubscription,
}

impl FramePath {
    pub(crate) fn new(
        owner: &WebView2,
        producer: Rc<dyn IWebViewFrameProducer>,
        presenter: Ref<ferroui_media_controls::TexturePresenter>,
    ) -> Self {
        let frames = producer.frames();
        let wake = Arc::new(FrameWake {
            dispatcher: Dispatcher::ui_thread(),
            owner: ThreadBound::new(RefCell::new(Some(owner.to_ref().downgrade()))),
            queued: AtomicBool::new(false),
        });
        let signal = wake.clone();
        let subscription = frames.subscribe(move || signal.signal());
        presenter.set_frame_source(Some(frames), Some(producer.importer()));
        Self {
            producer,
            text_client: Rc::new(FrameTextClient::new(&presenter)),
            presenter,
            viewport: Cell::new(None),
            active: Cell::new(false),
            wake,
            subscription,
        }
    }

    /// Ends the path: the engine stops, its frames go back to its budget and the presenter lets
    /// go of the last one.
    pub(crate) fn close(&self) {
        self.wake.cancel();
        self.subscription.dispose();
        if self.active.replace(false) {
            self.producer.set_active(false);
        }
        self.presenter.set_frame_source(None, None);
    }
}

/// The size the frame shown is laid out at: its own size in device-independent pixels (a frame
/// of a former size is never stretched to the bounds), or the bounds before the first frame.
pub(crate) fn frame_arrange_size(visible: Option<(u32, u32)>, scale: f64, final_size: Size) -> Size {
    match visible {
        Some((width, height)) if scale > 0. => {
            Size::new(f64::from(width) / scale, f64::from(height) / scale)
        }
        _ => final_size,
    }
}

/// The input method client of the page in the frame modes: the composition goes to the engine,
/// and its candidates are placed at the caret the engine reports.
pub(crate) struct FrameTextClient {
    events: TextInputMethodClientEvents,
    presenter: WeakRef<ferroui_media_controls::TexturePresenter>,
    producer: RefCell<Option<std::rc::Weak<dyn IWebViewFrameProducer>>>,
    rect: Cell<Option<Rect>>,
}

impl FrameTextClient {
    fn new(presenter: &Ref<ferroui_media_controls::TexturePresenter>) -> Self {
        Self {
            events: TextInputMethodClientEvents::new(),
            presenter: presenter.downgrade(),
            producer: RefCell::new(None),
            rect: Cell::new(None),
        }
    }

    pub(crate) fn set_producer(&self, producer: &Rc<dyn IWebViewFrameProducer>) {
        *self.producer.borrow_mut() = Some(Rc::downgrade(producer));
    }

    /// Whether an editable element of the page has the focus.
    pub(crate) fn is_editing(&self) -> bool {
        self.rect.get().is_some()
    }

    /// The engine moved the caret, or the focus left the editable elements (`None`).
    pub(crate) fn set_rect(&self, rect: Option<Rect>) {
        if self.rect.replace(rect) != rect {
            self.raise_cursor_rectangle_changed();
        }
    }

    fn producer(&self) -> Option<Rc<dyn IWebViewFrameProducer>> {
        self.producer.borrow().as_ref().and_then(std::rc::Weak::upgrade)
    }
}

impl TextInputMethodClient for FrameTextClient {
    fn events(&self) -> &TextInputMethodClientEvents {
        &self.events
    }

    fn text_view_visual(&self) -> Option<Ref<Visual>> {
        self.presenter.upgrade().map(|presenter| presenter.upcast())
    }

    fn supports_preedit(&self) -> bool {
        true
    }

    fn supports_surrounding_text(&self) -> bool {
        // The text of the page stays in the engine.
        false
    }

    fn surrounding_text(&self) -> String {
        String::new()
    }

    fn cursor_rectangle(&self) -> Rect {
        self.rect.get().unwrap_or_default()
    }

    fn selection(&self) -> TextSelection {
        TextSelection::new(0, 0)
    }

    fn set_selection(&self, _value: TextSelection) {}

    fn set_preedit_text(&self, preedit_text: Option<&str>) {
        self.set_preedit_text_with_cursor(preedit_text, None);
    }

    fn set_preedit_text_with_cursor(&self, preedit_text: Option<&str>, cursor_pos: Option<i32>) {
        if let Some(producer) = self.producer() {
            producer.set_composition(preedit_text, cursor_pos);
        }
    }
}
