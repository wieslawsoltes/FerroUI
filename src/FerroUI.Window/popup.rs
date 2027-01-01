//! Native OS popup windows ([`PopupBuilder`] and [`Popup`]) wrapping
//! [`IPopupImpl`] and [`IPopupPositioner`].

use crate::error::{Result, WindowError};
use crate::event::WindowEvent;
use crate::extras::{Cursor, SystemBackdrop};
use crate::raw_handles::RawHandlesInfo;
use crate::window::{dispatch_raw_input, Window, WindowEventQueue};
use ferroui_geometry::{PixelPoint, PixelSize, Point, Rect, Size, Thickness};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_graphics_contracts::platform::IPlatformGraphics;
use ferroui_platform_core::IPlatformHandle;
use ferroui_windowing_contracts::input::{PlatformRawInputEvent, WindowId};
use ferroui_windowing_contracts::platform::{
    IPopupImpl, ITopLevelImpl, IWindowBaseImpl, PlatformThemeVariant, WindowTransparencyLevel,
};
use ferroui_windowing_contracts::popup_positioning::{
    IPopupPositioner, PopupAnchor, PopupGravity, PopupPositionerConstraintAdjustment, PopupPositionerParameters,
};
use ferroui_windowing_contracts::system_backdrops::SystemBackdropSupport;
use raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle};
use std::any::TypeId;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// Builder for configuring a native OS [`Popup`] owned by a parent [`Window`].
#[derive(Clone, Debug)]
pub struct PopupBuilder {
    size: Size,
    anchor_rect: Rect,
    anchor: PopupAnchor,
    gravity: PopupGravity,
    constraint_adjustment: PopupPositionerConstraintAdjustment,
    offset: Point,
    deflate: Thickness,
    shadow: bool,
    hit_test_visible: bool,
    topmost: bool,
    visible: bool,
    activate: bool,
    transparency_levels: Vec<WindowTransparencyLevel>,
    system_backdrop: Option<SystemBackdrop>,
    theme_variant: Option<PlatformThemeVariant>,
}

impl Default for PopupBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl PopupBuilder {
    /// Creates a new `PopupBuilder` anchored below the parent origin with default 200×150 DIP size.
    pub fn new() -> Self {
        Self {
            size: Size::new(200.0, 150.0),
            anchor_rect: Rect::new(0.0, 0.0, 1.0, 1.0),
            anchor: PopupAnchor::BOTTOM_LEFT,
            gravity: PopupGravity::BOTTOM_RIGHT,
            constraint_adjustment: PopupPositionerConstraintAdjustment::ALL,
            offset: Point::default(),
            deflate: Thickness::default(),
            shadow: true,
            hit_test_visible: true,
            topmost: true,
            visible: true,
            activate: false,
            transparency_levels: Vec::new(),
            system_backdrop: None,
            theme_variant: None,
        }
    }

    pub fn with_size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn with_anchor_rect(mut self, rect: Rect) -> Self {
        self.anchor_rect = rect;
        self
    }

    pub fn with_anchor(mut self, anchor: PopupAnchor) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn with_gravity(mut self, gravity: PopupGravity) -> Self {
        self.gravity = gravity;
        self
    }

    pub fn with_constraint_adjustment(mut self, adjustment: PopupPositionerConstraintAdjustment) -> Self {
        self.constraint_adjustment = adjustment;
        self
    }

    pub fn with_offset(mut self, offset: Point) -> Self {
        self.offset = offset;
        self
    }

    pub fn with_deflate(mut self, deflate: Thickness) -> Self {
        self.deflate = deflate;
        self
    }

    pub fn with_shadow(mut self, enabled: bool) -> Self {
        self.shadow = enabled;
        self
    }

