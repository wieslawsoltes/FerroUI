//! The port of `X11AtSpiAccessibility.cs`: the accessibility server of
//! the platform, started when the platform is, and the windows it is to
//! be told about.

use crate::x11_window::X11Window;
use ferroui_accessibility_contracts::IAccessibilityNode;
use ferroui_freedesktop::at_spi::{AtSpiAccessibilityWatcher, AtSpiServer};
use ferroui_freedesktop::signal_watch::run_until_cancelled;
use ferroui_platform_core::logging::{LogArea, LogEventLevel, Logger};
use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_system::threading::CancellationToken;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

pub(crate) struct X11AtSpiAccessibility {
    this: Weak<X11AtSpiAccessibility>,
    tracked_windows: RefCell<Vec<Weak<X11Window>>>,
    watcher: RefCell<Option<Rc<AtSpiAccessibilityWatcher>>>,
    server: RefCell<Option<Rc<AtSpiServer>>>,
    server_started_unconditionally: Cell<bool>,
}

impl X11AtSpiAccessibility {
    pub(crate) fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            tracked_windows: RefCell::new(Vec::new()),
            watcher: RefCell::new(None),
            server: RefCell::new(None),
            server_started_unconditionally: Cell::new(false),
        })
    }

    pub(crate) fn server(&self) -> Option<Rc<AtSpiServer>> {
        self.server.borrow().clone()
    }

    pub(crate) fn initialize(&self) {
        *self.watcher.borrow_mut() = Some(AtSpiAccessibilityWatcher::new());
        let Some(this) = self.this.upgrade() else { return };
        drop(Dispatcher::ui_thread().spawn_local_with_priority(
            async move {
                this.initialize_async().await;
            },
            DispatcherPriority::DEFAULT,
        ));
    }

    pub(crate) fn track_window(&self, window: &X11Window) {
        self.tracked_windows.borrow_mut().push(window.this.clone());
    }

    pub(crate) fn untrack_window(&self, window: &X11Window) {
        let mut tracked = self.tracked_windows.borrow_mut();
        if let Some(index) = tracked.iter().position(|other| other.ptr_eq(&window.this)) {
            tracked.remove(index);
        }
    }

    #[inline(never)]
    #[optimize(size)]
    async fn initialize_async(self: &Rc<Self>) {
        Self::wait_for_ui_thread_settle_async().await;

        // Path A: try unconditional connection first (GTK4 approach).
        // This avoids delaying startup on watcher/session-bus property calls.
        if self.try_start_server_async().await {
            self.server_started_unconditionally.set(true);
            return;
        }

        // Path A failed - fall back to watcher-driven enablement.
        let Some(watcher) = self.watcher.borrow().clone() else { return };
        watcher.init_async().await;
        let weak = Rc::downgrade(self);
        watcher.is_enabled_changed().subscribe(move |enabled| {
            if let Some(this) = weak.upgrade() {
                this.on_accessibility_enabled_changed(enabled);
            }
        });

        if watcher.is_enabled() {
            self.enable_accessibility_async().await;
        }
    }

    #[inline(never)]
    #[optimize(size)]
    async fn wait_for_ui_thread_settle_async() {
        // Wait until UI work is drained to context-idle so AT-SPI handlers
        // are responsive when clients start querying immediately after embed.
        let settle = Dispatcher::ui_thread().spawn_local_with_priority(async {}, DispatcherPriority::CONTEXT_IDLE);

        // Keep startup bounded in case the UI thread never reaches idle
        // (e.g., continuous high-priority work).
        let timed_out = CancellationToken::new();
        let flag = timed_out.clone();
        let timer =
            DispatcherTimer::run_once(move || flag.cancel(), Duration::from_millis(100), DispatcherPriority::DEFAULT);
        if run_until_cancelled(&timed_out, settle).await.is_none() {
            if let Some(logger) = Logger::try_get(LogEventLevel::Debug, LogArea::X11_PLATFORM) {
                logger.log(None, "AT-SPI startup wait timed out before UI thread reached idle");
            }
        }
        timer.dispose();
    }

    #[inline(never)]
    #[optimize(size)]
    fn on_accessibility_enabled_changed(self: &Rc<Self>, enabled: bool) {
        let this = self.clone();
        drop(Dispatcher::ui_thread().spawn_local_with_priority(
            async move {
                if enabled {
                    this.enable_accessibility_async().await;
                } else if !this.server_started_unconditionally.get() {
                    // Only tear down if server wasn't started unconditionally.
                    // When started unconditionally, event listener tracking handles suppression.
                    this.disable_accessibility();
                }
            },
            DispatcherPriority::DEFAULT,
        ));
    }

    #[inline(never)]
    #[optimize(size)]
    async fn try_start_server_async(&self) -> bool {
        if self.server.borrow().is_some() {
            return true;
        }

        let server = AtSpiServer::new();
        if let Err(e) = server.start_async().await {
            if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::X11_PLATFORM) {
                logger.log(None, &format!("AT-SPI server startup attempt failed: {e}"));
            }
            return false;
        }
        *self.server.borrow_mut() = Some(server.clone());

        // Register any already-tracked windows.
        let tracked: Vec<Rc<X11Window>> = self.tracked_windows.borrow().iter().filter_map(Weak::upgrade).collect();
        for window in tracked {
            if let Some(node) = Self::try_get_window_node(&window) {
                server.add_window(&node);
            }
        }

        true
    }

    /// The accessibility root node of `window`, queried from its `accessibility_root` callback
    /// and cached so removal on close finds the same node even if the callback was cleared.
    pub(crate) fn try_get_window_node(window: &X11Window) -> Option<Rc<dyn IAccessibilityNode>> {
        window.accessibility_root_node()
    }

    /// Returns the previously cached accessibility root node of `window`, if any, without
    /// triggering creation.
    pub(crate) fn existing_window_node(window: &X11Window) -> Option<Rc<dyn IAccessibilityNode>> {
        window.existing_accessibility_root_node()
    }

    #[inline(never)]
    #[optimize(size)]
    async fn enable_accessibility_async(&self) {
        self.try_start_server_async().await;
    }

    #[inline(never)]
    #[optimize(size)]
    fn disable_accessibility(&self) {
        if let Some(server) = self.server.borrow_mut().take() {
            server.dispose();
        }
    }
}
