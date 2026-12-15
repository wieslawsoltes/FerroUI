use crate::browser_accessibility::BrowserAccessibility;
use crate::browser_activatable_lifetime::BrowserActivatableLifetime;
use crate::browser_app_builder::BrowserPlatformOptions;
use crate::browser_app_state::{BrowserAppState, BrowserWindowSnapshot};
use crate::browser_element_bridge::BrowserElementBridge;
use crate::browser_top_level_impl::BrowserTopLevelImpl;
use crate::interop::{dom_helper, input_helper, window_helper, JsObject};
use crate::win_stubs::icon_bytes_to_data_url;
use crate::windowing_platform::BrowserWindowingPlatform;
use ferroui_base::input::{FocusChangedEventArgs, IInputRoot, InputElement, PointerPressedEventArgs};
use ferroui_base::input::raw::IRawInputEventArgs;
use ferroui_base::interactivity::{Interactive, RoutedEventHandlerToken};
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{ICursorImpl, IOptionalFeatureProvider};
use ferroui_base::reactive::IDisposable;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::{FerroLocator, LocatorExtensions, Matrix, PixelPoint, Point, Rect, Size, Thickness};
use ferroui_controls::platform::{
    IPlatformHandle, IPopupImpl, ITopLevelImpl, IWindowBaseImpl, IWindowIconImpl, IWindowImpl,
    PlatformAllowedWindowActions, PlatformRequestedDrawnDecoration, PlatformThemeVariant,
};
use ferroui_controls::{
    AcrylicPlatformCompensationLevels, TopLevel, WindowCloseReason, WindowDecorations, WindowEdge,
    WindowResizeReason, WindowState, WindowTransparencyLevel,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// How a [`BrowserWindowImpl`] is currently hosted in the browser.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum BrowserWindowHostKind {
    /// Created, not yet shown (or closed/hidden).
    #[default]
    Pending = 0,
    /// Mounted into the main page host element (e.g. `#out` for `MainWindow` in desktop lifetime).
    MainPage = 1,
    /// Hosted in a real separate browser OS window opened via `window.open("about:blank", ...)`.
    Popup = 2,
    /// Hosted in a floating in-page overlay container (popup-blocker fallback or frameless transient overlay).
    InPageOverlay = 3,
}

impl BrowserWindowHostKind {
    pub fn as_i32(self) -> i32 {
        self as i32
    }

    pub fn from_i32(code: i32) -> Self {
        match code {
            window_helper::HOST_KIND_MAIN_PAGE => Self::MainPage,
            window_helper::HOST_KIND_POPUP => Self::Popup,
            window_helper::HOST_KIND_IN_PAGE_OVERLAY => Self::InPageOverlay,
            _ => Self::Pending,
        }
    }
}

/// Fallback behavior when `window.open()` is blocked by a browser popup blocker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum BrowserWindowFallbackPolicy {
    /// Mount the window in a floating in-page overlay with a one-click "Pop out" button
    /// that promotes it into a real browser popup window on user gesture (default).
    #[default]
    InPageOverlay = 0,
    /// Do not open an overlay; keep the window pending and emit `BrowserAppState::on_window_blocked`.
    Cancel = 1,
}

impl BrowserWindowFallbackPolicy {
    pub(crate) fn as_i32(self) -> i32 {
        self as i32
    }
}

ferroui_base::ferro_thread_local! {
    static NEXT_WINDOW_ID: Cell<i32> = const { Cell::new(0) };
    static Z_ORDER_COUNTER: Cell<i64> = const { Cell::new(0) };
    static WINDOWS: RefCell<HashMap<i32, Weak<BrowserWindowImpl>>> = RefCell::new(HashMap::new());
    /// Window id currently claiming `BrowserPlatformOptions::main_window_element_id`, if any.
    static MAIN_PAGE_WINDOW_ID: Cell<Option<i32>> = const { Cell::new(None) };
}

type Callback<T> = RefCell<Option<Rc<T>>>;

/// Real multi-window platform implementation (`IWindowImpl`) for the browser backend.
///
/// Composes a deferred [`BrowserTopLevelImpl`] so every browser subsystem—ProGPU WebGPU,
/// Skia WebGL2/WebGL1/Software2D, Vello Hybrid/CPU, RenderWorker `OffscreenCanvas`,
/// input/IME/EditContext, `BrowserElementBridge` native pickers, clipboard, DnD, gamepad,
/// and `BrowserAccessibility`—works identically inside the main page AND inside every
/// real browser popup window.
pub struct BrowserWindowImpl {
    window_id: i32,
    inner: Rc<BrowserTopLevelImpl>,
    host_kind: Cell<BrowserWindowHostKind>,
    shown: Cell<bool>,
    disposed: Cell<bool>,

    title: RefCell<String>,
    window_key: RefCell<String>,
    route: RefCell<Option<String>>,
    icon_data_url: RefCell<Option<String>>,
    theme_variant: Cell<Option<PlatformThemeVariant>>,

    position: Cell<PixelPoint>,
    has_position: Cell<bool>,
    requested_size: Cell<Size>,
    min_size: Cell<Size>,
    max_size: Cell<Size>,
    window_state: Cell<WindowState>,
    decorations: Cell<WindowDecorations>,
    can_resize: Cell<bool>,
    can_minimize: Cell<bool>,
    can_maximize: Cell<bool>,
    show_in_taskbar: Cell<bool>,
    topmost: Cell<bool>,
    enabled: Cell<bool>,
    z_rank: Cell<i64>,

    parent: RefCell<Option<Weak<BrowserWindowImpl>>>,
    accessibility: RefCell<Option<Rc<BrowserAccessibility>>>,
    pending_accessibility_host: RefCell<Option<JsObject>>,
    input_root: RefCell<Option<Rc<dyn IInputRoot>>>,
    top_level_ref: RefCell<Option<ferroui_base::WeakRef<TopLevel>>>,
    got_focus_handler: RefCell<Option<(ferroui_base::WeakRef<TopLevel>, RoutedEventHandlerToken)>>,

