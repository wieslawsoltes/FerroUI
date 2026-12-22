use crate::remote::detachable_transport_connection::DetachableTransportConnection;
use crate::remote::previewer_window_impl::PreviewerWindowImpl;
use crate::remote::stubs::{CursorFactoryStub, IconLoaderStub, WindowStub};
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::{IKeyboardDevice, KeyboardDevice};
use ferroui_base::platform::{DefaultPlatformSettings, ICursorFactory, IPlatformSettings};
use ferroui_base::reactive::IDisposable;
use ferroui_base::rendering::{IRenderLoop, IRenderTimer, RenderLoop, UiThreadRenderTimer};
use ferroui_base::FerroLocator;
use ferroui_controls::platform::{IPlatformIconLoader, ITopLevelImpl, ITrayIconImpl, IWindowImpl, IWindowingPlatform};
use ferroui_remote_protocol::{IFerroRemoteTransportConnection, Message};
use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::Arc;

ferroui_base::ferro_thread_local! {
    // The static fields of the original. They are per thread: the windows
    // are objects of the UI thread, and the previewer has one.
    static KEYBOARD: Rc<KeyboardDevice> = KeyboardDevice::new();
    static TRANSPORT: RefCell<Option<Arc<dyn IFerroRemoteTransportConnection>>> = const { RefCell::new(None) };
    static LAST_WINDOW_TRANSPORT: RefCell<Option<Arc<DetachableTransportConnection>>> = const { RefCell::new(None) };
    static LAST_WINDOW: RefCell<Option<Rc<PreviewerWindowImpl>>> = const { RefCell::new(None) };
    static SOURCE_REVISION: Cell<Option<i64>> = const { Cell::new(None) };
    static PRE_FLIGHT_MESSAGES: RefCell<Vec<Message>> = const { RefCell::new(Vec::new()) };
}

/// The windowing platform of the previewer: the embeddable window is the
/// window of the previewed document, which renders into frames sent over
/// the connection of the session; every other window is a stub.
pub struct PreviewerWindowingPlatform;

#[cfg(feature = "previewer")]
pub(crate) struct PreviewUpdate {
    window: Option<Rc<PreviewerWindowImpl>>,
    transport: Option<Arc<DetachableTransportConnection>>,
    prior_revision: Option<i64>,
    accepted: bool,
}

#[cfg(feature = "previewer")]
impl PreviewUpdate {
    pub(crate) fn accept(mut self) { self.accepted = true; }
}

#[cfg(feature = "previewer")]
impl Drop for PreviewUpdate {
    fn drop(&mut self) {
        SOURCE_REVISION.set(self.prior_revision);
        if self.accepted {
            close_window(self.window.take(), self.transport.take());
        } else {
            let failed = LAST_WINDOW.with(|slot| slot.replace(self.window.take()));
            let transport = LAST_WINDOW_TRANSPORT.with(|slot| slot.replace(self.transport.take()));
            close_window(failed, transport);
        }
    }
}

fn close_window(window: Option<Rc<PreviewerWindowImpl>>, transport: Option<Arc<DetachableTransportConnection>>) {
    if let Some(transport) = transport { transport.dispose(); }
    if let Some(window) = window {
        let _ = catch_unwind(AssertUnwindSafe(|| window.dispose()));
    }
}

impl PreviewerWindowingPlatform {
    #[cfg(feature = "previewer")]
    pub(crate) fn begin_update(revision: Option<i64>) -> PreviewUpdate {
        PreviewUpdate {
            window: LAST_WINDOW.with(|slot| slot.borrow_mut().take()),
            transport: LAST_WINDOW_TRANSPORT.with(|slot| slot.borrow_mut().take()),
            prior_revision: SOURCE_REVISION.replace(revision),
            accepted: false,
        }
    }
    /// `PreFlightMessages`: the messages of the client that every new
    /// window is given before anything else (its pixel formats, its
    /// viewport and its render information).
    pub(crate) fn pre_flight_messages() -> Vec<Message> {
        PRE_FLIGHT_MESSAGES.with(|messages| messages.borrow().clone())
    }

    /// `PreFlightMessages = value`.
    #[cfg(any(test, feature = "previewer"))]
    pub(crate) fn set_pre_flight_messages(value: Vec<Message>) {
        PRE_FLIGHT_MESSAGES.with(|messages| *messages.borrow_mut() = value);
    }

    /// Gives every new window this message as well, in the place of the one
    /// of its class.
    pub fn set_pre_flight_message(value: Message) {
        PRE_FLIGHT_MESSAGES.with(|messages| {
            let mut messages = messages.borrow_mut();
            messages.retain(|message| message.get_type().id() != value.get_type().id());
            messages.push(value);
        });
    }

