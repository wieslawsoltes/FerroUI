//! What the windows of the backend share on the UI thread (the port of
//! `WindowImplBase.cs`).
//!
//! The reference has an abstract class the window (and the popup) derive
//! from, with an abstract nested class `Sink` their sinks derive from. Here
//! the window holds a [`WindowBaseImpl`], its sink holds a [`Sink`], and what
//! the derived classes override is the trait [`ISinkOwner`].

use crate::screens::wayland_output_snapshot::WaylandOutputId;
use crate::server::persistent::i_w_surface::IWSurface;
use crate::server::persistent::i_w_xdg_top_level::WXdgShellSurfaceProxy;
use crate::server::persistent::wayland_key_info::WaylandKeyInfo;
use crate::server::transient::clipboard::wayland_offer_cookie::WaylandOfferCookie;
use crate::server::transient::rendering::wayland_vulkan_platform_graphics::WaylandVulkanSurfaceMetrics;
use crate::server::wayland_worker_client::WaylandWorkerClient;
use crate::wayland_cursor_factory::WaylandCursorImpl;
use crate::window_impl_base_drag_drop::{DragDropState, WaylandDragMotionState};
use crate::window_impl_base_keyboard::KeyRepeat;
use ferroui_accessibility_contracts::IAccessibilityNode;
use ferroui_geometry::{PixelPoint, Point, Rect, Size};
use ferroui_linux_common::raw_event_grouping::RawEventGrouper;
use ferroui_windowing_contracts::input::raw::{
    InputDeviceId, InputDeviceKind, PlatformRawInputEvent, PlatformRawInputEventKind, PlatformRawTextEvent,
    RawKeyEventType, WindowId,
};
use ferroui_windowing_contracts::input::{RawInputModifiers, WindowDecorationsElementRole};
use ferroui_windowing_contracts::platform::{ICursorImpl, WindowResizeReason, WindowTransparencyLevel};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

pub(crate) type Callback<F> = RefCell<Option<Rc<F>>>;

pub(crate) fn get<F: ?Sized>(callback: &Callback<F>) -> Option<Rc<F>> {
    callback.borrow().clone()
}

pub(crate) fn set<F: ?Sized>(callback: &Callback<F>, value: Option<Rc<F>>) {
    let old = callback.replace(value);
    drop(old);
}

/// A standalone raw input event queued through [`RawEventGrouper`].
pub(crate) type RawEvent = Rc<PlatformRawInputEvent>;

/// Wayland-internal sentinel metadata attached to queued [`PlatformRawInputEvent`] items via
/// `device_hint` so FIFO ordering through [`RawEventGrouper`] is preserved without requiring
/// UI-layer `IRawInputEventArgs` subclasses.
pub(crate) enum WaylandInternalEvent {
    KeyboardLeave,
    HeldKeyChanged { modifiers: RawInputModifiers, key: WaylandKeyInfo },
    DragMotion(Rc<WaylandDragMotionState>),
    DragOffer(Arc<WaylandOfferCookie>),
}

/// The state every window of the backend has.
pub struct WindowBaseImpl {
    client: Rc<WaylandWorkerClient>,
    render_scaling: Cell<f64>,
    current_cursor: RefCell<Option<Rc<dyn ICursorImpl>>>,
    is_enabled: Cell<bool>,
    is_disposed: Cell<bool>,
    current_output_ids: RefCell<Vec<WaylandOutputId>>,
    client_size: Cell<Size>,
    surface_metrics: Arc<WaylandVulkanSurfaceMetrics>,
    position: Cell<PixelPoint>,
    child_positions_invalidated: RefCell<Vec<Rc<dyn Fn()>>>,