    activated: Callback<dyn Fn()>,
    deactivated: Callback<dyn Fn()>,
    position_changed: Callback<dyn Fn(PixelPoint)>,
    window_state_changed: Callback<dyn Fn(WindowState)>,
    closing: Callback<dyn Fn(WindowCloseReason) -> bool>,
    got_input_when_disabled: Callback<dyn Fn()>,
    extend_client_area_changed: Callback<dyn Fn(bool)>,
    drawn_decorations_request_changed: Callback<dyn Fn()>,
    allowed_window_actions_changed: Callback<dyn Fn(PlatformAllowedWindowActions)>,
}

fn next_z_rank() -> i64 {
    Z_ORDER_COUNTER.with(|counter| {
        let next = counter.get() + 1;
        counter.set(next);
        next
    })
}

fn window_state_to_i32(state: WindowState) -> i32 {
    match state {
        WindowState::Normal => 0,
        WindowState::Minimized => 1,
        WindowState::Maximized => 2,
        WindowState::FullScreen => 3,
    }
}

fn window_state_from_i32(code: i32) -> WindowState {
    match code {
        1 => WindowState::Minimized,
        2 => WindowState::Maximized,
        3 => WindowState::FullScreen,
        _ => WindowState::Normal,
    }
}

fn decorations_to_i32(decorations: WindowDecorations) -> i32 {
    match decorations {
        WindowDecorations::None => 0,
        WindowDecorations::BorderOnly => 1,
        WindowDecorations::Full => 2,
    }
}

fn edge_to_i32(edge: WindowEdge) -> i32 {
    match edge {
        WindowEdge::NorthWest => 0,
        WindowEdge::North => 1,
        WindowEdge::NorthEast => 2,
        WindowEdge::West => 3,
        WindowEdge::East => 4,
        WindowEdge::SouthWest => 5,
        WindowEdge::South => 6,
        WindowEdge::SouthEast => 7,
    }
}

fn theme_to_i32(theme: Option<PlatformThemeVariant>) -> i32 {
    match theme {
        Some(PlatformThemeVariant::Light) => 1,
        Some(PlatformThemeVariant::Dark) => 2,
        None => 0,
    }
}

fn close_reason_from_i32(code: i32) -> WindowCloseReason {
    match code {
        2 => WindowCloseReason::OwnerWindowClosing,
        3 => WindowCloseReason::ApplicationShutdown,
        4 => WindowCloseReason::OSShutdown,
        _ => WindowCloseReason::WindowClosing,
    }
}

impl BrowserWindowImpl {
    /// Creates a new browser window implementation (does not call `window.open()`
    /// until [`IWindowBaseImpl::show`] is invoked).
    pub fn new() -> Rc<Self> {
        let window_id = NEXT_WINDOW_ID.with(|last| {
            let id = last.get() + 1;
            last.set(id);
            id
        });
        let initial_size = Size::new(800.0, 600.0);
        let inner = BrowserTopLevelImpl::new_deferred(initial_size);

        let this = Rc::new(Self {
            window_id,
            inner,
            host_kind: Cell::new(BrowserWindowHostKind::Pending),
            shown: Cell::new(false),
            disposed: Cell::new(false),
            title: RefCell::new(String::new()),
            window_key: RefCell::new(String::new()),
            route: RefCell::new(None),
            icon_data_url: RefCell::new(None),
            theme_variant: Cell::new(None),
            position: Cell::new(PixelPoint::default()),
            has_position: Cell::new(false),
            requested_size: Cell::new(initial_size),
            min_size: Cell::new(Size::new(0.0, 0.0)),
            max_size: Cell::new(Size::new(f64::INFINITY, f64::INFINITY)),
            window_state: Cell::new(WindowState::Normal),
            decorations: Cell::new(WindowDecorations::Full),
            can_resize: Cell::new(true),
            can_minimize: Cell::new(true),
            can_maximize: Cell::new(true),
            show_in_taskbar: Cell::new(true),
            topmost: Cell::new(false),
            enabled: Cell::new(true),
            z_rank: Cell::new(next_z_rank()),
            parent: RefCell::new(None),
            accessibility: RefCell::new(None),
            pending_accessibility_host: RefCell::new(None),
            input_root: RefCell::new(None),
            top_level_ref: RefCell::new(None),
            got_focus_handler: RefCell::new(None),
            activated: RefCell::new(None),
            deactivated: RefCell::new(None),
            position_changed: RefCell::new(None),
            window_state_changed: RefCell::new(None),
            closing: RefCell::new(None),
            got_input_when_disabled: RefCell::new(None),
            extend_client_area_changed: RefCell::new(None),
            drawn_decorations_request_changed: RefCell::new(None),
            allowed_window_actions_changed: RefCell::new(None),
        });

        WINDOWS.with(|map| map.borrow_mut().insert(window_id, Rc::downgrade(&this)));
        this
    }

    /// Looks up a live [`BrowserWindowImpl`] by its window id.
    pub fn try_get_window(window_id: i32) -> Option<Rc<Self>> {
        WINDOWS.with(|map| map.borrow().get(&window_id).and_then(Weak::upgrade))
    }

    /// The unique id of this browser window.
    pub fn window_id(&self) -> i32 {
        self.window_id
    }

    /// How this window is currently hosted (`MainPage`, `Popup`, `InPageOverlay`, or `Pending`).
    pub fn host_kind(&self) -> BrowserWindowHostKind {
        self.host_kind.get()
    }

    /// Whether this window is currently backed by a live, open browser popup window.
    pub fn is_popup_open(&self) -> bool {
        self.host_kind.get() == BrowserWindowHostKind::Popup
            && !self.disposed.get()
            && window_helper::is_popup_window_open(self.window_id)
    }

