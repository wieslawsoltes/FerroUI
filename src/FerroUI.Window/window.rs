//! Ergonomic `WindowBuilder` and `Window` implementing `raw-window-handle` 0.6.

use crate::backend::BackendServices;
use crate::error::{Result, WindowError};
use crate::event::{translate_raw_input, ImeEvent, WindowEvent};
use crate::extras::{
    Clipboard, Cursor, DragAndDrop, FileDialog, Haptics, NativeMenu, SafeAreaInsets, Screens, SystemBackdrop,
};
use crate::popup::{Popup, PopupBuilder};
use crate::raw_handles::RawHandlesInfo;
use ferroui_accessibility_contracts::IAccessibilityNode;
use ferroui_geometry::{PixelPoint, PixelSize, Point, Rect, Size};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_platform_core::{FerroLocator, IPlatformHandle, LocatorExtensions};
use ferroui_windowing_contracts::input::platform::{IClipboard, IPlatformDragSource};
use ferroui_windowing_contracts::input::text_input::{
    ITextInputMethodClient, ITextInputMethodImpl, TextInputMethodClientEvents, TextInputOptionsData, TextSelection,
};
use ferroui_windowing_contracts::input::{
    PlatformRawInputEvent, PlatformRawInputEventKind, RawPointerEventType, WindowDragTrigger, WindowId,
};
use ferroui_windowing_contracts::menu::ITopLevelNativeMenuExporter;
use ferroui_windowing_contracts::platform::{
    IInsetsManager, IPlatformFeedback, IScreenImpl, ITopLevelImpl, IWindowBaseImpl, IWindowIconImpl, IWindowImpl,
    IWindowingPlatform, PlatformThemeVariant, WindowCloseReason, WindowDecorations, WindowEdge, WindowResizeReason,
    WindowState, WindowTransparencyLevel,
};
use ferroui_windowing_contracts::storage::IStorageProvider;
use ferroui_windowing_contracts::system_backdrops::SystemBackdropSupport;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle, WindowHandle,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

/// Shared queue receiving translated [`WindowEvent`] values from all windows owned by an event loop.
pub(crate) type WindowEventQueue = Rc<RefCell<VecDeque<(WindowId, WindowEvent)>>>;

/// Conversion trait accepted by [`Window::set_decorations`] and [`WindowBuilder::with_decorations`],
/// allowing callers to pass either a full [`WindowDecorations`] enum value or a simple `bool`
/// (`true` -> [`WindowDecorations::Full`], `false` -> [`WindowDecorations::None`]).
pub trait IntoWindowDecorations {
    fn into_window_decorations(self) -> WindowDecorations;
}

impl IntoWindowDecorations for WindowDecorations {
    #[inline]
    fn into_window_decorations(self) -> WindowDecorations {
        self
    }
}

impl IntoWindowDecorations for bool {
    #[inline]
    fn into_window_decorations(self) -> WindowDecorations {
        if self {
            WindowDecorations::Full
        } else {
            WindowDecorations::None
        }
    }
}

/// Translates a low-level [`PlatformRawInputEvent`] and enqueues it onto `queue`,
/// synthesizing [`WindowEvent::PointerEntered`] / [`WindowEvent::PointerLeft`] transitions.
pub(crate) fn dispatch_raw_input(
    queue: &WindowEventQueue,
    window_id: WindowId,
    pointer_inside: &Cell<bool>,
    raw: &PlatformRawInputEvent,
) {
    let mut emit_left: Option<WindowEvent> = None;
    if let PlatformRawInputEventKind::Pointer(p) = raw.kind() {
        match p.event_type {
            RawPointerEventType::Move => {
                if !pointer_inside.replace(true) {
                    queue.borrow_mut().push_back((
                        window_id,
                        WindowEvent::PointerEntered {
                            position: p.point.position,
                            pointer_id: p.raw_pointer_id,
                            device_id: raw.device_id(),
                            device_kind: raw.device_kind(),
                            timestamp: raw.timestamp(),
                        },
                    ));
                }
            }
            RawPointerEventType::LeaveWindow | RawPointerEventType::CancelCapture => {
                pointer_inside.set(false);
                emit_left = Some(WindowEvent::PointerLeft {
                    position: p.point.position,
                    pointer_id: p.raw_pointer_id,
                    device_id: raw.device_id(),
                    device_kind: raw.device_kind(),
                    timestamp: raw.timestamp(),
                });
            }
            _ => {}
        }
    }

    if let Some(ev) = translate_raw_input(raw) {
        queue.borrow_mut().push_back((window_id, ev));
        raw.set_handled(true);
    }
    if let Some(left_ev) = emit_left {
        queue.borrow_mut().push_back((window_id, left_ev));
    }
}

/// Standalone [`ITextInputMethodClient`] bridging platform IME preedit updates into [`WindowEvent::Ime`].
struct WindowImeClient {
    events: TextInputMethodClientEvents,
    window_id: WindowId,
    queue: WindowEventQueue,
    wake_redraw: Rc<dyn Fn()>,
    cursor_rect: Rc<Cell<Rect>>,
    selection: Cell<TextSelection>,
}

