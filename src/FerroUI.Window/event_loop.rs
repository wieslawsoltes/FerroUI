//! `winit 0.30` push-based (`run_app`) and `SDL3` poll-based (`pump_events`) event loop
//! with a thread-safe [`EventLoopProxy`].

use crate::backend::{ActiveBackend, BackendKind, EventLoopOptions};
use crate::error::{Result, WindowError};
use crate::event::{ControlFlow, Event, PumpStatus, WindowEvent};
use crate::extras::{Clipboard, Cursor, Screens, TrayIcon};
use crate::window::{Window, WindowBuilder, WindowEventQueue};
use ferroui_platform_core::threading::{Dispatcher, IDispatcherSignal};
use ferroui_platform_core::IDisposable;
use ferroui_windowing_contracts::input::{StandardCursorType, WindowId};
use ferroui_windowing_contracts::platform::{IWindowingPlatform, PlatformThemeVariant};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

struct ProxyQueueState<T> {
    queue: VecDeque<T>,
    raw_user_events: VecDeque<(WindowId, u64, u64)>,
    wake_pending: bool,
}

struct ProxyChannel<T> {
    state: Mutex<ProxyQueueState<T>>,
    wake_condvar: Condvar,
    closed: AtomicBool,
    signal: Mutex<Option<Arc<dyn IDispatcherSignal>>>,
}

impl<T> ProxyChannel<T> {
    fn new(signal: Option<Arc<dyn IDispatcherSignal>>) -> Self {
        Self {
            state: Mutex::new(ProxyQueueState {
                queue: VecDeque::new(),
                raw_user_events: VecDeque::new(),
                wake_pending: false,
            }),
            wake_condvar: Condvar::new(),
            closed: AtomicBool::new(false),
            signal: Mutex::new(signal),
        }
    }

    fn signal_platform(&self) {
        self.wake_condvar.notify_all();
        if let Some(sig) = self.signal.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
            sig.signal();
        }
    }

    fn push(&self, event: T) -> Result<()> {
        if self.closed.load(Ordering::Acquire) {
            return Err(WindowError::EventLoopClosed);
        }
        {
            let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            st.queue.push_back(event);
            st.wake_pending = true;
        }
        self.signal_platform();
        Ok(())
    }

    fn push_raw_user_event(&self, window_id: WindowId, tag: u64, payload: u64) -> Result<()> {
        if self.closed.load(Ordering::Acquire) {
            return Err(WindowError::EventLoopClosed);
        }
        {
            let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            st.raw_user_events.push_back((window_id, tag, payload));
            st.wake_pending = true;
        }
        self.signal_platform();
        Ok(())
    }

    fn wake(&self) {
        {
            let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            st.wake_pending = true;
        }
        self.signal_platform();
    }

    fn drain(&self, out_typed: &mut Vec<T>, out_raw: &mut Vec<(WindowId, u64, u64)>) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        out_typed.extend(st.queue.drain(..));
        out_raw.extend(st.raw_user_events.drain(..));
        st.wake_pending = false;
    }

    fn wait_timeout(&self, timeout: Duration) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !st.queue.is_empty()
            || !st.raw_user_events.is_empty()
            || st.wake_pending
            || self.closed.load(Ordering::Acquire)
        {
            st.wake_pending = false;
            return;
        }
        let (mut st, _) = self.wake_condvar.wait_timeout(st, timeout).unwrap_or_else(PoisonError::into_inner);
        st.wake_pending = false;
    }

    fn has_pending(&self) -> bool {
        let st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        !st.queue.is_empty() || !st.raw_user_events.is_empty() || st.wake_pending
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Release);
        self.wake_condvar.notify_all();
    }
}

/// Thread-safe handle for waking the [`EventLoop`] and injecting custom user events
/// from any background thread.
pub struct EventLoopProxy<T: 'static = ()> {
    channel: Arc<ProxyChannel<T>>,
}

impl<T: 'static> Clone for EventLoopProxy<T> {
    fn clone(&self) -> Self {
        Self { channel: Arc::clone(&self.channel) }
    }
}