    pub(crate) window_id: WindowId,
    pub(crate) closed: Callback<dyn Fn()>,
    pub(crate) lost_focus: Callback<dyn Fn()>,
    pub(crate) position_changed: Callback<dyn Fn(PixelPoint)>,
    pub(crate) activated: Callback<dyn Fn()>,
    pub(crate) deactivated: Callback<dyn Fn()>,
    pub(crate) input: Callback<dyn Fn(Rc<PlatformRawInputEvent>)>,
    pub(crate) paint: Callback<dyn Fn(Rect)>,
    pub(crate) resized: Callback<dyn Fn(Size, WindowResizeReason)>,
    pub(crate) scaling_changed: Callback<dyn Fn(f64)>,
    pub(crate) transparency_level_changed: Callback<dyn Fn(WindowTransparencyLevel)>,
    pub(crate) chrome_hit_test: Callback<dyn Fn(Point) -> Option<WindowDecorationsElementRole>>,
    pub(crate) accessibility_root: Callback<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>,
}

impl WindowBaseImpl {
    pub(crate) fn new(client: Rc<WaylandWorkerClient>) -> Self {
        Self {
            window_id: WindowId::next(),
            client,
            render_scaling: Cell::new(1.0),
            current_cursor: RefCell::new(None),
            is_enabled: Cell::new(true),
            is_disposed: Cell::new(false),
            current_output_ids: RefCell::new(Vec::new()),
            client_size: Cell::new(Size::default()),
            surface_metrics: Arc::new(WaylandVulkanSurfaceMetrics::new()),
            position: Cell::new(PixelPoint::default()),
            child_positions_invalidated: RefCell::new(Vec::new()),
            closed: RefCell::new(None),
            lost_focus: RefCell::new(None),
            position_changed: RefCell::new(None),
            activated: RefCell::new(None),
            deactivated: RefCell::new(None),
            input: RefCell::new(None),
            paint: RefCell::new(None),
            resized: RefCell::new(None),
            scaling_changed: RefCell::new(None),
            transparency_level_changed: RefCell::new(None),
            chrome_hit_test: RefCell::new(None),
            accessibility_root: RefCell::new(None),
        }
    }

    pub(crate) fn client(&self) -> &Rc<WaylandWorkerClient> {
        &self.client
    }

    pub fn render_scaling(&self) -> f64 {
        self.render_scaling.get()
    }

    /// Sets the scaling without telling anyone (the setter of `RenderScaling`, which a
    /// popup uses to start with the scaling of its parent).
    pub(crate) fn set_render_scaling(&self, value: f64) {
        self.render_scaling.set(value);
        self.surface_metrics.set_scaling(value);
    }

    /// Thread-safe surface geometry shared with the Vulkan render surface and native handle.
    pub(crate) fn surface_metrics(&self) -> Arc<WaylandVulkanSurfaceMetrics> {
        self.surface_metrics.clone()
    }

    pub(crate) fn is_enabled(&self) -> bool {
        self.is_enabled.get()
    }

    pub(crate) fn set_is_enabled(&self, value: bool) {
        self.is_enabled.set(value);
    }

    pub(crate) fn is_disposed(&self) -> bool {
        self.is_disposed.get()
    }

    /// Marks the window as disposed. Returns whether it was disposed already.
    pub(crate) fn mark_disposed(&self) -> bool {
        self.is_disposed.replace(true)
    }

    /// The outputs the surface of the window is on, in the order it entered them.
    pub fn current_output_ids(&self) -> Vec<WaylandOutputId> {
        self.current_output_ids.borrow().clone()
    }

    pub fn client_size(&self) -> Size {
        self.client_size.get()
    }

    pub(crate) fn set_client_size(&self, value: Size) {
        self.client_size.set(value);
        self.surface_metrics.set_logical_size(value);
        self.client.any_thread_wakeup_render_loop();
    }

    // Wayland doesn't expose toplevel positions, so the "screen" space is the
    // toplevel's buffer-relative logical space (DesktopScaling is 1). Popups
    // report their offset within that space.
    pub fn position(&self) -> PixelPoint {
        self.position.get()
    }

    /// Sets the position a popup derived from its last configure (the override of
    /// `Position` of the reference: a top-level keeps the default).
    pub(crate) fn set_position(&self, value: PixelPoint) {
        self.position.set(value);
    }