    /// Sets an optional application key used when serializing window snapshots in [`BrowserAppState`].
    pub fn set_window_key(&self, key: impl Into<String>) {
        *self.window_key.borrow_mut() = key.into();
    }

    /// Sets an optional route tag stored in [`BrowserWindowSnapshot`].
    pub fn set_route(&self, route: Option<String>) {
        *self.route.borrow_mut() = route;
    }

    /// Promotes an `InPageOverlay` fallback window to a real browser popup window.
    /// Must be called from a user gesture so browser popup blockers allow `window.open`.
    pub fn promote_to_browser_window(&self) -> bool {
        if self.disposed.get() || self.host_kind.get() != BrowserWindowHostKind::InPageOverlay {
            return false;
        }
        window_helper::promote_overlay_to_popup(self.window_id)
    }

    /// The container DOM element of this window, if currently attached.
    pub(crate) fn container(&self) -> Option<JsObject> {
        self.inner.container()
    }

    /// The element bridge of this window (native pickers/selects/autofill), if attached.
    pub fn element_bridge(&self) -> Option<Rc<BrowserElementBridge>> {
        self.inner.element_bridge()
    }

    /// Computes monotonic z-order ranks for `windows` (higher = closer to front;
    /// topmost windows rank above non-topmost windows).
    pub(crate) fn fill_z_order(windows: &[Rc<dyn IWindowImpl>], z_order: &mut [i64]) {
        const TOPMOST_OFFSET: i64 = 1_i64 << 48;
        for (window, slot) in windows.iter().zip(z_order.iter_mut()) {
            if let Some(browser_win) = window.as_any().downcast_ref::<BrowserWindowImpl>() {
                let base = browser_win.z_rank.get();
                *slot = if browser_win.topmost.get() { base + TOPMOST_OFFSET } else { base };
            } else {
                *slot = 0;
            }
        }
    }

    /// Produces a [`BrowserWindowSnapshot`] of this window's current state.
    pub fn snapshot(&self) -> BrowserWindowSnapshot {
        let pos = self.position();
        let size = ITopLevelImpl::client_size(self);
        BrowserWindowSnapshot {
            id: self.window_id,
            key: self.window_key.borrow().clone(),
            title: self.title.borrow().clone(),
            x: pos.x,
            y: pos.y,
            width: size.width.round() as i32,
            height: size.height.round() as i32,
            state: window_state_to_i32(self.window_state.get()),
            host_kind: self.host_kind.get(),
            route: self.route.borrow().clone(),
        }
    }

    pub(crate) fn all_open_snapshots() -> Vec<BrowserWindowSnapshot> {
        WINDOWS.with(|map| {
            map.borrow()
                .values()
                .filter_map(Weak::upgrade)
                .filter(|w| !w.disposed.get() && w.shown.get() && w.host_kind.get() != BrowserWindowHostKind::Pending)
                .map(|w| w.snapshot())
                .collect()
        })
    }

    pub(crate) fn open_window_count() -> usize {
        WINDOWS.with(|map| {
            map.borrow()
                .values()
                .filter_map(Weak::upgrade)
                .filter(|w| !w.disposed.get() && w.shown.get() && w.host_kind.get() != BrowserWindowHostKind::Pending)
                .count()
        })
    }

    pub(crate) fn promote_all_overlay_windows() -> usize {
        let overlays: Vec<Rc<Self>> = WINDOWS.with(|map| {
            map.borrow()
                .values()
                .filter_map(Weak::upgrade)
                .filter(|w| !w.disposed.get() && w.shown.get() && w.host_kind.get() == BrowserWindowHostKind::InPageOverlay)
                .collect()
        });
        let mut count = 0;
        for win in overlays {
            if win.promote_to_browser_window() {
                count += 1;
            }
        }
        count
    }

    fn claim_main_page_element_id(&self, activate: bool, is_dialog: bool) -> Option<String> {
        // Dialogs and non-activatable frameless transient overlays never claim `#out`.
        if is_dialog || (!activate && !self.show_in_taskbar.get() && self.decorations.get() == WindowDecorations::None) {
            return None;
        }
        let opts = FerroLocator::current().get_service::<BrowserPlatformOptions>().unwrap_or_default();
        let element_id = opts.main_window_element_id.clone()?;
        let claimed = MAIN_PAGE_WINDOW_ID.with(|slot| {
            if slot.get().is_none() || slot.get() == Some(self.window_id) {
                slot.set(Some(self.window_id));
                true
            } else {
                false
            }
        });
        claimed.then_some(element_id)
    }

    fn detach_got_focus_handler(&self) {
        let existing = self.got_focus_handler.borrow_mut().take();
        if let Some((weak_tl, token)) = existing {
            if let Some(tl) = weak_tl.upgrade() {
                tl.remove_handler(InputElement::got_focus_event(), token);
            }
        }
    }

    fn attach_opened_host(&self, host: window_helper::OpenedWindowHost) {
        let kind = BrowserWindowHostKind::from_i32(host.host_kind);
        self.host_kind.set(kind);
        if host.blocked {
            return;
        }

        if let (Some(container), Some(native_host), Some(input_element)) =
            (host.container.clone(), host.native_host, host.input_element)
        {
            let already_attached = self.inner.container().as_ref().is_some_and(|existing| existing == &container);
            if !already_attached {
                self.inner.attach_host(container.clone(), native_host, input_element);

                if let Some(a11y_host) = host.accessibility_host {
                    *self.pending_accessibility_host.borrow_mut() = Some(a11y_host);
                    self.try_init_accessibility();
                }

                // On the main page window, dismiss the page's splash screen as soon as
                // the first frame has actually been rendered (matching `FerroView`).
                if kind == BrowserWindowHostKind::MainPage {
                    if let Some(surface) = self.inner.surface() {
                        let host_for_splash = container.clone();
                        surface.shared().on_first_frame(Box::new(move || {
                            let splash = dom_helper::get_elements_by_class_name("ferroui-splash", &host_for_splash)
                                .or_else(|| {
                                    dom_helper::get_element_by_id("ferroui-splash", &BrowserWindowingPlatform::global_this())
                                });
                            if let Some(splash) = splash {
                                dom_helper::add_css_class(&splash, "splash-close");
                            }
                        }));
                    }
                }

                // Wire focus-on-TopLevel-GotFocus so DOM focus tracks FerroUI focus inside popups too.
                self.detach_got_focus_handler();
                if let Some(top_level) = self.resolve_top_level() {
                    let focus_host = container;
                    let token = top_level.add_handler(
                        InputElement::got_focus_event(),
                        move |_: &Interactive, _: &FocusChangedEventArgs| {
                            input_helper::focus_element(&focus_host);
                        },
                    );
                    *self.got_focus_handler.borrow_mut() = Some((top_level.downgrade(), token));
                }
            }
        }

        if !self.enabled.get() {
            window_helper::set_enabled(self.window_id, false);
        }

        let bounds = window_helper::get_window_bounds(self.window_id);
        if bounds[2] > 0.0 && bounds[3] > 0.0 {
            let new_pos = PixelPoint::new(bounds[0].round() as i32, bounds[1].round() as i32);
            self.position.set(new_pos);
        }
    }