// SAFETY: `ProxyChannel<T>` synchronizes all access to `T` via `Mutex<ProxyQueueState<T>>`.
// Thus `EventLoopProxy<T>` is `Send + Sync` whenever `T: Send`.
unsafe impl<T: Send + 'static> Send for EventLoopProxy<T> {}
unsafe impl<T: Send + 'static> Sync for EventLoopProxy<T> {}

impl<T: 'static> EventLoopProxy<T> {
    /// Sends a typed custom user event to the event loop and wakes it immediately.
    pub fn send_event(&self, event: T) -> Result<()> {
        self.channel.push(event)
    }

    /// Wakes the event loop without enqueueing a user event.
    pub fn wake(&self) {
        self.channel.wake();
    }

    /// Alias for [`wake`](Self::wake), waking the event loop from any thread.
    pub fn wake_up(&self) {
        self.channel.wake();
    }

    /// Posts a host-agnostic `(tag, payload)` user event (delivered as [`WindowEvent::UserEvent`])
    /// and wakes the event loop immediately from any thread.
    pub fn post_user_event(&self, tag: u64, payload: u64) -> Result<()> {
        self.channel.push_raw_user_event(WindowId::NONE, tag, payload)
    }

    /// Posts a host-agnostic `(tag, payload)` user event targeted at `window_id`
    /// (delivered as [`WindowEvent::UserEvent`]) and wakes the event loop immediately.
    pub fn post_window_user_event(&self, window_id: WindowId, tag: u64, payload: u64) -> Result<()> {
        self.channel.push_raw_user_event(window_id, tag, payload)
    }
}

/// Application callback interface for [`EventLoop::run_app`] and [`EventLoop::pump_events`],
/// modeled on `winit 0.30`'s `ApplicationHandler` for macOS, iOS, Android, Web, and Desktop compatibility.
pub trait WindowAppHandler<T: 'static = ()> {
    /// Called once the platform is ready to create windows and surfaces.
    fn resumed(&mut self, event_loop: &ActiveEventLoop<T>);

    /// Called when an event is delivered to one of the application's windows.
    fn window_event(&mut self, event_loop: &ActiveEventLoop<T>, window_id: WindowId, event: WindowEvent);

    /// Called when a custom user event sent via [`EventLoopProxy::send_event`] arrives.
    fn user_event(&mut self, _event_loop: &ActiveEventLoop<T>, _event: T) {}

    /// Called after all queued events in the current turn have been processed.
    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop<T>) {}

    /// Called when the application is suspended (e.g. mobile backgrounding).
    fn suspended(&mut self, _event_loop: &ActiveEventLoop<T>) {}

    /// Called when the OS requests releasing memory caches.
    fn memory_warning(&mut self, _event_loop: &ActiveEventLoop<T>) {}

    /// Called right before the event loop terminates.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop<T>) {}
}

/// Borrowed event-loop context handed to [`WindowAppHandler`] callbacks and pump callers.
pub struct ActiveEventLoop<T: 'static = ()> {
    backend: Rc<ActiveBackend>,
    window_events: WindowEventQueue,
    proxy_channel: Arc<ProxyChannel<T>>,
    control_flow: Cell<ControlFlow>,
    exiting: Cell<bool>,
    _theme_sub: Option<Rc<dyn IDisposable>>,
}