    pub(crate) fn point_to_client(&self, point: PixelPoint) -> Point {
        let position = self.position();
        Point::new(f64::from(point.x - position.x), f64::from(point.y - position.y))
    }

    pub(crate) fn point_to_screen(&self, point: Point) -> PixelPoint {
        let position = self.position();
        PixelPoint::new(point.x as i32 + position.x, point.y as i32 + position.y)
    }

    /// Subscribes to `ChildPositionsInvalidated`: raised when the position or the
    /// origin of the window geometry (`IPopupParent::window_geometry_origin`) changed.
    /// Child popups re-derive their own position from it, since the compositor doesn't
    /// send them a configure when only the parent moved.
    pub(crate) fn add_child_positions_invalidated(&self, handler: Rc<dyn Fn()>) {
        self.child_positions_invalidated.borrow_mut().push(handler);
    }

    /// Unsubscribes a handler given to [`Self::add_child_positions_invalidated`].
    pub(crate) fn remove_child_positions_invalidated(&self, handler: &Rc<dyn Fn()>) {
        let mut handlers = self.child_positions_invalidated.borrow_mut();
        if let Some(index) = handlers.iter().position(|h| Rc::ptr_eq(h, handler)) {
            handlers.remove(index);
        }
    }

    pub(crate) fn invalidate_child_positions(&self) {
        // A handler may subscribe or unsubscribe while it runs.
        let handlers = self.child_positions_invalidated.borrow().clone();
        for handler in handlers {
            handler();
        }
    }

    /// The cursor the window asked for, when it is one of this backend.
    pub(crate) fn current_cursor(&self) -> Option<Rc<dyn ICursorImpl>> {
        self.current_cursor.borrow().clone()
    }

    pub(crate) fn set_cursor(&self, cursor: Option<Rc<dyn ICursorImpl>>, proxy: Option<&WXdgShellSurfaceProxy>) {
        // `cursor as WaylandCursorImpl`: a cursor of another backend is no cursor.
        let cursor = cursor.filter(|cursor| cursor.as_any().is::<WaylandCursorImpl>());
        let new_id = cursor
            .as_ref()
            .and_then(|cursor| cursor.as_any().downcast_ref::<WaylandCursorImpl>())
            .map(|cursor| cursor.cursor().id());
        let prev_id = self
            .current_cursor
            .borrow()
            .as_ref()
            .and_then(|cursor| cursor.as_any().downcast_ref::<WaylandCursorImpl>())
            .map(|cursor| cursor.cursor().id());
        if new_id == prev_id {
            return;
        }
        *self.current_cursor.borrow_mut() = cursor;
        self.apply_current_cursor(proxy);
    }

    pub(crate) fn apply_current_cursor(&self, proxy: Option<&WXdgShellSurfaceProxy>) {
        let Some(proxy) = proxy else {
            return;
        };
        let cursor = self.current_cursor.borrow().clone();
        let cursor = cursor.as_ref().and_then(|cursor| cursor.as_any().downcast_ref::<WaylandCursorImpl>());
        proxy.set_cursor(cursor.map(WaylandCursorImpl::cursor));
    }

    pub(crate) fn update_scaling(&self, scale: f64) {
        if (scale - self.render_scaling.get()).abs() < 1e-6 {
            return;
        }
        self.render_scaling.set(scale);
        self.surface_metrics.set_scaling(scale);
        if let Some(scaling_changed) = get(&self.scaling_changed) {
            scaling_changed(scale);
        }
        self.client.any_thread_wakeup_render_loop();
    }

    pub(crate) fn raise_input(&self, args: RawEvent) {
        if let Some(input) = get(&self.input) {
            input(args);
        }
    }
}

/// What a window is to its sink: the members of `WindowBaseImpl` and of `Sink` the derived
/// classes of the reference override.
pub(crate) trait ISinkOwner {
    fn base(&self) -> &WindowBaseImpl;

    /// Disconnects the window from the surface of the worker.
    fn disconnect_from_surface(&self);