    fn resolve_top_level(&self) -> Option<ferroui_base::Ref<TopLevel>> {
        let cached = self.top_level_ref.borrow().as_ref().and_then(|w| w.upgrade());
        if let Some(cached) = cached {
            return Some(cached);
        }
        let root_iface = self.input_root.borrow().clone()?;
        let root_el = root_iface.root_element();
        let resolved = root_el
            .clone()
            .cast::<TopLevel>()
            .or_else(|| root_el.parent().and_then(|p| p.cast::<TopLevel>()));
        if let Some(ref tl) = resolved {
            *self.top_level_ref.borrow_mut() = Some(tl.downgrade());
        }
        resolved
    }

    fn try_init_accessibility(&self) {
        let Some(top_level) = self.resolve_top_level() else {
            return;
        };
        let Some(container) = self.inner.container() else {
            return;
        };
        let Some(a11y_host) = self.pending_accessibility_host.borrow_mut().take() else {
            return;
        };
        let old = self.accessibility.borrow_mut().take();
        if let Some(old) = old {
            old.set_enabled(false);
        }
        let mode = FerroLocator::current()
            .get_service::<BrowserPlatformOptions>()
            .map(|options| options.accessibility)
            .unwrap_or_default();
        let a11y = BrowserAccessibility::new(top_level, self.inner.top_level_id(), a11y_host, &container, mode);
        *self.accessibility.borrow_mut() = Some(a11y);
    }

    // --- Callbacks invoked from `BrowserWindowManager` via `interop::window_helper` ---

    pub(crate) fn on_activated_from_js(&self) {
        self.z_rank.set(next_z_rank());
        let cb = self.activated.borrow().clone();
        if let Some(cb) = cb {
            cb();
        }
    }

    pub(crate) fn on_deactivated_from_js(&self) {
        let cb = self.deactivated.borrow().clone();
        if let Some(cb) = cb {
            cb();
        }
    }

    pub(crate) fn on_position_changed_from_js(&self, x: i32, y: i32) {
        let pos = PixelPoint::new(x, y);
        if self.position.get() != pos {
            self.position.set(pos);
            let cb = self.position_changed.borrow().clone();
            if let Some(cb) = cb {
                cb(pos);
            }
        }
    }

    pub(crate) fn on_window_state_changed_from_js(&self, state: i32) {
        let next = window_state_from_i32(state);
        if self.window_state.get() != next {
            self.window_state.set(next);
            let cb = self.window_state_changed.borrow().clone();
            if let Some(cb) = cb {
                cb(next);
            }
        }
    }

    pub(crate) fn on_closing_from_js(&self, reason: i32) -> bool {
        let cb = self.closing.borrow().clone();
        if let Some(cb) = cb {
            return cb(close_reason_from_i32(reason));
        }
        false
    }

    pub(crate) fn on_closed_from_js(&self) {
        if self.disposed.get() {
            return;
        }
        self.dispose();
    }

    pub(crate) fn on_got_input_when_disabled_from_js(&self) {
        let cb = self.got_input_when_disabled.borrow().clone();
        if let Some(cb) = cb {
            cb();
        }
    }

    pub(crate) fn on_host_changed_from_js(&self, host: window_helper::OpenedWindowHost) {
        if self.disposed.get() {
            return;
        }
        self.attach_opened_host(host);
        if let Some(state) = BrowserAppState::current() {
            state.notify_window_host_changed(self.window_id, self.host_kind.get());
        }
    }
}

impl IDisposable for BrowserWindowImpl {
    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.shown.set(false);
        self.host_kind.set(BrowserWindowHostKind::Pending);
        MAIN_PAGE_WINDOW_ID.with(|slot| {
            if slot.get() == Some(self.window_id) {
                slot.set(None);
            }
        });
        WINDOWS.with(|map| map.borrow_mut().remove(&self.window_id));

        let closed_cb = self.inner.closed();
        self.inner.set_closed(None);

        self.detach_got_focus_handler();
        let a11y = self.accessibility.borrow_mut().take();
        if let Some(a11y) = a11y {
            a11y.set_enabled(false);
        }
        *self.pending_accessibility_host.borrow_mut() = None;
        *self.input_root.borrow_mut() = None;
        *self.top_level_ref.borrow_mut() = None;
        self.inner.dispose();
        window_helper::close_window(self.window_id);

        if let Some(lifetime) = FerroLocator::current().get_service::<BrowserActivatableLifetime>() {
            lifetime.on_window_closed(self.window_id);
        }

        if let Some(cb) = closed_cb {
            cb();
        }

        if let Some(state) = BrowserAppState::current() {
            state.notify_window_closed(self.window_id);
        }
    }
}

impl Drop for BrowserWindowImpl {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.dispose();
        }
    }
}