impl WindowImeClient {
    fn new(
        window_id: WindowId,
        queue: WindowEventQueue,
        wake_redraw: Rc<dyn Fn()>,
        cursor_rect: Rc<Cell<Rect>>,
    ) -> Self {
        Self {
            events: TextInputMethodClientEvents::new(),
            window_id,
            queue,
            wake_redraw,
            cursor_rect,
            selection: Cell::new(TextSelection::default()),
        }
    }
}

impl ITextInputMethodClient for WindowImeClient {
    fn events(&self) -> &TextInputMethodClientEvents {
        &self.events
    }

    fn supports_preedit(&self) -> bool {
        true
    }

    fn supports_surrounding_text(&self) -> bool {
        false
    }

    fn surrounding_text(&self) -> String {
        String::new()
    }

    fn cursor_rectangle(&self) -> Rect {
        self.cursor_rect.get()
    }

    fn selection(&self) -> TextSelection {
        self.selection.get()
    }

    fn set_selection(&self, value: TextSelection) {
        self.selection.set(value);
    }

    fn set_preedit_text(&self, preedit_text: Option<&str>) {
        self.set_preedit_text_with_cursor(preedit_text, None);
    }

    fn set_preedit_text_with_cursor(&self, preedit_text: Option<&str>, cursor_pos: Option<i32>) {
        let text = preedit_text.unwrap_or_default().to_string();
        let cursor = cursor_pos.and_then(|c| usize::try_from(c).ok()).map(|c| (c, c));
        self.queue
            .borrow_mut()
            .push_back((self.window_id, WindowEvent::Ime(ImeEvent::Preedit { text, cursor })));
        (self.wake_redraw)();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Builder for configuring a standalone native [`Window`].
pub struct WindowBuilder {
    title: Option<String>,
    inner_size: Size,
    min_inner_size: Option<Size>,
    max_inner_size: Option<Size>,
    position: Option<PixelPoint>,
    parent: Option<Rc<dyn IWindowImpl>>,
    enabled: bool,
    opacity: f64,
    resizable: bool,
    minimizable: bool,
    maximizable: bool,
    decorations: WindowDecorations,
    window_state: WindowState,
    topmost: bool,
    visible: bool,
    show_in_taskbar: bool,
    transparency_levels: Vec<WindowTransparencyLevel>,
    system_backdrop: Option<SystemBackdrop>,
    theme_variant: Option<PlatformThemeVariant>,
    extend_client_area: bool,
    title_bar_height: Option<f64>,
    icon: Option<Rc<dyn IWindowIconImpl>>,
    accessibility_root: Option<Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>>,
}

impl Default for WindowBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowBuilder {
    /// Creates a new `WindowBuilder` with standard 800×600 resizable window defaults.
    pub fn new() -> Self {
        Self {
            title: Some("FerroUI Window".to_string()),
            inner_size: Size::new(800.0, 600.0),
            min_inner_size: None,
            max_inner_size: None,
            position: None,
            parent: None,
            enabled: true,
            opacity: 1.0,
            resizable: true,
            minimizable: true,
            maximizable: true,
            decorations: WindowDecorations::Full,
            window_state: WindowState::Normal,
            topmost: false,
            visible: true,
            show_in_taskbar: true,
            transparency_levels: Vec::new(),
            system_backdrop: None,
            theme_variant: None,
            extend_client_area: false,
            title_bar_height: None,
            icon: None,
            accessibility_root: None,
        }
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_inner_size(mut self, size: Size) -> Self {
        self.inner_size = size;
        self
    }

    pub fn with_min_inner_size(mut self, size: Size) -> Self {
        self.min_inner_size = Some(size);
        self
    }

    pub fn with_max_inner_size(mut self, size: Size) -> Self {
        self.max_inner_size = Some(size);
        self
    }

    pub fn with_position(mut self, position: PixelPoint) -> Self {
        self.position = Some(position);
        self
    }

    /// Sets the owner/parent window for owned child or modal dialog windows.
    pub fn with_parent(mut self, parent: &Window) -> Self {
        self.parent = Some(Rc::clone(&parent.inner));
        self
    }

    /// Controls whether the window accepts user input initially (default `true`).
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Sets the initial window opacity in `0.0..=1.0` (default `1.0`).
    pub fn with_opacity(mut self, opacity: f64) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    pub fn with_minimizable(mut self, minimizable: bool) -> Self {
        self.minimizable = minimizable;
        self
    }

    pub fn with_maximizable(mut self, maximizable: bool) -> Self {
        self.maximizable = maximizable;
        self
    }

    pub fn with_decorations(mut self, decorations: impl IntoWindowDecorations) -> Self {
        self.decorations = decorations.into_window_decorations();
        self
    }

    pub fn with_window_state(mut self, state: WindowState) -> Self {
        self.window_state = state;
        self
    }

    pub fn with_topmost(mut self, topmost: bool) -> Self {
        self.topmost = topmost;
        self
    }

    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn with_show_in_taskbar(mut self, show: bool) -> Self {
        self.show_in_taskbar = show;
        self
    }

    pub fn with_transparency_levels(mut self, levels: Vec<WindowTransparencyLevel>) -> Self {
        self.transparency_levels = levels;
        self
    }

    pub fn with_system_backdrop(mut self, backdrop: SystemBackdrop) -> Self {
        self.system_backdrop = Some(backdrop);
        self
    }

    pub fn with_theme_variant(mut self, theme: PlatformThemeVariant) -> Self {
        self.theme_variant = Some(theme);
        self
    }

    pub fn with_extend_client_area(mut self, extend: bool) -> Self {
        self.extend_client_area = extend;
        self
    }

    pub fn with_title_bar_height(mut self, height: f64) -> Self {
        self.title_bar_height = Some(height);
        self
    }

    pub fn with_icon(mut self, icon: Rc<dyn IWindowIconImpl>) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Registers an [`IAccessibilityNode`] root provider for OS accessibility bridges
    /// (UI Automation, AT-SPI, NSAccessibility, UIAccessibility, Android, DOM).
    pub fn with_accessibility_root(
        mut self,
        provider: impl Fn() -> Option<Rc<dyn IAccessibilityNode>> + 'static,
    ) -> Self {
        self.accessibility_root = Some(Rc::new(provider));
        self
    }

    pub(crate) fn build(
        self,
        platform: &dyn IWindowingPlatform,
        services: BackendServices,
        queue: WindowEventQueue,
        wake_redraw: Rc<dyn Fn()>,
    ) -> Result<Window> {
        let inner = platform.create_window();
        let window_id = inner.window_id();
        let title_cell = Rc::new(RefCell::new(self.title.clone()));
        let allow_close = Rc::new(Cell::new(false));
        let occluded = Rc::new(Cell::new(false));
        let pointer_inside = Rc::new(Cell::new(false));

        // Wire platform callbacks into the unified WindowEvent queue.
        {
            let queue = queue.clone();
            let weak_inner = Rc::downgrade(&inner);
            inner.set_resized(Some(Rc::new(move |size, reason| {
                let scale = weak_inner.upgrade().map(|w| w.render_scaling()).unwrap_or(1.0);
                let physical_size = PixelSize::new(
                    (size.width * scale).round().max(0.0) as i32,
                    (size.height * scale).round().max(0.0) as i32,
                );
                queue.borrow_mut().push_back((window_id, WindowEvent::Resized { size, physical_size, reason }));
            })));
        }
        {
            let queue = queue.clone();
            inner.set_position_changed(Some(Rc::new(move |pos| {
                queue.borrow_mut().push_back((window_id, WindowEvent::Moved(pos)));
            })));
        }
        {
            let queue = queue.clone();
            let weak_inner = Rc::downgrade(&inner);
            inner.set_scaling_changed(Some(Rc::new(move |scale_factor| {
                let new_inner_size = weak_inner.upgrade().map(|w| w.client_size()).unwrap_or_default();
                queue
                    .borrow_mut()
                    .push_back((window_id, WindowEvent::ScaleFactorChanged { scale_factor, new_inner_size }));
            })));
        }
        {
            let queue = queue.clone();
            inner.set_activated(Some(Rc::new(move || {
                queue.borrow_mut().push_back((window_id, WindowEvent::Focused(true)));
            })));
        }
        {
            let queue = queue.clone();
            inner.set_deactivated(Some(Rc::new(move || {
                queue.borrow_mut().push_back((window_id, WindowEvent::Focused(false)));
            })));
        }
        {
            let queue = queue.clone();
            inner.set_lost_focus(Some(Rc::new(move || {
                queue.borrow_mut().push_back((window_id, WindowEvent::Focused(false)));
            })));
        }
        {
            let queue = queue.clone();
            let allow_close = allow_close.clone();
            inner.set_closing(Some(Rc::new(move |reason: WindowCloseReason| {
                if allow_close.get() {
                    return false;
                }
                queue.borrow_mut().push_back((window_id, WindowEvent::CloseRequested { reason }));
                // Keep the window alive until the application drops or calls `Window::close()`.
                true
            })));
        }
        {
            let queue = queue.clone();
            inner.set_closed(Some(Rc::new(move || {
                queue.borrow_mut().push_back((window_id, WindowEvent::Destroyed));
            })));
        }
        {
            let queue = queue.clone();
            inner.set_paint(Some(Rc::new(move |dirty_rect| {
                queue.borrow_mut().push_back((window_id, WindowEvent::RedrawRequested { dirty_rect }));
            })));
        }
        {
            let queue = queue.clone();
            let pointer_inside = pointer_inside.clone();
            inner.set_input(Some(Rc::new(move |raw: Rc<PlatformRawInputEvent>| {
                dispatch_raw_input(&queue, window_id, &pointer_inside, &raw);
            })));
        }
        {
            let queue = queue.clone();
            let occluded = occluded.clone();
            inner.set_window_state_changed(Some(Rc::new(move |state| {
                queue.borrow_mut().push_back((window_id, WindowEvent::WindowStateChanged(state)));
                let is_occluded = matches!(state, WindowState::Minimized);
                if occluded.replace(is_occluded) != is_occluded {
                    queue.borrow_mut().push_back((window_id, WindowEvent::Occluded(is_occluded)));
                }
            })));
        }

        // Apply initial configuration before showing.
        if let Some(title) = self.title.as_deref() {
            inner.set_title(Some(title));
        }
        if let Some(parent) = self.parent {
            inner.set_parent(Some(parent));
        }
        if !self.enabled {
            inner.set_enabled(false);
        }
        inner.can_resize(self.resizable);
        inner.set_can_minimize(self.minimizable);
        inner.set_can_maximize(self.maximizable);
        inner.set_window_decorations(self.decorations);
        inner.show_taskbar_icon(self.show_in_taskbar);
        inner.set_topmost(self.topmost);

        let min_size = self.min_inner_size.unwrap_or(Size::new(0.0, 0.0));
        let max_size = self.max_inner_size.unwrap_or(Size::new(f64::INFINITY, f64::INFINITY));
        if self.min_inner_size.is_some() || self.max_inner_size.is_some() {
            inner.set_min_max_size(min_size, max_size);
        }
        let mut auto_opacity_transparency = false;
        if !self.transparency_levels.is_empty() {
            inner.set_transparency_level_hint(&self.transparency_levels);
        } else if self.opacity < 1.0 {
            inner.set_transparency_level_hint(&[WindowTransparencyLevel::transparent(), WindowTransparencyLevel::none()]);
            auto_opacity_transparency = true;
        }
        if let Some(backdrop) = self.system_backdrop.as_ref() {
            inner.set_system_backdrop(Some(backdrop.as_raw()));
        }
        if let Some(theme) = self.theme_variant {
            inner.set_frame_theme_variant(Some(theme));
        }
        if self.extend_client_area {
            inner.set_extend_client_area_to_decorations_hint(true);
        }
        if let Some(height) = self.title_bar_height {
            inner.set_extend_client_area_title_bar_height_hint(height);
        }
        if let Some(icon) = self.icon {
            inner.set_icon(Some(icon));
        }
        let accessibility_root = RefCell::new(self.accessibility_root.clone());
        if let Some(provider) = self.accessibility_root {
            inner.set_accessibility_root(Some(provider));
        }

        inner.resize(self.inner_size, WindowResizeReason::Application);
        if let Some(pos) = self.position {
            inner.move_(pos);
        }
        if self.window_state != WindowState::Normal {
            inner.set_window_state(self.window_state);
        }
        if self.visible {
            inner.show(true, false);
        }
        // Flush synchronous SEND-priority configure jobs (e.g. headless initial resize)
        // so `window.inner_size()` reflects the requested initial size immediately.
        ferroui_platform_core::threading::Dispatcher::ui_thread()
            .run_jobs(Some(ferroui_platform_core::threading::DispatcherPriority::SEND));

        Ok(Window {
            inner,
            window_id,
            services,
            title: title_cell,
            allow_close,
            queue,
            wake_redraw,
            accessibility_root,
            min_size: Cell::new(min_size),
            max_size: Cell::new(max_size),
            enabled: Cell::new(self.enabled),
            topmost: Cell::new(self.topmost),
            decorations: Cell::new(self.decorations),
            opacity: Cell::new(self.opacity),
            auto_opacity_transparency: Cell::new(auto_opacity_transparency),
            ime_active: Cell::new(false),
            ime_cursor_rect: Rc::new(Cell::new(Rect::default())),
            ime_client: RefCell::new(None),
            disposed: Cell::new(false),
        })
    }
}

/// Standalone OS window implementing `raw-window-handle` 0.6 ([`HasWindowHandle`] & [`HasDisplayHandle`]).
pub struct Window {
    inner: Rc<dyn IWindowImpl>,
    window_id: WindowId,
    services: BackendServices,
    title: Rc<RefCell<Option<String>>>,
    allow_close: Rc<Cell<bool>>,
    queue: WindowEventQueue,
    wake_redraw: Rc<dyn Fn()>,
    accessibility_root: RefCell<Option<Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>>>,
    min_size: Cell<Size>,
    max_size: Cell<Size>,
    enabled: Cell<bool>,
    topmost: Cell<bool>,
    decorations: Cell<WindowDecorations>,
    opacity: Cell<f64>,
    auto_opacity_transparency: Cell<bool>,
    ime_active: Cell<bool>,
    ime_cursor_rect: Rc<Cell<Rect>>,
    ime_client: RefCell<Option<Rc<WindowImeClient>>>,
    disposed: Cell<bool>,
}

impl Window {
    pub(crate) fn event_queue(&self) -> &WindowEventQueue {
        &self.queue
    }

    pub(crate) fn wake_redraw(&self) -> &Rc<dyn Fn()> {
        &self.wake_redraw
    }

    /// Stable identifier for matching [`WindowEvent`] deliveries in [`WindowAppHandler`](crate::WindowAppHandler).
    pub fn id(&self) -> WindowId {
        self.window_id
    }

    /// Last configured window title.
    pub fn title(&self) -> Option<String> {
        self.title.borrow().clone()
    }

    /// Updates the native window title.
    pub fn set_title(&self, title: impl Into<String>) {
        let title = title.into();
        self.inner.set_title(Some(&title));
        *self.title.borrow_mut() = Some(title);
    }

    /// Client area size in logical device-independent pixels (DIPs).
    pub fn inner_size(&self) -> Size {
        self.inner.client_size()
    }

    /// Total window frame size excluding shadows, if reported by the platform.
    pub fn frame_size(&self) -> Option<Size> {
        self.inner.frame_size()
    }

    /// Client area size in physical device pixels (`inner_size * scale_factor`).
    pub fn physical_size(&self) -> PixelSize {
        let size = self.inner.client_size();
        let scale = self.inner.render_scaling();
        PixelSize::new(
            (size.width * scale).round().max(0.0) as i32,
            (size.height * scale).round().max(0.0) as i32,
        )
    }

    /// Rendering scale factor (HiDPI / Retina factor).
    pub fn scale_factor(&self) -> f64 {
        self.inner.render_scaling()
    }

    /// Desktop positioning scale factor.
    pub fn desktop_scaling(&self) -> f64 {
        self.inner.desktop_scaling()
    }

    /// Outer window position in physical desktop pixels.
    pub fn position(&self) -> PixelPoint {
        self.inner.position()
    }

    /// Moves the window to `position` in physical desktop pixels.
    pub fn set_position(&self, position: PixelPoint) {
        self.inner.move_(position);
    }

    /// Requests resizing the window client area to `size` in logical DIPs.
    pub fn resize(&self, size: Size) {
        self.inner.resize(size, WindowResizeReason::Application);
    }

    /// Configures minimum and maximum inner sizes in logical DIPs.
    pub fn set_min_max_size(&self, min_size: Size, max_size: Size) {
        self.min_size.set(min_size);
        self.max_size.set(max_size);
        self.inner.set_min_max_size(min_size, max_size);
    }

    /// Configures the minimum inner size in logical DIPs (`None` clears the lower bound).
    pub fn set_min_size(&self, min_size: impl Into<Option<Size>>) {
        let min = min_size.into().unwrap_or(Size::new(0.0, 0.0));
        self.min_size.set(min);
        self.inner.set_min_max_size(min, self.max_size.get());
    }

    /// Configures the maximum inner size in logical DIPs (`None` clears the upper bound).
    pub fn set_max_size(&self, max_size: impl Into<Option<Size>>) {
        let max = max_size.into().unwrap_or(Size::new(f64::INFINITY, f64::INFINITY));
        self.max_size.set(max);
        self.inner.set_min_max_size(self.min_size.get(), max);
    }

    /// Returns the last configured minimum inner size in logical DIPs.
    pub fn min_size(&self) -> Size {
        self.min_size.get()
    }

    /// Returns the last configured maximum inner size in logical DIPs.
    pub fn max_size(&self) -> Size {
        self.max_size.get()
    }

    /// Sets or clears the owner/parent window for modal dialogs and owned tool windows.
    pub fn set_parent(&self, parent: Option<&Window>) {
        self.inner.set_parent(parent.map(|p| Rc::clone(&p.inner)));
    }

    /// Enables or disables user input for this window (e.g. disabling an owner while a modal dialog is open).
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.set(enabled);
        self.inner.set_enabled(enabled);
    }

    /// Returns whether this window is currently enabled for user input.
    pub fn is_enabled(&self) -> bool {
        self.enabled.get()
    }

    pub fn window_state(&self) -> WindowState {
        self.inner.window_state()
    }

    pub fn set_window_state(&self, state: WindowState) {
        self.inner.set_window_state(state);
    }

    pub fn show(&self) {
        self.inner.show(true, false);
    }

    pub fn show_unfocused(&self) {
        self.inner.show(false, false);
    }

    /// Shows the window with explicit activation and dialog-presentation flags.
    pub fn show_with_options(&self, activate: bool, is_dialog: bool) {
        self.inner.show(activate, is_dialog);
    }

    pub fn hide(&self) {
        self.inner.hide();
    }

    pub fn activate(&self) {
        self.inner.activate();
    }

    pub fn set_topmost(&self, topmost: bool) {
        self.topmost.set(topmost);
        self.inner.set_topmost(topmost);
    }

    /// Returns whether this window is configured as always-on-top.
    pub fn is_topmost(&self) -> bool {
        self.topmost.get()
    }

    /// Configures native window decorations. Accepts either a [`WindowDecorations`] variant
    /// or a `bool` (`true` -> [`WindowDecorations::Full`], `false` -> [`WindowDecorations::None`]).
    pub fn set_decorations(&self, decorations: impl IntoWindowDecorations) {
        let value = decorations.into_window_decorations();
        self.decorations.set(value);
        self.inner.set_window_decorations(value);
    }

    /// Explicitly configures native window decorations using [`WindowDecorations`].
    pub fn set_window_decorations(&self, decorations: WindowDecorations) {
        self.decorations.set(decorations);
        self.inner.set_window_decorations(decorations);
    }

    /// Returns the last configured [`WindowDecorations`] mode.
    pub fn decorations(&self) -> WindowDecorations {
        self.decorations.get()
    }

    /// Sets the window opacity in `0.0..=1.0`, automatically requesting transparent presentation
    /// when `opacity < 1.0` so compositors can blend translucent windows cleanly.
    pub fn set_opacity(&self, opacity: f64) {
        let clamped = opacity.clamp(0.0, 1.0);
        self.opacity.set(clamped);
        if clamped < 1.0 {
            if self.inner.transparency_level() == WindowTransparencyLevel::none() {
                self.inner.set_transparency_level_hint(&[
                    WindowTransparencyLevel::transparent(),
                    WindowTransparencyLevel::none(),
                ]);
                self.auto_opacity_transparency.set(true);
            }
        } else if self.auto_opacity_transparency.replace(false) {
            self.inner.set_transparency_level_hint(&[WindowTransparencyLevel::none()]);
        }
    }

    /// Returns the configured window opacity in `0.0..=1.0`.
    pub fn opacity(&self) -> f64 {
        self.opacity.get()
    }

    pub fn set_resizable(&self, resizable: bool) {
        self.inner.can_resize(resizable);
    }

    pub fn set_minimizable(&self, minimizable: bool) {
        self.inner.set_can_minimize(minimizable);
    }

    pub fn set_maximizable(&self, maximizable: bool) {
        self.inner.set_can_maximize(maximizable);
    }

    pub fn set_show_in_taskbar(&self, show: bool) {
        self.inner.show_taskbar_icon(show);
    }

    /// Begins an interactive OS window move drag from the triggering pointer press.
    pub fn begin_move_drag(&self, trigger: &WindowDragTrigger) {
        self.inner.begin_move_drag(trigger);
    }

    /// Convenience helper starting an interactive move drag with a synthesized [`WindowDragTrigger`].
    pub fn begin_move_drag_at(&self, position: Option<Point>) {
        let trigger = WindowDragTrigger { pointer_position: position, ..WindowDragTrigger::default() };
        self.inner.begin_move_drag(&trigger);
    }

    /// Begins an interactive OS window resize drag along `edge` from the triggering pointer press.
    pub fn begin_resize_drag(&self, edge: WindowEdge, trigger: &WindowDragTrigger) {
        self.inner.begin_resize_drag(edge, trigger);
    }

    /// Convenience helper starting an interactive resize drag along `edge` with a synthesized [`WindowDragTrigger`].
    pub fn begin_resize_drag_at(&self, edge: WindowEdge, position: Option<Point>) {
        let trigger = WindowDragTrigger { pointer_position: position, ..WindowDragTrigger::default() };
        self.inner.begin_resize_drag(edge, &trigger);
    }

    /// Creates a native OS popup owned by this window with default [`PopupBuilder`] settings.
    ///
    /// Returns `Err(WindowError::Unsupported)` when the active backend does not support native popups.
    pub fn create_popup(&self) -> Result<Popup> {
        PopupBuilder::new().build(self)
    }

    /// Creates a native OS popup owned by this window using an explicit [`PopupBuilder`].
    pub fn create_popup_with(&self, builder: PopupBuilder) -> Result<Popup> {
        builder.build(self)
    }

    pub fn set_cursor(&self, cursor: Option<&Cursor>) {
        self.inner.set_cursor(cursor.map(|c| c.raw().clone()));
    }

    pub fn set_icon(&self, icon: Option<Rc<dyn IWindowIconImpl>>) {
        self.inner.set_icon(icon);
    }

    pub fn set_transparency_levels(&self, levels: &[WindowTransparencyLevel]) {
        self.auto_opacity_transparency.set(false);
        self.inner.set_transparency_level_hint(levels);
    }

    pub fn transparency_level(&self) -> WindowTransparencyLevel {
        self.inner.transparency_level()
    }

    pub fn set_system_backdrop(&self, backdrop: Option<&SystemBackdrop>) -> SystemBackdropSupport {
        self.inner.set_system_backdrop(backdrop.map(|b| b.as_raw()))
    }

    pub fn set_frame_theme_variant(&self, theme: Option<PlatformThemeVariant>) {
        self.inner.set_frame_theme_variant(theme);
    }

    pub fn point_to_screen(&self, point: Point) -> PixelPoint {
        self.inner.point_to_screen(point)
    }

    pub fn point_to_client(&self, point: PixelPoint) -> Point {
        self.inner.point_to_client(point)
    }

    /// Enqueues a [`WindowEvent::RedrawRequested`] for the full client area and wakes the event loop.
    pub fn request_redraw(&self) {
        let size = self.inner.client_size();
        self.queue.borrow_mut().push_back((
            self.window_id,
            WindowEvent::RedrawRequested { dirty_rect: Rect::new(0.0, 0.0, size.width, size.height) },
        ));
        (self.wake_redraw)();
    }

    /// Enqueues an explicit [`WindowEvent::Ime`] event on this window.
    pub fn push_ime_event(&self, event: ImeEvent) {
        self.queue.borrow_mut().push_back((self.window_id, WindowEvent::Ime(event)));
        (self.wake_redraw)();
    }

    /// Returns the platform [`ITextInputMethodImpl`] (IME) feature for this window, if exposed.
    pub fn text_input_method(&self) -> Option<Rc<dyn ITextInputMethodImpl>> {
        self.try_get_feature::<dyn ITextInputMethodImpl>()
    }

    /// Updates the active IME caret/cursor rectangle (in window client DIPs) and notifies
    /// the platform [`ITextInputMethodImpl`] when present.
    pub fn set_ime_cursor_rect(&self, rect: Rect) {
        self.ime_cursor_rect.set(rect);
        if let Some(client) = self.ime_client.borrow().as_ref() {
            client.events().raise_cursor_rectangle_changed();
        }
        if let Some(ime) = self.text_input_method() {
            ime.set_cursor_rect(rect);
        }
    }

    /// Returns the last configured IME cursor rectangle in window client DIPs.
    pub fn ime_cursor_rect(&self) -> Rect {
        self.ime_cursor_rect.get()
    }

    /// Activates or deactivates platform IME composition on this window, wiring an internal
    /// [`ITextInputMethodClient`] to the window's [`ITextInputMethodImpl`] when available.
    pub fn set_ime_active(&self, active: bool) {
        let was_active = self.ime_active.replace(active);
        if active {
            let client = {
                let mut slot = self.ime_client.borrow_mut();
                slot.get_or_insert_with(|| {
                    Rc::new(WindowImeClient::new(
                        self.window_id,
                        self.queue.clone(),
                        self.wake_redraw.clone(),
                        self.ime_cursor_rect.clone(),
                    ))
                })
                .clone()
            };
            if let Some(ime) = self.text_input_method() {
                let client_trait: Rc<dyn ITextInputMethodClient> = client;
                ime.set_client(Some(client_trait));
                ime.set_options(&TextInputOptionsData::default());
                ime.set_cursor_rect(self.ime_cursor_rect.get());
            }
            if !was_active {
                self.push_ime_event(ImeEvent::Enabled);
            }
        } else {
            if let Some(ime) = self.text_input_method() {
                ime.reset();
                ime.set_client(None);
            }
            if was_active {
                self.push_ime_event(ImeEvent::Disabled);
            }
        }
    }

    /// Returns whether IME composition is currently marked active on this window.
    pub fn is_ime_active(&self) -> bool {
        self.ime_active.get()
    }

    /// Configures platform IME input options (content type, multiline, return key, locale hints).
    pub fn set_ime_options(&self, options: &TextInputOptionsData) {
        if let Some(ime) = self.text_input_method() {
            ime.set_options(options);
        }
    }

    /// Sets or clears the root [`IAccessibilityNode`] exposed to OS accessibility trees.
    pub fn set_accessibility_root(&self, provider: Option<Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>>) {
        *self.accessibility_root.borrow_mut() = provider.clone();
        self.inner.set_accessibility_root(provider);
    }

    /// Returns the currently registered [`IAccessibilityNode`] root provider, if any.
    pub fn accessibility_root(&self) -> Option<Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>> {
        self.inner.accessibility_root().or_else(|| self.accessibility_root.borrow().clone())
    }

    /// Native platform render surfaces associated with this window (for `ferroui-render`,
    /// `ferroui-compositor`, or custom GPU pipelines).
    pub fn render_surfaces(&self) -> Vec<Arc<dyn IPlatformRenderSurface>> {
        self.inner.surfaces()
    }

    /// Thread-safe provider returning this window's render surfaces for render-thread composition.
    pub fn render_surfaces_provider(
        &self,
    ) -> Arc<dyn Fn() -> Vec<Arc<dyn IPlatformRenderSurface>> + Send + Sync> {
        self.inner.render_surfaces()
    }

    /// Native platform handle (`HWND`, `XID`, `wl_surface`, `NSView`, `UIView`, `ANativeWindow`, `Canvas`).
    pub fn platform_handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        self.inner.handle()
    }

    /// Returns the raw `raw-window-handle` 0.6 [`RawWindowHandle`] for this window.
    pub fn raw_window_handle_06(&self) -> Result<RawWindowHandle> {
        let handle = self.inner.handle().ok_or(WindowError::HandleUnavailable(HandleError::Unavailable))?;
        handle
            .raw_window_handle()
            .ok_or(WindowError::HandleUnavailable(HandleError::Unavailable))
    }

    /// Returns the raw `raw-window-handle` 0.6 [`RawDisplayHandle`] for this window.
    pub fn raw_display_handle_06(&self) -> Result<RawDisplayHandle> {
        let handle = self.inner.handle().ok_or(WindowError::HandleUnavailable(HandleError::Unavailable))?;
        handle
            .raw_display_handle()
            .ok_or(WindowError::HandleUnavailable(HandleError::Unavailable))
    }

    /// Extracts platform-neutral numeric window and display handle info (`RawHandlesInfo`)
    /// from `HasWindowHandle` / `HasDisplayHandle` (`raw-window-handle` 0.6) for external GPU /
    /// `ProGPU` swapchains and C ABI hosts.
    ///
    /// On headless backends (no native OS window surface), returns `Ok(RawHandlesInfo::headless())`.
    /// Returns `Err(WindowError::HandleUnavailable)` once the window has been closed.
    pub fn raw_handles_info(&self) -> Result<RawHandlesInfo> {
        if self.disposed.get() {
            return Err(WindowError::HandleUnavailable(HandleError::Unavailable));
        }
        Ok(RawHandlesInfo::from_has_handles(self))
    }

    /// Queries an optional platform-specific feature exposed on this window.
    pub fn try_get_feature<T: ?Sized + 'static>(&self) -> Option<Rc<T>> {
        let boxed = self.inner.try_get_feature(TypeId::of::<T>())?;
        boxed.downcast_ref::<Rc<T>>().cloned()
    }