    /// Handles an input event that belongs to the kind of surface (the chrome of a
    /// top-level). Returns whether the event is consumed.
    fn handle_surface_specific_dispatch(&self, _args: &RawEvent) -> bool {
        false
    }

    fn on_input_while_disabled(&self) {}
}

/// The part of a sink every kind of surface has: the queue of raw input and the key repeat.
pub(crate) struct Sink {
    parent: Weak<dyn ISinkOwner>,
    is_disposed: Cell<bool>,
    raw_event_grouper: RawEventGrouper,
    pub(crate) key_repeat: KeyRepeat,
    pub(crate) drag_drop: DragDropState,
}

impl Sink {
    pub(crate) fn new(parent: Weak<dyn ISinkOwner>, client: &WaylandWorkerClient) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Sink>| {
            let dispatch = this.clone();
            Self {
                parent,
                is_disposed: Cell::new(false),
                raw_event_grouper: RawEventGrouper::new(
                    move |args| {
                        if let Some(this) = dispatch.upgrade() {
                            this.dispatch_input(args);
                        }
                    },
                    Some(client.input_dispatch_queue().clone()),
                ),
                key_repeat: KeyRepeat::new(this.clone()),
                drag_drop: DragDropState::default(),
            }
        })
    }

    pub(crate) fn parent(&self) -> Option<Rc<dyn ISinkOwner>> {
        self.parent.upgrade()
    }

    pub(crate) fn is_disposed(&self) -> bool {
        self.is_disposed.get()
    }

    pub(crate) fn dispose(&self) {
        if self.is_disposed.replace(true) {
            return;
        }
        self.key_repeat.stop();
        if let Some(parent) = self.parent() {
            parent.disconnect_from_surface();
        }
    }

    pub(crate) fn schedule_input(&self, args: RawEvent) {
        self.raw_event_grouper.handle_event(args);
    }

    fn dispatch_input(&self, args: RawEvent) {
        let Some(parent) = self.parent() else {
            return;
        };
        if self.is_disposed.get() {
            return;
        }

        if !parent.base().is_enabled() {
            parent.on_input_while_disabled();
            return;
        }

        if self.key_repeat.handle_keyboard_dispatch(&args) {
            return;
        }

        if self.handle_drag_drop_dispatch(&args) {
            return;
        }

        if parent.handle_surface_specific_dispatch(&args) {
            return;
        }

        parent.base().raise_input(args.clone());

        if self.handle_drag_drop_post_dispatch(&args) {
            return;
        }

        if args.handled() {
            return;
        }
        if let PlatformRawInputEventKind::Key(key_args) = args.kind() {
            if key_args.event_type == RawKeyEventType::KeyDown {
                // XKB supplies control symbols for keys such as Backspace and
                // Escape. They remain available to key handlers but an unhandled
                // editing key (e.g. Backspace in an empty box) inserts no text.
                if let Some(text) = key_args.key_symbol.as_ref().filter(|text| !text.chars().any(char::is_control)) {
                    parent.base().raise_input(Rc::new(PlatformRawInputEvent::new(
                        parent.base().window_id,
                        InputDeviceId::PRIMARY,
                        InputDeviceKind::Keyboard,
                        args.timestamp(),
                        PlatformRawInputEventKind::Text(PlatformRawTextEvent::new(text.clone())),
                    )));
                }
            }
        }
    }

    // Configure/close are surface-role-specific (xdg_toplevel vs xdg_popup
    // carry different payloads). The sinks of the surfaces implement the matching
    // worker→UI interface.

    pub(crate) fn on_scale_changed(&self, scale: f64) {
        if self.is_disposed.get() {
            return;
        }
        if let Some(parent) = self.parent() {
            parent.base().update_scaling(scale);
        }
    }

    pub(crate) fn on_surface_outputs_changed(&self, output_ids: Vec<WaylandOutputId>) {
        if self.is_disposed.get() {
            return;
        }
        if let Some(parent) = self.parent() {
            *parent.base().current_output_ids.borrow_mut() = output_ids;
        }
    }
}