impl IOptionalFeatureProvider for BrowserWindowImpl {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        self.inner.try_get_feature(feature_type)
    }
}

impl ITopLevelImpl for BrowserWindowImpl {
    fn desktop_scaling(&self) -> f64 {
        self.inner.desktop_scaling()
    }

    fn handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        self.inner.handle()
    }

    fn client_size(&self) -> Size {
        if self.inner.container().is_some() {
            self.inner.client_size()
        } else {
            self.requested_size.get()
        }
    }

    fn render_scaling(&self) -> f64 {
        self.inner.render_scaling()
    }

    fn surfaces(&self) -> Vec<Arc<dyn IPlatformRenderSurface>> {
        self.inner.surfaces()
    }

    fn render_surfaces(&self) -> Arc<dyn Fn() -> Vec<Arc<dyn IPlatformRenderSurface>> + Send + Sync> {
        self.inner.render_surfaces()
    }

    fn compositor(&self) -> Option<Rc<Compositor>> {
        self.inner.compositor()
    }

    fn input(&self) -> Option<Rc<dyn Fn(Rc<dyn IRawInputEventArgs>)>> {
        self.inner.input()
    }

    fn set_input(&self, value: Option<Rc<dyn Fn(Rc<dyn IRawInputEventArgs>)>>) {
        self.inner.set_input(value);
    }

    fn paint(&self) -> Option<Rc<dyn Fn(Rect)>> {
        self.inner.paint()
    }

    fn set_paint(&self, value: Option<Rc<dyn Fn(Rect)>>) {
        self.inner.set_paint(value);
    }

    fn resized(&self) -> Option<Rc<dyn Fn(Size, WindowResizeReason)>> {
        self.inner.resized()
    }

    fn set_resized(&self, value: Option<Rc<dyn Fn(Size, WindowResizeReason)>>) {
        self.inner.set_resized(value);
    }

    fn scaling_changed(&self) -> Option<Rc<dyn Fn(f64)>> {
        self.inner.scaling_changed()
    }

    fn set_scaling_changed(&self, value: Option<Rc<dyn Fn(f64)>>) {
        self.inner.set_scaling_changed(value);
    }

    fn transparency_level_changed(&self) -> Option<Rc<dyn Fn(WindowTransparencyLevel)>> {
        self.inner.transparency_level_changed()
    }

    fn set_transparency_level_changed(&self, value: Option<Rc<dyn Fn(WindowTransparencyLevel)>>) {
        self.inner.set_transparency_level_changed(value);
    }

    fn set_input_root(&self, input_root: Rc<dyn IInputRoot>) {
        // `PresentationSource::new` invokes `set_input_root` before assigning `root_visual`,
        // so store the handle and resolve `TopLevel` lazily once the window is constructed/shown.
        *self.input_root.borrow_mut() = Some(input_root.clone());
        *self.top_level_ref.borrow_mut() = None;
        self.inner.set_input_root(input_root);
    }

    fn point_to_client(&self, point: PixelPoint) -> Point {
        if self.shown.get() {
            let (ox, oy) = window_helper::get_client_screen_origin(self.window_id);
            if ox != 0.0 || oy != 0.0 || cfg!(target_arch = "wasm32") {
                return Point::new(point.x as f64 - ox, point.y as f64 - oy);
            }
        }
        let pos = self.position.get();
        Point::new((point.x - pos.x) as f64, (point.y - pos.y) as f64)
    }

    fn point_to_screen(&self, point: Point) -> PixelPoint {
        if self.shown.get() {
            let (ox, oy) = window_helper::get_client_screen_origin(self.window_id);
            if ox != 0.0 || oy != 0.0 || cfg!(target_arch = "wasm32") {
                return PixelPoint::new((ox + point.x).round() as i32, (oy + point.y).round() as i32);
            }
        }
        let pos = self.position.get();
        PixelPoint::new(pos.x + point.x.round() as i32, pos.y + point.y.round() as i32)
    }

    fn client_to_screen_transform(&self) -> Option<Matrix> {
        let (ox, oy) = if self.shown.get() && cfg!(target_arch = "wasm32") {
            window_helper::get_client_screen_origin(self.window_id)
        } else {
            let pos = self.position.get();
            (pos.x as f64, pos.y as f64)
        };
        Some(Matrix::new(1.0, 0.0, 0.0, 1.0, ox, oy))
    }

    fn set_cursor(&self, cursor: Option<Rc<dyn ICursorImpl>>) {
        self.inner.set_cursor(cursor);
    }

    fn closed(&self) -> Option<Rc<dyn Fn()>> {
        self.inner.closed()
    }

    fn set_closed(&self, value: Option<Rc<dyn Fn()>>) {
        self.inner.set_closed(value);
    }

    fn lost_focus(&self) -> Option<Rc<dyn Fn()>> {
        self.inner.lost_focus()
    }

    fn set_lost_focus(&self, value: Option<Rc<dyn Fn()>>) {
        self.inner.set_lost_focus(value);
    }

    fn create_popup(&self) -> Option<Rc<dyn IPopupImpl>> {
        None
    }

    fn set_transparency_level_hint(&self, transparency_levels: &[WindowTransparencyLevel]) {
        self.inner.set_transparency_level_hint(transparency_levels);
    }

    fn transparency_level(&self) -> WindowTransparencyLevel {
        self.inner.transparency_level()
    }

    fn acrylic_compensation_levels(&self) -> AcrylicPlatformCompensationLevels {
        self.inner.acrylic_compensation_levels()
    }

    fn set_frame_theme_variant(&self, theme_variant: Option<PlatformThemeVariant>) {
        self.theme_variant.set(theme_variant);
        if self.shown.get() {
            window_helper::set_theme_variant(self.window_id, theme_to_i32(theme_variant));
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IWindowBaseImpl for BrowserWindowImpl {
    fn frame_size(&self) -> Option<Size> {
        if self.shown.get() && cfg!(target_arch = "wasm32") {
            let bounds = window_helper::get_window_bounds(self.window_id);
            if bounds[4] > 0.0 && bounds[5] > 0.0 {
                return Some(Size::new(bounds[4], bounds[5]));
            }
        }
        Some(ITopLevelImpl::client_size(self))
    }

    fn show(&self, activate: bool, is_dialog: bool) {
        if self.disposed.get() {
            return;
        }
        let host_element_id = self.claim_main_page_element_id(activate, is_dialog);
        let opts = FerroLocator::current().get_service::<BrowserPlatformOptions>().unwrap_or_default();
        let pos = self.position.get();
        let size = self.requested_size.get();
        let min_s = self.min_size.get();
        let max_s = self.max_size.get();
        let title = self.title.borrow().clone();
        let icon_url = self.icon_data_url.borrow().clone();

        let opened = window_helper::open_window(&window_helper::OpenWindowParams {
            window_id: self.window_id,
            host_element_id: host_element_id.as_deref(),
            title: &title,
            x: pos.x as f64,
            y: pos.y as f64,
            has_position: self.has_position.get(),
            width: size.width,
            height: size.height,
            min_width: min_s.width,
            min_height: min_s.height,
            max_width: if max_s.width.is_finite() { max_s.width } else { 0.0 },
            max_height: if max_s.height.is_finite() { max_s.height } else { 0.0 },
            can_resize: self.can_resize.get(),
            decorations: decorations_to_i32(self.decorations.get()),
            activate,
            is_dialog,
            show_in_taskbar: self.show_in_taskbar.get(),
            topmost: self.topmost.get(),
            hit_test_visible: self
                .resolve_top_level()
                .map_or(true, |tl| tl.is_hit_test_visible()),
            fallback_policy: opts.browser_window_fallback.as_i32(),
            theme_variant: theme_to_i32(self.theme_variant.get()),
            icon_data_url: icon_url.as_deref(),
        });

        self.attach_opened_host(opened);

        if self.host_kind.get() != BrowserWindowHostKind::Pending {
            self.shown.set(true);
            if activate {
                self.z_rank.set(next_z_rank());
            }
            if self.window_state.get() != WindowState::Normal {
                window_helper::set_window_state(self.window_id, window_state_to_i32(self.window_state.get()));
            }
            if let Some(lifetime) = FerroLocator::current().get_service::<BrowserActivatableLifetime>() {
                lifetime.on_window_visibility_changed(self.window_id, true);
            }
            if let Some(state) = BrowserAppState::current() {
                state.notify_window_opened(self.window_id, self.host_kind.get());
            }
        }
    }

    fn hide(&self) {
        if !self.shown.get() {
            return;
        }
        self.shown.set(false);
        if self.host_kind.get() == BrowserWindowHostKind::Popup {
            self.detach_got_focus_handler();
            let a11y = self.accessibility.borrow_mut().take();
            if let Some(a11y) = a11y {
                a11y.set_enabled(false);
            }
            *self.pending_accessibility_host.borrow_mut() = None;
            self.inner.detach_host();
            self.host_kind.set(BrowserWindowHostKind::Pending);
        }
        window_helper::hide_window(self.window_id);
        if let Some(lifetime) = FerroLocator::current().get_service::<BrowserActivatableLifetime>() {
            lifetime.on_window_visibility_changed(self.window_id, false);
            lifetime.on_window_deactivated(self.window_id);
        }
    }

    fn position(&self) -> PixelPoint {
        if self.shown.get() && cfg!(target_arch = "wasm32") {
            let bounds = window_helper::get_window_bounds(self.window_id);
            let live = PixelPoint::new(bounds[0].round() as i32, bounds[1].round() as i32);
            self.position.set(live);
            return live;
        }
        self.position.get()
    }

    fn position_changed(&self) -> Option<Rc<dyn Fn(PixelPoint)>> {
        self.position_changed.borrow().clone()
    }

    fn set_position_changed(&self, value: Option<Rc<dyn Fn(PixelPoint)>>) {
        *self.position_changed.borrow_mut() = value;
    }

    fn activate(&self) {
        if !self.shown.get() || self.disposed.get() {
            return;
        }
        self.z_rank.set(next_z_rank());
        window_helper::activate(self.window_id);
    }

    fn deactivated(&self) -> Option<Rc<dyn Fn()>> {
        self.deactivated.borrow().clone()
    }

    fn set_deactivated(&self, value: Option<Rc<dyn Fn()>>) {
        *self.deactivated.borrow_mut() = value;
    }

    fn activated(&self) -> Option<Rc<dyn Fn()>> {
        self.activated.borrow().clone()
    }

    fn set_activated(&self, value: Option<Rc<dyn Fn()>>) {
        *self.activated.borrow_mut() = value;
    }

    fn max_auto_size_hint(&self) -> Size {
        Size::new(4096.0, 4096.0)
    }

    fn set_topmost(&self, value: bool) {
        self.topmost.set(value);
        if self.shown.get() {
            window_helper::set_topmost(self.window_id, value);
        }
    }
}

impl IWindowImpl for BrowserWindowImpl {
    fn window_state(&self) -> WindowState {
        self.window_state.get()
    }

    fn set_window_state(&self, value: WindowState) {
        let previous = self.window_state.get();
        self.window_state.set(value);
        if self.shown.get() {
            window_helper::set_window_state(self.window_id, window_state_to_i32(value));
        } else if previous != value {
            let cb = self.window_state_changed.borrow().clone();
            if let Some(cb) = cb {
                cb(value);
            }
        }
    }

    fn window_state_getter_is_usable(&self) -> bool {
        true
    }

    fn window_state_changed(&self) -> Option<Rc<dyn Fn(WindowState)>> {
        self.window_state_changed.borrow().clone()
    }

    fn set_window_state_changed(&self, value: Option<Rc<dyn Fn(WindowState)>>) {
        *self.window_state_changed.borrow_mut() = value;
    }

    fn set_title(&self, title: Option<&str>) {
        let title = title.unwrap_or_default().to_string();
        *self.title.borrow_mut() = title.clone();
        if self.shown.get() {
            window_helper::set_title(self.window_id, &title);
        }
    }

    fn set_parent(&self, parent: Option<Rc<dyn IWindowImpl>>) {
        let weak_parent = parent.and_then(|p| {
            p.as_any()
                .downcast_ref::<BrowserWindowImpl>()
                .and_then(|bw| BrowserWindowImpl::try_get_window(bw.window_id))
                .map(|rc| Rc::downgrade(&rc))
        });
        *self.parent.borrow_mut() = weak_parent;
    }

    fn set_enabled(&self, enable: bool) {
        self.enabled.set(enable);
        if self.shown.get() {
            window_helper::set_enabled(self.window_id, enable);
        }
    }

    fn got_input_when_disabled(&self) -> Option<Rc<dyn Fn()>> {
        self.got_input_when_disabled.borrow().clone()
    }

    fn set_got_input_when_disabled(&self, value: Option<Rc<dyn Fn()>>) {
        *self.got_input_when_disabled.borrow_mut() = value;
    }

    fn set_window_decorations(&self, enabled: WindowDecorations) {
        self.decorations.set(enabled);
    }

    fn set_icon(&self, icon: Option<Rc<dyn IWindowIconImpl>>) {
        let data_url = icon.and_then(|icon| {
            let mut buf = Vec::new();
            icon.save(&mut buf).ok()?;
            icon_bytes_to_data_url(&buf)
        });
        *self.icon_data_url.borrow_mut() = data_url.clone();
        if self.shown.get() {
            window_helper::set_icon(self.window_id, data_url.as_deref());
        }
    }

    fn show_taskbar_icon(&self, value: bool) {
        self.show_in_taskbar.set(value);
    }

    fn can_resize(&self, value: bool) {
        self.can_resize.set(value);
    }

    fn set_can_minimize(&self, value: bool) {
        self.can_minimize.set(value);
    }

    fn set_can_maximize(&self, value: bool) {
        self.can_maximize.set(value);
    }

    fn closing(&self) -> Option<Rc<dyn Fn(WindowCloseReason) -> bool>> {
        self.closing.borrow().clone()
    }

    fn set_closing(&self, value: Option<Rc<dyn Fn(WindowCloseReason) -> bool>>) {
        *self.closing.borrow_mut() = value;
    }

    fn is_client_area_extended_to_decorations(&self) -> bool {
        false
    }

    fn extend_client_area_to_decorations_changed(&self) -> Option<Rc<dyn Fn(bool)>> {
        self.extend_client_area_changed.borrow().clone()
    }

    fn set_extend_client_area_to_decorations_changed(&self, value: Option<Rc<dyn Fn(bool)>>) {
        *self.extend_client_area_changed.borrow_mut() = value;
    }

    fn needs_managed_decorations(&self) -> bool {
        false
    }

    fn requested_drawn_decorations(&self) -> PlatformRequestedDrawnDecoration {
        PlatformRequestedDrawnDecoration::NONE
    }

    fn drawn_decorations_request_changed(&self) -> Option<Rc<dyn Fn()>> {
        self.drawn_decorations_request_changed.borrow().clone()
    }

    fn set_drawn_decorations_request_changed(&self, value: Option<Rc<dyn Fn()>>) {
        *self.drawn_decorations_request_changed.borrow_mut() = value;
    }

    fn extended_margins(&self) -> Thickness {
        Thickness::default()
    }

    fn off_screen_margin(&self) -> Thickness {
        Thickness::default()
    }

    fn begin_move_drag(&self, _e: &PointerPressedEventArgs) {
        if self.shown.get() {
            window_helper::begin_move_drag(self.window_id);
        }
    }

    fn begin_resize_drag(&self, edge: WindowEdge, _e: &PointerPressedEventArgs) {
        if self.shown.get() && self.can_resize.get() {
            window_helper::begin_resize_drag(self.window_id, edge_to_i32(edge));
        }
    }

    fn resize(&self, client_size: Size, reason: WindowResizeReason) {
        if !client_size.width.is_finite() || !client_size.height.is_finite() {
            return;
        }
        let clamped = Size::new(
            client_size.width.max(1.0),
            client_size.height.max(1.0),
        );
        self.requested_size.set(clamped);
        self.inner.set_client_size_hint(clamped);
        if self.shown.get() {
            window_helper::resize_window(self.window_id, clamped.width, clamped.height);
        } else if let Some(resized) = self.inner.resized() {
            resized(clamped, reason);
        }
    }

    fn move_(&self, point: PixelPoint) {
        self.has_position.set(true);
        let old = self.position.get();
        self.position.set(point);
        if self.shown.get() {
            window_helper::move_window(self.window_id, point.x as f64, point.y as f64);
        } else if old != point {
            let cb = self.position_changed.borrow().clone();
            if let Some(cb) = cb {
                cb(point);
            }
        }
    }

    fn set_min_max_size(&self, min_size: Size, max_size: Size) {
        self.min_size.set(min_size);
        self.max_size.set(max_size);
    }

    fn set_extend_client_area_to_decorations_hint(&self, _extend_into_client_area_hint: bool) {}

    fn set_extend_client_area_title_bar_height_hint(&self, _title_bar_height: f64) {}

    fn allowed_window_actions(&self) -> PlatformAllowedWindowActions {
        let mut actions = PlatformAllowedWindowActions::NONE;
        if self.can_minimize.get() {
            actions |= PlatformAllowedWindowActions::MINIMIZE;
        }
        if self.can_maximize.get() {
            actions |= PlatformAllowedWindowActions::MAXIMIZE | PlatformAllowedWindowActions::FULLSCREEN;
        }
        actions
    }

    fn allowed_window_actions_changed(&self) -> Option<Rc<dyn Fn(PlatformAllowedWindowActions)>> {
        self.allowed_window_actions_changed.borrow().clone()
    }

    fn set_allowed_window_actions_changed(&self, value: Option<Rc<dyn Fn(PlatformAllowedWindowActions)>>) {
        *self.allowed_window_actions_changed.borrow_mut() = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::rendering::testing::ManualRenderLoop;
    use ferroui_base::rendering::IRenderLoop;
    use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};

    fn start_test_app() -> UnitTestApplicationScope {
        let app = UnitTestApplication::start(TestServices::new());
        let render_loop: Arc<dyn IRenderLoop> = ManualRenderLoop::new();
        FerroLocator::current_mutable().bind_to_self(Rc::new(render_loop));
        app
    }

    #[test]
    fn browser_window_impl_tracks_geometry_state_and_z_order() {
        let _app = start_test_app();
        let w1 = BrowserWindowImpl::new();
        let w2 = BrowserWindowImpl::new();

        w1.set_title(Some("Main"));
        w1.move_(PixelPoint::new(100, 120));
        w1.resize(Size::new(640.0, 480.0), WindowResizeReason::Application);
        w1.show(true, false);

        w2.set_title(Some("Floating"));
        w2.move_(PixelPoint::new(250, 180));
        w2.resize(Size::new(400.0, 300.0), WindowResizeReason::Application);
        w2.show(true, false);

        assert_eq!(1.0, w1.desktop_scaling());
        assert_eq!(PixelPoint::new(100, 120), w1.position());
        assert_eq!(Size::new(640.0, 480.0), w1.client_size());
        assert_eq!(PixelPoint::new(110, 145), w1.point_to_screen(Point::new(10.0, 25.0)));
        assert_eq!(Point::new(10.0, 25.0), w1.point_to_client(PixelPoint::new(110, 145)));

        let windows: Vec<Rc<dyn IWindowImpl>> = vec![w1.clone(), w2.clone()];
        let mut z = [0_i64; 2];
        BrowserWindowImpl::fill_z_order(&windows, &mut z);
        assert!(z[1] > z[0], "most recently activated window should rank higher");

        w1.activate();
        BrowserWindowImpl::fill_z_order(&windows, &mut z);
        assert!(z[0] > z[1], "activating w1 should bring it above w2");

        w2.set_topmost(true);
        BrowserWindowImpl::fill_z_order(&windows, &mut z);
        assert!(z[1] > z[0], "topmost window should outrank non-topmost windows");

        w1.dispose();
        w2.dispose();
    }

    #[test]
    fn frameless_non_activatable_window_uses_in_page_overlay_host() {
        let _app = start_test_app();
        let preview = BrowserWindowImpl::new();
        preview.set_window_decorations(WindowDecorations::None);
        preview.show_taskbar_icon(false);
        preview.show(false, false);

        assert_eq!(BrowserWindowHostKind::InPageOverlay, preview.host_kind());
        preview.dispose();
    }

    #[test]
    fn first_window_claims_main_page_element_when_configured() {
        let _app = start_test_app();
        let mut opts = BrowserPlatformOptions::default();
        opts.main_window_element_id = Some("out".to_string());
        FerroLocator::current_mutable().bind_to_self(Rc::new(opts));

        let main_win = BrowserWindowImpl::new();
        main_win.show(true, false);
        assert_eq!(BrowserWindowHostKind::MainPage, main_win.host_kind());

        let child_win = BrowserWindowImpl::new();
        child_win.show(true, false);
        assert_eq!(BrowserWindowHostKind::Popup, child_win.host_kind());

        child_win.dispose();
        main_win.dispose();
    }

    #[test]
    fn reentrant_callbacks_do_not_panic_on_refcell_borrow() {
        let _app = start_test_app();
        let win = BrowserWindowImpl::new();

        let w_clone = win.clone();
        win.set_activated(Some(Rc::new(move || {
            w_clone.set_activated(None);
        })));
        win.on_activated_from_js();
        assert!(win.activated().is_none());

        let w_clone = win.clone();
        win.set_closing(Some(Rc::new(move |_| {
            w_clone.set_closing(None);
            false
        })));
        assert!(!win.on_closing_from_js(1));
        assert!(win.closing().is_none());

        let w_clone = win.clone();
        win.set_position_changed(Some(Rc::new(move |_| {
            w_clone.set_position_changed(None);
        })));
        win.move_(PixelPoint::new(42, 84));
        assert!(win.position_changed().is_none());

        let w_clone = win.clone();
        win.set_window_state_changed(Some(Rc::new(move |_| {
            w_clone.set_window_state_changed(None);
        })));
        win.set_window_state(WindowState::Maximized);
        assert!(win.window_state_changed().is_none());

        win.dispose();
    }

    #[test]
    fn hide_and_dispose_update_activatable_lifetime() {
        let _app = start_test_app();
        let lifetime = BrowserActivatableLifetime::new();
        FerroLocator::current_mutable().bind_to_self(lifetime.clone());

        let win = BrowserWindowImpl::new();
        win.show(true, false);
        assert_eq!(1, lifetime.visible_window_count());

        win.hide();
        assert_eq!(0, lifetime.visible_window_count());

        win.show(true, false);
        assert_eq!(1, lifetime.visible_window_count());

        win.dispose();
        assert_eq!(0, lifetime.visible_window_count());
        assert_eq!(None, lifetime.active_window_id());
    }

    #[test]
    fn dispose_invokes_closed_once() {
        let _app = start_test_app();
        let win = BrowserWindowImpl::new();
        let closed_count = Rc::new(Cell::new(0_u32));
        let count_clone = closed_count.clone();
        win.set_closed(Some(Rc::new(move || {
            count_clone.set(count_clone.get() + 1);
        })));
        win.show(true, false);

        win.dispose();
        assert_eq!(1, closed_count.get());
        // Calling dispose again must be idempotent and not re-invoke closed().
        win.dispose();
        assert_eq!(1, closed_count.get());
    }
}