impl<T: 'static> ActiveEventLoop<T> {
    /// Creates a new native window configured by `builder`.
    pub fn create_window(&self, builder: WindowBuilder) -> Result<Window> {
        let channel = Arc::clone(&self.proxy_channel);
        let wake = Rc::new(move || channel.wake());
        builder.build(&*self.backend.platform, self.backend.services.clone(), self.window_events.clone(), wake)
    }

    /// Creates a thread-safe [`EventLoopProxy`] that can wake this event loop from any thread.
    pub fn create_proxy(&self) -> EventLoopProxy<T> {
        EventLoopProxy { channel: Arc::clone(&self.proxy_channel) }
    }

    /// Updates how [`EventLoop::run_app`] waits between iterations.
    pub fn set_control_flow(&self, flow: ControlFlow) {
        self.control_flow.set(flow);
        if matches!(flow, ControlFlow::Exit) {
            self.exiting.set(true);
            self.proxy_channel.wake();
        }
    }

    /// Returns the active [`ControlFlow`] policy.
    pub fn control_flow(&self) -> ControlFlow {
        self.control_flow.get()
    }

    /// Requests clean termination of the event loop.
    pub fn exit(&self) {
        self.exiting.set(true);
        self.control_flow.set(ControlFlow::Exit);
        self.proxy_channel.wake();
    }

    /// Returns `true` once [`exit`](Self::exit) or [`ControlFlow::Exit`] has been requested.
    pub fn exiting(&self) -> bool {
        self.exiting.get()
    }

    /// Identifies which windowing backend is currently driving this event loop.
    pub fn backend_kind(&self) -> BackendKind {
        self.backend.kind
    }

    /// Enumerates attached screens / monitors.
    pub fn screens(&self) -> Screens {
        Screens::new(self.backend.screens())
    }

    /// Accesses the platform system clipboard, if available.
    pub fn clipboard(&self) -> Option<Clipboard> {
        self.backend.clipboard().map(Clipboard::new)
    }

    /// Creates a native OS tray / status-bar icon when supported by the backend.
    pub fn create_tray_icon(&self) -> Option<TrayIcon> {
        self.backend.platform.create_tray_icon().map(TrayIcon::new)
    }

    /// Creates a standard OS cursor handle when supported by the backend.
    pub fn create_cursor(&self, kind: StandardCursorType) -> Option<Cursor> {
        let factory = self.backend.cursor_factory()?;
        Some(Cursor::from_standard(&*factory, kind))
    }

    /// Creates a custom OS cursor from straight RGBA8888 pixel data when supported by the backend.
    pub fn create_cursor_from_rgba(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        hotspot_x: i32,
        hotspot_y: i32,
    ) -> Result<Cursor> {
        let factory = self
            .backend
            .cursor_factory()
            .ok_or(WindowError::Unsupported("cursor factory is unavailable for the active backend"))?;
        Cursor::from_rgba_with_factory(&*factory, rgba, width, height, hotspot_x, hotspot_y)
    }

    /// Queries the current OS color theme variant (Light / Dark).
    pub fn theme_variant(&self) -> PlatformThemeVariant {
        self.backend
            .settings()
            .map(|s| s.get_color_values().theme_variant())
            .unwrap_or(PlatformThemeVariant::Light)
    }

    /// Accesses the OS drag-and-drop initiator, if supported by the backend.
    pub fn drag_and_drop(&self) -> Option<crate::extras::DragAndDrop> {
        self.backend.drag_source().map(crate::extras::DragAndDrop::new)
    }

    /// Accesses platform-level haptic/tactile feedback, if supported.
    pub fn haptics(&self) -> Option<crate::extras::Haptics> {
        self.backend.feedback().map(crate::extras::Haptics::new)
    }

    /// Accesses the OS window/tray icon loader, if supported.
    pub fn icon_loader(&self) -> Option<Rc<dyn ferroui_windowing_contracts::platform::IPlatformIconLoader>> {
        self.backend.icon_loader()
    }

    /// Escape hatch exposing the underlying [`IWindowingPlatform`].
    pub fn platform(&self) -> &Rc<dyn IWindowingPlatform> {
        &self.backend.platform
    }

    /// Enqueues a synthetic [`WindowEvent`] onto `window_id` (useful for tests and custom bridges).
    pub fn push_window_event(&self, window_id: WindowId, event: WindowEvent) {
        self.window_events.borrow_mut().push_back((window_id, event));
        self.proxy_channel.wake();
    }
}

/// Cross-platform standalone OS event loop supporting both `winit 0.30`-style push
/// execution ([`run_app`](Self::run_app)) and `SDL3`-style poll/pump execution
/// ([`pump_events`](Self::pump_events) / [`pump_events_collect`](Self::pump_events_collect)).
pub struct EventLoop<T: 'static = ()> {
    active: ActiveEventLoop<T>,
    resumed_emitted: bool,
    exiting_emitted: bool,
}

impl EventLoop<()> {
    /// Creates an event loop using automatic OS backend selection (`BackendKind::Auto`).
    pub fn new() -> Result<Self> {
        Self::with_options(EventLoopOptions::default())
    }

    /// Creates an event loop backed explicitly by the deterministic headless backend.
    #[cfg(feature = "headless")]
    pub fn headless() -> Result<Self> {
        Self::with_backend(BackendKind::Headless)
    }
}