    /// The window of the previewed document, if one was created
    /// (`s_lastWindow`).
    pub(crate) fn last_window() -> Option<Rc<PreviewerWindowImpl>> {
        LAST_WINDOW.with(|window| window.borrow().clone())
    }

    /// The scaling of the window of the previewed document, if there is one:
    /// what a host that loads the document itself gives it before the client
    /// says it.
    pub fn set_render_scaling(value: f64) {
        if let Some(window) = Self::last_window() {
            window.set_render_scaling(value);
        }
    }

    #[cfg(feature = "previewer")]
    pub(crate) fn announced_frame() -> Option<(i64, i64)> {
        LAST_WINDOW_TRANSPORT.with(|slot| slot.borrow().as_ref()?.announced_frame())
    }

    /// Registers the platform for this thread, with the connection its frames go over.
    pub fn initialize(transport: Arc<dyn IFerroRemoteTransportConnection>) {
        TRANSPORT.with(|slot| *slot.borrow_mut() = Some(transport));
        let instance: Rc<dyn IWindowingPlatform> = Rc::new(PreviewerWindowingPlatform);
        let keyboard: Rc<dyn IKeyboardDevice> = KEYBOARD.with(|keyboard| keyboard.clone());
        let timer: Arc<dyn IRenderTimer> = Arc::new(UiThreadRenderTimer::new(60));
        let render_loop: Arc<dyn IRenderLoop> = RenderLoop::from_timer(timer);
        FerroLocator::current_mutable()
            .bind::<dyn ICursorFactory>()
            .to_singleton::<CursorFactoryStub>(|instance| instance)
            .bind::<dyn IKeyboardDevice>()
            .to_constant(keyboard)
            .bind::<dyn IPlatformSettings>()
            .to_singleton::<DefaultPlatformSettings>(|instance| instance)
            .bind::<Arc<dyn IRenderLoop>>()
            .to_constant(Rc::new(render_loop))
            .bind::<dyn IWindowingPlatform>()
            .to_constant(instance)
            .bind::<dyn IPlatformIconLoader>()
            .to_singleton::<IconLoaderStub>(|instance| instance)
            .bind_to_self_singleton::<PlatformHotkeyConfiguration>();
    }

    /// Forgets the session: the connection, the last window and the
    /// messages for new windows. For tests, which run one after another on
    /// threads that are reused.
    #[cfg(test)]
    pub(crate) fn reset_for_unit_tests() {
        TRANSPORT.with(|slot| *slot.borrow_mut() = None);
        LAST_WINDOW_TRANSPORT.with(|slot| *slot.borrow_mut() = None);
        LAST_WINDOW.with(|slot| *slot.borrow_mut() = None);
        Self::set_pre_flight_messages(Vec::new());
    }
}

impl IWindowingPlatform for PreviewerWindowingPlatform {
    fn create_window(&self) -> Rc<dyn IWindowImpl> {
        WindowStub::new(None)
    }

    fn create_embeddable_top_level(&self) -> Rc<dyn ITopLevelImpl> {
        let window: Rc<dyn ITopLevelImpl> = self.create_embeddable_window();
        window
    }

    /// # Panics
    /// Panics when the platform was not initialized with a connection.
    fn create_embeddable_window(&self) -> Rc<dyn IWindowImpl> {
        let last_window = LAST_WINDOW.with(|slot| slot.borrow_mut().take());
        let last_window_transport = LAST_WINDOW_TRANSPORT.with(|slot| slot.borrow_mut().take());
        close_window(last_window, last_window_transport);

        let transport = TRANSPORT
            .with(|slot| slot.borrow().clone())
            .expect("the windowing platform of the previewer is initialized with a connection");
        let last_window_transport = DetachableTransportConnection::new(transport, SOURCE_REVISION.get());
        let last_window = PreviewerWindowImpl::new(last_window_transport.clone());
        LAST_WINDOW_TRANSPORT.with(|slot| *slot.borrow_mut() = Some(last_window_transport.clone()));
        LAST_WINDOW.with(|slot| *slot.borrow_mut() = Some(last_window.clone()));
        for pf in Self::pre_flight_messages() {
            last_window_transport.fire_on_message(&*last_window_transport, &pf);
        }
        last_window
    }

    fn create_tray_icon(&self) -> Option<Rc<dyn ITrayIconImpl>> {
        None
    }

    fn get_windows_z_order(&self, _windows: &[Rc<dyn IWindowImpl>], z_order: &mut [i64]) {
        z_order.fill(0);
    }
}