    pub fn with_hit_test_visible(mut self, visible: bool) -> Self {
        self.hit_test_visible = visible;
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

    pub fn with_activate(mut self, activate: bool) -> Self {
        self.activate = activate;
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

    /// Builds the [`PopupPositionerParameters`] corresponding to this builder's layout settings.
    pub fn positioner_parameters(&self) -> PopupPositionerParameters {
        let mut params = PopupPositionerParameters::default();
        params.set_anchor(self.anchor);
        params.set_gravity(self.gravity);
        params.size = self.size;
        params.deflate = self.deflate;
        params.anchor_rectangle = self.anchor_rect;
        params.constraint_adjustment = self.constraint_adjustment;
        params.offset = self.offset;
        params
    }

    /// Creates a native OS [`Popup`] owned by `parent`, returning `Err(WindowError::Unsupported)`
    /// if the active windowing backend does not support native popups (e.g. overlay-only mode).
    pub fn build(self, parent: &Window) -> Result<Popup> {
        let inner = parent
            .raw_impl()
            .create_popup()
            .ok_or(WindowError::Unsupported("native popups are not supported by this windowing backend"))?;

        let window_id = inner.window_id();
        let queue = parent.event_queue().clone();
        let wake_redraw = parent.wake_redraw().clone();
        let pointer_inside = Rc::new(Cell::new(false));

        // Wire platform popup callbacks into the parent's unified WindowEventQueue.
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

        // Apply initial configuration.
        inner.set_window_manager_add_shadow_hint(self.shadow);
        inner.set_hit_test_visible(self.hit_test_visible);
        inner.set_topmost(self.topmost);
        if !self.transparency_levels.is_empty() {
            inner.set_transparency_level_hint(&self.transparency_levels);
        }
        if let Some(backdrop) = self.system_backdrop.as_ref() {
            inner.set_system_backdrop(Some(backdrop.as_raw()));
        }
        if let Some(theme) = self.theme_variant {
            inner.set_frame_theme_variant(Some(theme));
        }

        let params = self.positioner_parameters();
        if let Some(positioner) = inner.popup_positioner() {
            positioner.update(params);
        }

        if self.visible {
            inner.show(self.activate, false);
        }

        Ok(Popup {
            inner,
            window_id,
            queue,
            wake_redraw,
            platform_graphics: parent.platform_graphics(),
            disposed: Cell::new(false),
        })
    }
}

/// Standalone native OS popup window wrapping [`IPopupImpl`] and [`IPopupPositioner`].
pub struct Popup {
    inner: Rc<dyn IPopupImpl>,
    window_id: WindowId,
    queue: WindowEventQueue,
    wake_redraw: Rc<dyn Fn()>,
    platform_graphics: Option<Arc<dyn IPlatformGraphics>>,
    disposed: Cell<bool>,
}

impl Popup {
    /// Stable identifier for matching [`WindowEvent`] deliveries in the parent's [`EventLoop`](crate::EventLoop).
    pub fn id(&self) -> WindowId {
        self.window_id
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

    /// Outer popup position in physical desktop pixels.
    pub fn position(&self) -> PixelPoint {
        self.inner.position()
    }

    /// Total popup frame size excluding shadows, if reported by the platform.
    pub fn frame_size(&self) -> Option<Size> {
        self.inner.frame_size()
    }

    /// Shows the popup without stealing activation from its owner window.
    pub fn show(&self) {
        self.inner.show(false, false);
    }

    /// Shows the popup with explicit `activate` control.
    pub fn show_with_options(&self, activate: bool) {
        self.inner.show(activate, false);
    }

    /// Hides the popup without destroying it.
    pub fn hide(&self) {
        self.inner.hide();
    }

    /// Activates the popup window.
    pub fn activate(&self) {
        self.inner.activate();
    }

    /// Allows the popup to take keyboard focus.
    pub fn take_focus(&self) {
        self.inner.take_focus();
    }

    /// Sets whether this popup stays above regular windows.
    pub fn set_topmost(&self, topmost: bool) {
        self.inner.set_topmost(topmost);
    }

    /// Hints to the OS window manager whether a drop shadow should be drawn around this popup.
    pub fn set_shadow_hint(&self, enabled: bool) {
        self.inner.set_window_manager_add_shadow_hint(enabled);
    }

    /// Sets whether the popup participates in pointer hit-testing.
    pub fn set_hit_test_visible(&self, visible: bool) {
        self.inner.set_hit_test_visible(visible);
    }

    pub fn set_cursor(&self, cursor: Option<&Cursor>) {
        self.inner.set_cursor(cursor.map(|c| c.raw().clone()));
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

    /// Returns the backend [`IPopupPositioner`], if provided.
    pub fn positioner(&self) -> Option<Rc<dyn IPopupPositioner>> {
        self.inner.popup_positioner()
    }

    /// Updates popup placement using [`PopupPositionerParameters`].
    pub fn update_position(&self, parameters: PopupPositionerParameters) -> Result<()> {
        let positioner = self
            .inner
            .popup_positioner()
            .ok_or(WindowError::Unsupported("popup positioner is not available on this backend"))?;
        positioner.update(parameters);
        Ok(())
    }

    pub fn point_to_screen(&self, point: Point) -> PixelPoint {
        self.inner.point_to_screen(point)
    }

    pub fn point_to_client(&self, point: PixelPoint) -> Point {
        self.inner.point_to_client(point)
    }

    /// Enqueues a [`WindowEvent::RedrawRequested`] for the popup's full client area and wakes the event loop.
    pub fn request_redraw(&self) {
        let size = self.inner.client_size();
        self.queue.borrow_mut().push_back((
            self.window_id,
            WindowEvent::RedrawRequested { dirty_rect: Rect::new(0.0, 0.0, size.width, size.height) },
        ));
        (self.wake_redraw)();
    }

    /// Native platform render surfaces associated with this popup.
    pub fn render_surfaces(&self) -> Vec<Arc<dyn IPlatformRenderSurface>> {
        self.inner.surfaces()
    }

    /// Thread-safe provider returning this popup's render surfaces for render-thread composition.
    pub fn render_surfaces_provider(
        &self,
    ) -> Arc<dyn Fn() -> Vec<Arc<dyn IPlatformRenderSurface>> + Send + Sync> {
        self.inner.render_surfaces()
    }

    /// Native platform handle for this popup, if available.
    pub fn platform_handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        self.inner.handle()
    }

    /// Optional GPU graphics provider associated with the parent backend, if any.
    pub fn platform_graphics(&self) -> Option<Arc<dyn IPlatformGraphics>> {
        self.platform_graphics.clone()
    }

    /// Extracts platform-neutral raw handle metadata (`RawHandlesInfo`) for GPU swapchains / C ABI hosts.
    pub fn raw_handles_info(&self) -> Result<RawHandlesInfo> {
        if self.disposed.get() {
            return Err(WindowError::HandleUnavailable(HandleError::Unavailable));
        }
        Ok(RawHandlesInfo::from_has_handles(self))
    }

    /// Queries an optional platform-specific feature exposed on this popup.
    pub fn try_get_feature<T: ?Sized + 'static>(&self) -> Option<Rc<T>> {
        let boxed = self.inner.try_get_feature(TypeId::of::<T>())?;
        boxed.downcast_ref::<Rc<T>>().cloned()
    }

    /// Upcast accessor returning the popup as an [`ITopLevelImpl`] for `ferroui-compositor`.
    pub fn top_level_impl(&self) -> Rc<dyn ITopLevelImpl> {
        Rc::clone(&self.inner) as Rc<dyn ITopLevelImpl>
    }

    /// Upcast accessor returning the popup as an [`IWindowBaseImpl`].
    pub fn window_base_impl(&self) -> Rc<dyn IWindowBaseImpl> {
        Rc::clone(&self.inner) as Rc<dyn IWindowBaseImpl>
    }

    /// Escape hatch exposing the underlying [`IPopupImpl`] trait object.
    pub fn raw_impl(&self) -> &Rc<dyn IPopupImpl> {
        &self.inner
    }

    /// Closes and disposes the underlying native popup immediately.
    pub fn close(&self) {
        if !self.disposed.replace(true) {
            self.inner.dispose();
        }
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        self.close();
    }
}

impl HasWindowHandle for Popup {
    fn window_handle(&self) -> std::result::Result<WindowHandle<'_>, HandleError> {
        let handle = self.inner.handle().ok_or(HandleError::Unavailable)?;
        let raw = handle.raw_window_handle().ok_or(HandleError::Unavailable)?;
        // SAFETY: `self.inner` owns the underlying native popup handle for at least the borrow `'a`.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl HasDisplayHandle for Popup {
    fn display_handle(&self) -> std::result::Result<DisplayHandle<'_>, HandleError> {
        let handle = self.inner.handle().ok_or(HandleError::Unavailable)?;
        let raw = handle.raw_display_handle().ok_or(HandleError::Unavailable)?;
        // SAFETY: `self.inner` keeps the display connection alive for at least the borrow `'a`.
        Ok(unsafe { DisplayHandle::borrow_raw(raw) })
    }
}