impl<T: 'static> EventLoop<T> {
    /// Creates an event loop with custom user event type `T` using automatic OS backend selection.
    pub fn with_user_event() -> Result<Self> {
        Self::with_options(EventLoopOptions::default())
    }

    /// Creates an event loop with an explicit [`BackendKind`].
    pub fn with_backend(backend: BackendKind) -> Result<Self> {
        Self::with_options(EventLoopOptions { backend, ..EventLoopOptions::default() })
    }

    /// Creates an event loop configured with [`EventLoopOptions`].
    pub fn with_options(options: EventLoopOptions) -> Result<Self> {
        let backend = Rc::new(ActiveBackend::initialize(&options)?);
        Ok(Self::from_active_backend(backend))
    }

    /// Wraps a caller-supplied [`IWindowingPlatform`] implementation directly.
    pub fn with_platform(platform: Rc<dyn IWindowingPlatform>, kind: BackendKind) -> Self {
        let backend = Rc::new(ActiveBackend::from_custom(platform, kind));
        Self::from_active_backend(backend)
    }

    fn from_active_backend(backend: Rc<ActiveBackend>) -> Self {
        let window_events: WindowEventQueue = Rc::new(RefCell::new(VecDeque::new()));
        let signal = Some(Dispatcher::ui_thread().platform_impl().signal_handle());
        let proxy_channel = Arc::new(ProxyChannel::new(signal));

        // Subscribe to OS theme changes if the backend exposes IPlatformSettings.
        let theme_sub = backend.settings().map(|settings| {
            let queue = window_events.clone();
            let channel = Arc::clone(&proxy_channel);
            settings.color_values_changed(Rc::new(move |values| {
                queue
                    .borrow_mut()
                    .push_back((WindowId(0), WindowEvent::ThemeChanged(values.theme_variant())));
                channel.wake();
            }))
        });

        let active = ActiveEventLoop {
            backend,
            window_events,
            proxy_channel,
            control_flow: Cell::new(ControlFlow::Wait),
            exiting: Cell::new(false),
            _theme_sub: theme_sub,
        };

        Self { active, resumed_emitted: false, exiting_emitted: false }
    }

    /// Returns a thread-safe [`EventLoopProxy`] for waking and sending custom events into this loop.
    pub fn create_proxy(&self) -> EventLoopProxy<T> {
        self.active.create_proxy()
    }

    /// Returns the active [`BackendKind`].
    pub fn backend_kind(&self) -> BackendKind {
        self.active.backend_kind()
    }

    /// Borrowed [`ActiveEventLoop`] handle (useful before/between [`pump_events`](Self::pump_events) calls).
    pub fn active(&self) -> &ActiveEventLoop<T> {
        &self.active
    }

    /// Runs the push-based event loop (`winit 0.30` model) until [`ActiveEventLoop::exit`] or
    /// [`ControlFlow::Exit`] is set.
    pub fn run_app<H: WindowAppHandler<T>>(mut self, app: &mut H) -> Result<()> {
        if !self.resumed_emitted {
            self.resumed_emitted = true;
            app.resumed(&self.active);
        }

        while !self.active.exiting() {
            self.drain_to_handler(app);
            if self.active.exiting() {
                break;
            }
            app.about_to_wait(&self.active);
            if self.active.exiting() {
                break;
            }

            let wait_timeout = match self.active.control_flow() {
                ControlFlow::Exit => break,
                ControlFlow::Poll => Some(Duration::ZERO),
                ControlFlow::Wait => Some(Duration::from_millis(16)),
                ControlFlow::WaitUntil(deadline) => {
                    let now = Instant::now();
                    Some(deadline.saturating_duration_since(now))
                }
            };
            self.pump_platform_once(wait_timeout);
        }

        self.finish_exiting(app);
        Ok(())
    }

    /// Pumps pending OS, window, and proxy events once (`SDL3` poll/pump model) and delivers
    /// them to `app`.
    pub fn pump_events<H: WindowAppHandler<T>>(&mut self, timeout: Option<Duration>, app: &mut H) -> PumpStatus {
        if !self.resumed_emitted {
            self.resumed_emitted = true;
            app.resumed(&self.active);
        }

        if !self.active.exiting() {
            self.pump_platform_once(timeout);
            self.drain_to_handler(app);
            if !self.active.exiting() {
                app.about_to_wait(&self.active);
            }
        }

        if self.active.exiting() {
            self.finish_exiting(app);
            PumpStatus::Exit
        } else {
            PumpStatus::Continue
        }
    }

    /// Pumps pending OS, window, and proxy events once and returns them as a `Vec<Event<T>>`
    /// for game loops or deterministic headless test harnesses.
    pub fn pump_events_collect(&mut self, timeout: Option<Duration>) -> Vec<Event<T>> {
        let mut out = Vec::new();
        if !self.resumed_emitted {
            self.resumed_emitted = true;
            out.push(Event::Resumed);
        }

        if !self.active.exiting() {
            self.pump_platform_once(timeout);
            let mut user_events = Vec::new();
            let mut raw_user_events = Vec::new();
            self.active.proxy_channel.drain(&mut user_events, &mut raw_user_events);
            for ev in user_events {
                out.push(Event::UserEvent(ev));
            }
            for (window_id, tag, payload) in raw_user_events {
                out.push(Event::WindowEvent { window_id, event: WindowEvent::UserEvent(tag, payload) });
            }
            while let Some((window_id, event)) = self.active.window_events.borrow_mut().pop_front() {
                out.push(Event::WindowEvent { window_id, event });
            }
            if !self.active.exiting() {
                out.push(Event::AboutToWait);
            }
        }

        if self.active.exiting() && !self.exiting_emitted {
            self.exiting_emitted = true;
            self.active.proxy_channel.close();
            out.push(Event::Exiting);
        }
        out
    }

    fn drain_to_handler<H: WindowAppHandler<T>>(&mut self, app: &mut H) {
        let mut user_events = Vec::new();
        let mut raw_user_events = Vec::new();
        self.active.proxy_channel.drain(&mut user_events, &mut raw_user_events);
        for ev in user_events {
            if self.active.exiting() {
                return;
            }
            app.user_event(&self.active, ev);
        }
        for (window_id, tag, payload) in raw_user_events {
            if self.active.exiting() {
                return;
            }
            app.window_event(&self.active, window_id, WindowEvent::UserEvent(tag, payload));
        }

        loop {
            if self.active.exiting() {
                return;
            }
            let next = self.active.window_events.borrow_mut().pop_front();
            let Some((window_id, event)) = next else {
                break;
            };
            app.window_event(&self.active, window_id, event);
        }
    }

    fn pump_platform_once(&self, timeout: Option<Duration>) {
        // Drive any queued FerroUI UI-thread dispatcher jobs first.
        Dispatcher::ui_thread().run_jobs(None);

        let has_ready_events =
            !self.active.window_events.borrow().is_empty() || self.active.proxy_channel.has_pending();

        // If the backend provides a host-pumped dispatcher, pump native OS events directly.
        let disp = Dispatcher::ui_thread().platform_impl();
        let pumped = if let Some(host_pumped) = disp.as_host_pumped() {
            let ms = if has_ready_events {
                0
            } else {
                timeout.map(|d| d.as_millis().min(i64::MAX as u128) as i64).unwrap_or(16)
            };
            host_pumped.pump(ms);
            Dispatcher::ui_thread().run_jobs(None);
            true
        } else {
            false
        };

        // If no native host-pumped wait ran and the queue is still empty, wait up to `timeout`
        // on the proxy condvar so cross-thread `EventLoopProxy::send_event` / `post_user_event`
        // / `wake_up` wakes immediately.
        if !pumped && self.active.window_events.borrow().is_empty() {
            if let Some(duration) = timeout {
                if !duration.is_zero() {
                    self.active.proxy_channel.wait_timeout(duration);
                    Dispatcher::ui_thread().run_jobs(None);
                }
            }
        }
    }

    fn finish_exiting<H: WindowAppHandler<T>>(&mut self, app: &mut H) {
        if !self.exiting_emitted {
            self.exiting_emitted = true;
            app.exiting(&self.active);
            self.active.proxy_channel.close();
        }
    }
}

impl<T: 'static> Drop for EventLoop<T> {
    fn drop(&mut self) {
        self.active.proxy_channel.close();
    }
}
