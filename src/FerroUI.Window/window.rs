//! Ergonomic `WindowBuilder` and `Window` implementing `raw-window-handle` 0.6.

use crate::error::{Result, WindowError};
use crate::event::{translate_raw_input, WindowEvent};
use crate::extras::{
    Clipboard, Cursor, DragAndDrop, FileDialog, Haptics, NativeMenu, SafeAreaInsets, Screens, SystemBackdrop,
};
use ferroui_accessibility_contracts::IAccessibilityNode;
use ferroui_geometry::{PixelPoint, PixelSize, Point, Rect, Size};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_platform_core::{FerroLocator, IPlatformHandle, LocatorExtensions};
use ferroui_windowing_contracts::input::platform::{IClipboard, IPlatformDragSource};
use ferroui_windowing_contracts::input::{PlatformRawInputEvent, WindowId};
use ferroui_windowing_contracts::menu::ITopLevelNativeMenuExporter;
use ferroui_windowing_contracts::platform::{
    IInsetsManager, IPlatformFeedback, IScreenImpl, IWindowIconImpl, IWindowImpl, IWindowingPlatform,
    PlatformThemeVariant, WindowCloseReason, WindowDecorations, WindowResizeReason, WindowState,
    WindowTransparencyLevel,
};
use ferroui_windowing_contracts::storage::IStorageProvider;
use ferroui_windowing_contracts::system_backdrops::SystemBackdropSupport;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle, WindowHandle,
};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

/// Shared queue receiving translated [`WindowEvent`] values from all windows owned by an event loop.
pub(crate) type WindowEventQueue = Rc<RefCell<VecDeque<(WindowId, WindowEvent)>>>;

/// Builder for configuring a standalone native [`Window`].
pub struct WindowBuilder {
    title: Option<String>,
    inner_size: Size,
    min_inner_size: Option<Size>,
    max_inner_size: Option<Size>,
    position: Option<PixelPoint>,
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

    pub fn with_decorations(mut self, decorations: WindowDecorations) -> Self {
        self.decorations = decorations;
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
        queue: WindowEventQueue,
        wake_redraw: Rc<dyn Fn()>,
    ) -> Result<Window> {
        let inner = platform.create_window();
        let window_id = inner.window_id();
        let title_cell = Rc::new(RefCell::new(self.title.clone()));
        let allow_close = Rc::new(Cell::new(false));
        let occluded = Rc::new(Cell::new(false));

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
            inner.set_input(Some(Rc::new(move |raw: Rc<PlatformRawInputEvent>| {
                if let Some(ev) = translate_raw_input(&raw) {
                    queue.borrow_mut().push_back((window_id, ev));
                    raw.set_handled(true);
                }
            })));
        }
        {
            let queue = queue.clone();
            let occluded = occluded.clone();
            inner.set_window_state_changed(Some(Rc::new(move |state| {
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
        inner.can_resize(self.resizable);
        inner.set_can_minimize(self.minimizable);
        inner.set_can_maximize(self.maximizable);
        inner.set_window_decorations(self.decorations);
        inner.show_taskbar_icon(self.show_in_taskbar);
        inner.set_topmost(self.topmost);

        if self.min_inner_size.is_some() || self.max_inner_size.is_some() {
            inner.set_min_max_size(
                self.min_inner_size.unwrap_or(Size::new(0.0, 0.0)),
                self.max_inner_size.unwrap_or(Size::new(f64::INFINITY, f64::INFINITY)),
            );
        }
        if !self.transparency_levels.is_empty() {
            inner.set_transparency_level_hint(&self.transparency_levels);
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
            title: title_cell,
            allow_close,
            queue,
            wake_redraw,
            accessibility_root,
            disposed: Cell::new(false),
        })
    }
}

/// Standalone OS window implementing `raw-window-handle` 0.6 ([`HasWindowHandle`] & [`HasDisplayHandle`]).
pub struct Window {
    inner: Rc<dyn IWindowImpl>,
    window_id: WindowId,
    title: Rc<RefCell<Option<String>>>,
    allow_close: Rc<Cell<bool>>,
    queue: WindowEventQueue,
    wake_redraw: Rc<dyn Fn()>,
    accessibility_root: RefCell<Option<Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>>>,
    disposed: Cell<bool>,
}

impl Window {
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
        self.inner.set_min_max_size(min_size, max_size);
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

    pub fn hide(&self) {
        self.inner.hide();
    }

    pub fn activate(&self) {
        self.inner.activate();
    }

    pub fn set_topmost(&self, topmost: bool) {
        self.inner.set_topmost(topmost);
    }

    pub fn set_decorations(&self, decorations: WindowDecorations) {
        self.inner.set_window_decorations(decorations);
    }

    pub fn set_resizable(&self, resizable: bool) {
        self.inner.can_resize(resizable);
    }

    pub fn set_cursor(&self, cursor: Option<&Cursor>) {
        self.inner.set_cursor(cursor.map(|c| c.raw().clone()));
    }

    pub fn set_icon(&self, icon: Option<Rc<dyn IWindowIconImpl>>) {
        self.inner.set_icon(icon);
    }

    pub fn set_transparency_levels(&self, levels: &[WindowTransparencyLevel]) {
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
    pub fn push_ime_event(&self, event: crate::event::ImeEvent) {
        self.queue.borrow_mut().push_back((self.window_id, WindowEvent::Ime(event)));
        (self.wake_redraw)();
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

    /// Native platform render surfaces associated with this window (for `ferroui-render` or custom GPU pipelines).
    pub fn render_surfaces(&self) -> Vec<Arc<dyn IPlatformRenderSurface>> {
        self.inner.surfaces()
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
            .or_else(|| FerroLocator::current().get_service::<dyn IClipboard>())
            .map(Clipboard::new)
    }

    /// Accesses the OS drag-and-drop initiator ([`DragAndDrop`]) for this window or platform.
    pub fn drag_and_drop(&self) -> Option<DragAndDrop> {
        self.try_get_feature::<dyn IPlatformDragSource>()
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
            .or_else(|| FerroLocator::current().get_service::<dyn IPlatformFeedback>())
            .map(Haptics::new)
    }

    /// Accesses screen enumeration ([`Screens`]) scoped to this window or platform.
    pub fn screens(&self) -> Screens {
        let impl_ = self
            .try_get_feature::<dyn IScreenImpl>()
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

    /// Escape hatch exposing the underlying [`IWindowImpl`] trait object.
    pub fn raw_impl(&self) -> &Rc<dyn IWindowImpl> {
        &self.inner
    }

    /// Closes and disposes the underlying native window immediately.
    pub fn close(&self) {
        if !self.disposed.replace(true) {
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