    /// Accesses the native file/folder dialog provider ([`FileDialog`]) scoped to this window.
    pub fn file_dialog(&self) -> Option<FileDialog> {
        self.try_get_feature::<dyn IStorageProvider>().map(FileDialog::new)
    }

    /// Accesses the system clipboard ([`Clipboard`]) for this window or platform.
    pub fn clipboard(&self) -> Option<Clipboard> {
        self.try_get_feature::<dyn IClipboard>()
            .or_else(|| self.services.clipboard.clone())
            .or_else(|| FerroLocator::current().get_service::<dyn IClipboard>())
            .map(Clipboard::new)
    }

    /// Accesses the OS drag-and-drop initiator ([`DragAndDrop`]) for this window or platform.
    pub fn drag_and_drop(&self) -> Option<DragAndDrop> {
        self.try_get_feature::<dyn IPlatformDragSource>()
            .or_else(|| self.services.drag_source.clone())
            .or_else(|| FerroLocator::current().get_service::<dyn IPlatformDragSource>())
            .map(DragAndDrop::new)
    }

    /// Accesses safe-area insets and system bar controls ([`SafeAreaInsets`]).
    pub fn safe_area_insets(&self) -> Option<SafeAreaInsets> {
        self.try_get_feature::<dyn IInsetsManager>().map(SafeAreaInsets::new)
    }

    /// Accesses OS haptic/tactile feedback ([`Haptics`]).
    pub fn haptics(&self) -> Option<Haptics> {
        self.try_get_feature::<dyn IPlatformFeedback>()
            .or_else(|| self.services.feedback.clone())
            .or_else(|| FerroLocator::current().get_service::<dyn IPlatformFeedback>())
            .map(Haptics::new)
    }

    /// Accesses screen enumeration ([`Screens`]) scoped to this window or platform.
    pub fn screens(&self) -> Screens {
        let impl_ = self
            .try_get_feature::<dyn IScreenImpl>()
            .or_else(|| self.services.screens.clone())
            .or_else(|| FerroLocator::current().get_service::<dyn IScreenImpl>());
        Screens::new(impl_)
    }

    /// Exports a [`NativeMenu`] onto this window's native menu bar when supported by the OS.
    pub fn set_native_menu(&self, menu: Option<&NativeMenu>) -> bool {
        if let Some(exporter) = self.try_get_feature::<dyn ITopLevelNativeMenuExporter>() {
            exporter.set_native_menu(menu.map(|m| m.as_model()));
            true
        } else {
            false
        }
    }

    /// Upcast accessor returning the window as an [`ITopLevelImpl`] so `ferroui-compositor`
    /// and `ferroui-host-capi` can attach a `CompositionTarget` directly to this window.
    pub fn top_level_impl(&self) -> Rc<dyn ITopLevelImpl> {
        Rc::clone(&self.inner) as Rc<dyn ITopLevelImpl>
    }

    /// Upcast accessor returning the window as an [`IWindowBaseImpl`].
    pub fn window_base_impl(&self) -> Rc<dyn IWindowBaseImpl> {
        Rc::clone(&self.inner) as Rc<dyn IWindowBaseImpl>
    }

    /// Accesses the initialized platform graphics provider (`Metal`, `D3D11`/`ANGLE`, `GLX`/`EGL`/`Vulkan`)
    /// owned by this window's backend, when GPU rendering is available.
    pub fn platform_graphics(&self) -> Option<Arc<dyn ferroui_graphics_contracts::IPlatformGraphics>> {
        self.services.platform_graphics.clone()
    }

    /// Escape hatch exposing the underlying [`IWindowImpl`] trait object.
    pub fn raw_impl(&self) -> &Rc<dyn IWindowImpl> {
        &self.inner
    }

    /// Closes and disposes the underlying native window immediately.
    pub fn close(&self) {
        if !self.disposed.replace(true) {
            if self.ime_active.replace(false) {
                if let Some(ime) = self.text_input_method() {
                    ime.reset();
                    ime.set_client(None);
                }
            }
            self.allow_close.set(true);
            self.inner.dispose();
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.close();
    }
}

impl HasWindowHandle for Window {
    fn window_handle(&self) -> std::result::Result<WindowHandle<'_>, HandleError> {
        let handle = self.inner.handle().ok_or(HandleError::Unavailable)?;
        let raw = handle.raw_window_handle().ok_or(HandleError::Unavailable)?;
        // SAFETY: `self.inner` owns the underlying native window handle for at least the borrow `'a`.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl HasDisplayHandle for Window {
    fn display_handle(&self) -> std::result::Result<DisplayHandle<'_>, HandleError> {
        let handle = self.inner.handle().ok_or(HandleError::Unavailable)?;
        let raw = handle.raw_display_handle().ok_or(HandleError::Unavailable)?;
        // SAFETY: `self.inner` keeps the display connection/target alive for at least the borrow `'a`.
        Ok(unsafe { DisplayHandle::borrow_raw(raw) })
    }
}
