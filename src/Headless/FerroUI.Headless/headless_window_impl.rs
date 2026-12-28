//! Standalone virtual window & popup implementation of the headless platform,
//! implementing `ITopLevelImpl`, `IWindowBaseImpl`, `IWindowImpl`, `IPopupImpl`,
//! and `raw-window-handle` 0.6 (`HasWindowHandle` + `HasDisplayHandle`).

use crate::ferro_headless_platform::{query_headless_extra_feature, SharedHeadlessOptions};
use crate::headless_platform_stubs::HeadlessScreensStub;
use crate::headless_window_surface::HeadlessWindowSurface;
use ferroui_geometry::{Matrix, PixelPoint, Point, Rect, Size, Thickness, Vector};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
use ferroui_platform_core::{FerroLocator, IDisposable, IOptionalFeatureProvider, IPlatformHandle, LocatorExtensions, PlatformHandle};
use ferroui_windowing_contracts::input::platform::IClipboard;
use ferroui_windowing_contracts::input::{
    DragDropEffects, IDataTransfer, InputDeviceId, InputDeviceKind, Key, KeyDeviceType, MouseButton, PhysicalKey,
    PlatformRawDragEvent, PlatformRawInputEvent, PlatformRawInputEventKind, PlatformRawKeyEvent,
    PlatformRawPointerEvent, PlatformRawTextEvent, PlatformRawTouchEvent, PlatformRawWheelEvent, RawDragEventType,
    RawInputModifiers, RawKeyEventType, RawPointerEventType, RawPointerPoint, WindowDragTrigger, WindowId,
};
use ferroui_windowing_contracts::platform::{
    AcrylicPlatformCompensationLevels, ICursorImpl, IPopupImpl, IScreenImpl, ITopLevelImpl, IWindowBaseImpl,
    IWindowIconImpl, IWindowImpl, PlatformRequestedDrawnDecoration, PlatformThemeVariant, WindowCloseReason,
    WindowDecorations, WindowEdge, WindowResizeReason, WindowState, WindowTransparencyLevel,
};
use ferroui_windowing_contracts::popup_positioning::{
    IPopupPositioner, ManagedPopupPositioner, ManagedPopupPositionerPopupImplHelper,
};
use raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Instant;

ferroui_platform_core::ferro_thread_local! {
    /// `_nextGlobalZOrder`: per thread, as the windows of a headless
    /// application live on its one UI thread.
    static NEXT_GLOBAL_Z_ORDER: Cell<i32> = const { Cell::new(1) };
}

fn next_global_z_order() -> i32 {
    NEXT_GLOBAL_Z_ORDER.with(|next| {
        let value = next.get();
        next.set(value + 1);
        value
    })
}

type Callback<F> = RefCell<Option<Rc<F>>>;

fn get<F: ?Sized>(callback: &Callback<F>) -> Option<Rc<F>> {
    callback.borrow().clone()
}

fn set<F: ?Sized>(callback: &Callback<F>, value: Option<Rc<F>>) {
    let old = callback.replace(value);
    drop(old);
}

/// Virtual top-level window and popup implementation for standalone headless execution.
pub struct HeadlessWindowImpl {
    this: Weak<HeadlessWindowImpl>,
    window_id: WindowId,
    screen: Rc<dyn IScreenImpl>,
    st: Instant,
    // What a frame uses of the window (the size and the scaling a framebuffer is created with,
    // and the last rendered frame under its lock): shared with the render thread.
    surface: Arc<HeadlessWindowSurface>,
    #[cfg(feature = "vulkan")]
    vulkan_surface: Option<Arc<ferroui_vulkan::offscreen::OffscreenVulkanSurface>>,
    #[cfg(all(target_os = "macos", feature = "metal"))]
    metal_surface: Option<Arc<ferroui_metal::offscreen::OffscreenMetalSurface>>,
    options: SharedHeadlessOptions,
    popup_parent: Option<Rc<HeadlessWindowImpl>>,
    popup_positioner: RefCell<Option<Rc<dyn IPopupPositioner>>>,
    is_popup: bool,

    z_order: Cell<i32>,
    position: Cell<PixelPoint>,
    handle: Rc<dyn IPlatformHandle>,
    window_state: Cell<WindowState>,
    transparency_level: Cell<WindowTransparencyLevel>,

    input: Callback<dyn Fn(Rc<PlatformRawInputEvent>)>,
    paint: Callback<dyn Fn(Rect)>,
    resized: Callback<dyn Fn(Size, WindowResizeReason)>,
    scaling_changed: Callback<dyn Fn(f64)>,
    closed: Callback<dyn Fn()>,
    position_changed: Callback<dyn Fn(PixelPoint)>,
    deactivated: Callback<dyn Fn()>,
    activated: Callback<dyn Fn()>,
    window_state_changed: Callback<dyn Fn(WindowState)>,
    closing: Callback<dyn Fn(WindowCloseReason) -> bool>,
    transparency_level_changed: Callback<dyn Fn(WindowTransparencyLevel)>,
    got_input_when_disabled: Callback<dyn Fn()>,
    extend_client_area_to_decorations_changed: Callback<dyn Fn(bool)>,
    lost_focus: Callback<dyn Fn()>,
}

impl HeadlessWindowImpl {
    /// Creates a new top-level virtual headless window governed by `options`.
    pub fn new(options: &SharedHeadlessOptions) -> Rc<HeadlessWindowImpl> {
        Self::create(options, None)
    }

    /// Creates a popup owned by `popup_parent`.
    fn new_popup(popup_parent: Rc<HeadlessWindowImpl>) -> Rc<HeadlessWindowImpl> {
        let options = popup_parent.options.clone();
        let popup = Self::create(&options, Some(popup_parent.clone()));

        let weak = Rc::downgrade(&popup);
        let parent: Rc<dyn ITopLevelImpl> = popup_parent;
        let helper = ManagedPopupPositionerPopupImplHelper::new(
            parent,
            Rc::new(move |position, size: Size, scaling| {
                if let Some(popup) = weak.upgrade() {
                    popup.popup_move_resize(position, size, scaling);
                }
            }),
        );
        let positioner: Rc<dyn IPopupPositioner> = Rc::new(ManagedPopupPositioner::new(Rc::new(helper)));
        *popup.popup_positioner.borrow_mut() = Some(positioner);
        popup
    }

    fn create(options: &SharedHeadlessOptions, popup_parent: Option<Rc<HeadlessWindowImpl>>) -> Rc<HeadlessWindowImpl> {
        let screen: Rc<dyn IScreenImpl> = HeadlessScreensStub::new();
        let frame_buffer_format = options.read().frame_buffer_format;
        // A popup starts with the render scaling of its parent.
        let render_scaling = popup_parent.as_ref().map_or(1.0, |popup_parent| popup_parent.surface.render_scaling());
        let is_popup = popup_parent.is_some();

        let initial_size = Size::new(1024.0, 768.0);
        #[cfg(feature = "vulkan")]
        let vulkan_surface = crate::ferro_headless_platform::FerroHeadlessPlatform::vulkan_graphics().map(|_| {
            let pixel_size = ferroui_geometry::PixelSize::new(
                (initial_size.width * render_scaling).round().max(1.0) as i32,
                (initial_size.height * render_scaling).round().max(1.0) as i32,
            );
            ferroui_vulkan::offscreen::OffscreenVulkanSurface::with_presentation(
                pixel_size,
                render_scaling,
                ferroui_vulkan::offscreen::OffscreenFramePresentation::Kept,
                None,
            )
        });
        #[cfg(all(target_os = "macos", feature = "metal"))]
        let metal_surface = crate::ferro_headless_platform::FerroHeadlessPlatform::metal_graphics().map(|_| {
            let pixel_size = ferroui_geometry::PixelSize::new(
                (initial_size.width * render_scaling).round().max(1.0) as i32,
                (initial_size.height * render_scaling).round().max(1.0) as i32,
            );
            ferroui_metal::offscreen::OffscreenMetalSurface::new(
                pixel_size,
                render_scaling,
                crate::ferro_headless_platform::FerroHeadlessPlatform::metal_presentation(),
                None,
            )
        });

        Rc::new_cyclic(|this| HeadlessWindowImpl {
            this: this.clone(),
            window_id: WindowId::next(),
            screen,
            st: Instant::now(),
            surface: HeadlessWindowSurface::new(frame_buffer_format, initial_size, render_scaling),
            #[cfg(feature = "vulkan")]
            vulkan_surface,
            #[cfg(all(target_os = "macos", feature = "metal"))]
            metal_surface,
            options: options.clone(),
            popup_parent,
            popup_positioner: RefCell::new(None),
            is_popup,
            z_order: Cell::new(0),
            position: Cell::new(PixelPoint::default()),
            handle: Rc::new(PlatformHandle::new(0, Some("STUB"))),
            window_state: Cell::new(WindowState::Normal),
            transparency_level: Cell::new(WindowTransparencyLevel::transparent()),
            input: RefCell::new(None),
            paint: RefCell::new(None),
            resized: RefCell::new(None),
            scaling_changed: RefCell::new(None),
            closed: RefCell::new(None),
            position_changed: RefCell::new(None),
            deactivated: RefCell::new(None),
            activated: RefCell::new(None),
            window_state_changed: RefCell::new(None),
            closing: RefCell::new(None),
            transparency_level_changed: RefCell::new(None),
            got_input_when_disabled: RefCell::new(None),
            extend_client_area_to_decorations_changed: RefCell::new(None),
            lost_focus: RefCell::new(None),
        })
    }

    fn rc(&self) -> Rc<HeadlessWindowImpl> {
        self.this.upgrade().expect("the window implementation is alive while it is used")
    }

    /// Whether this virtual window was created as a popup.
    pub fn is_popup(&self) -> bool {
        self.is_popup
    }

    /// The parent of a popup, if any.
    pub fn popup_parent(&self) -> Option<&Rc<HeadlessWindowImpl>> {
        self.popup_parent.as_ref()
    }

    /// Returns the window's virtual Z-order counter.
    pub fn z_order(&self) -> i32 {
        self.z_order.get()
    }

    fn popup_move_resize(&self, position: PixelPoint, size: Size, scaling: f64) {
        self.position.set(position);
        if let Some(position_changed) = get(&self.position_changed) {
            position_changed(position);
        }
        if self.surface.render_scaling() != scaling {
            self.set_render_scaling(scaling);
        }
        self.do_resize(size, WindowResizeReason::Unspecified);
    }

    #[cfg(feature = "vulkan")]
    fn sync_vulkan_surface_metrics(&self) {
        if let Some(vk_surface) = &self.vulkan_surface {
            let size = self.surface.client_size();
            let scaling = self.surface.render_scaling();
            let pixel_size = ferroui_geometry::PixelSize::new(
                (size.width * scaling).round().max(1.0) as i32,
                (size.height * scaling).round().max(1.0) as i32,
            );
            vk_surface.resize(pixel_size, scaling);
        }
    }

    #[cfg(all(target_os = "macos", feature = "metal"))]
    fn sync_metal_surface_metrics(&self) {
        if let Some(mtl_surface) = &self.metal_surface {
            let size = self.surface.client_size();
            let scaling = self.surface.render_scaling();
            let pixel_size = ferroui_geometry::PixelSize::new(
                (size.width * scaling).round().max(1.0) as i32,
                (size.height * scaling).round().max(1.0) as i32,
            );
            mtl_surface.resize(pixel_size, scaling);
        }
    }

    fn do_resize(&self, client_size: Size, reason: WindowResizeReason) {
        if self.surface.client_size() != client_size {
            self.surface.set_client_size(client_size);
            #[cfg(feature = "vulkan")]
            self.sync_vulkan_surface_metrics();
            #[cfg(all(target_os = "macos", feature = "metal"))]
            self.sync_metal_surface_metrics();
            if let Some(resized) = get(&self.resized) {
                resized(client_size, reason);
            }
        }
    }

    /// Posts the activated notification at input priority.
    fn post_activated(&self) {
        let weak = self.this.clone();
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(activated) = weak.upgrade().and_then(|this| get(&this.activated)) {
                    activated();
                }
            },
            DispatcherPriority::INPUT,
        );
    }

    fn timestamp(&self) -> u64 {
        // The time of the manual clock when it is in use (not from upstream, #2042).
        crate::headless_clock::manual_time().unwrap_or_else(|| self.st.elapsed()).as_millis() as u64
    }

    fn invoke_input(&self, event: PlatformRawInputEvent) {
        if let Some(input) = get(&self.input) {
            input(Rc::new(event));
        }
    }
}

impl HasWindowHandle for HeadlessWindowImpl {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Err(HandleError::NotSupported)
    }
}

impl HasDisplayHandle for HeadlessWindowImpl {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Err(HandleError::NotSupported)
    }
}

impl IOptionalFeatureProvider for HeadlessWindowImpl {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if let Some(feature) = query_headless_extra_feature(self, feature_type) {
            return Some(feature);
        }

        if feature_type == TypeId::of::<dyn IClipboard>() {
            let clipboard = FerroLocator::current().get_service::<dyn IClipboard>()?;
            return Some(Rc::new(clipboard));
        }

        if feature_type == TypeId::of::<dyn IScreenImpl>() {
            return Some(Rc::new(self.screen.clone()));
        }

        None
    }
}

impl IDisposable for HeadlessWindowImpl {
    fn dispose(&self) {
        if let Some(closed) = get(&self.closed) {
            closed();
        }
        #[cfg(feature = "vulkan")]
        if let Some(vk_surface) = &self.vulkan_surface {
            vk_surface.dispose();
        }
        self.surface.dispose_last_rendered_frame();
    }
}

impl ITopLevelImpl for HeadlessWindowImpl {
    fn window_id(&self) -> WindowId {
        self.window_id
    }

    fn desktop_scaling(&self) -> f64 {
        if self.options.read().use_logical_desktop_coordinates {
            1.0
        } else {
            self.surface.render_scaling()
        }
    }

    fn handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        Some(self.handle.clone())
    }

    fn client_size(&self) -> Size {
        self.surface.client_size()
    }

    fn render_scaling(&self) -> f64 {
        self.surface.render_scaling()
    }

    fn surfaces(&self) -> Vec<Arc<dyn IPlatformRenderSurface>> {
        let mut surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = Vec::with_capacity(3);
        #[cfg(all(target_os = "macos", feature = "metal"))]
        if let Some(mtl_surface) = &self.metal_surface {
            surfaces.push(mtl_surface.clone());
        }
        #[cfg(feature = "vulkan")]
        if let Some(vk_surface) = &self.vulkan_surface {
            surfaces.push(vk_surface.clone());
        }
        surfaces.push(self.surface.clone());
        surfaces
    }

    fn render_surfaces(&self) -> Arc<dyn Fn() -> Vec<Arc<dyn IPlatformRenderSurface>> + Send + Sync> {
        let surface = self.surface.clone();
        #[cfg(all(target_os = "macos", feature = "metal"))]
        let metal_surface = self.metal_surface.clone();
        #[cfg(feature = "vulkan")]
        let vulkan_surface = self.vulkan_surface.clone();
        Arc::new(move || {
            let mut surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = Vec::with_capacity(3);
            #[cfg(all(target_os = "macos", feature = "metal"))]
            if let Some(mtl_surface) = &metal_surface {
                surfaces.push(mtl_surface.clone());
            }
            #[cfg(feature = "vulkan")]
            if let Some(vk_surface) = &vulkan_surface {
                surfaces.push(vk_surface.clone());
            }
            surfaces.push(surface.clone());
            surfaces
        })
    }

    fn input(&self) -> Option<Rc<dyn Fn(Rc<PlatformRawInputEvent>)>> {
        get(&self.input)
    }

    fn set_input(&self, value: Option<Rc<dyn Fn(Rc<PlatformRawInputEvent>)>>) {
        set(&self.input, value)
    }

    fn paint(&self) -> Option<Rc<dyn Fn(Rect)>> {
        get(&self.paint)
    }

    fn set_paint(&self, value: Option<Rc<dyn Fn(Rect)>>) {
        set(&self.paint, value)
    }

    fn resized(&self) -> Option<Rc<dyn Fn(Size, WindowResizeReason)>> {
        get(&self.resized)
    }

    fn set_resized(&self, value: Option<Rc<dyn Fn(Size, WindowResizeReason)>>) {
        set(&self.resized, value)
    }

    fn scaling_changed(&self) -> Option<Rc<dyn Fn(f64)>> {
        get(&self.scaling_changed)
    }

    fn set_scaling_changed(&self, value: Option<Rc<dyn Fn(f64)>>) {
        set(&self.scaling_changed, value)
    }

    fn transparency_level_changed(&self) -> Option<Rc<dyn Fn(WindowTransparencyLevel)>> {
        get(&self.transparency_level_changed)
    }

    fn set_transparency_level_changed(&self, value: Option<Rc<dyn Fn(WindowTransparencyLevel)>>) {
        set(&self.transparency_level_changed, value)
    }

    fn point_to_client(&self, point: PixelPoint) -> Point {
        (point - IWindowBaseImpl::position(self)).to_point(ITopLevelImpl::desktop_scaling(self))
    }

    fn point_to_screen(&self, point: Point) -> PixelPoint {
        PixelPoint::from_point(point, ITopLevelImpl::desktop_scaling(self)) + IWindowBaseImpl::position(self)
    }

    fn client_to_screen_transform(&self) -> Option<Matrix> {
        let origin = IWindowBaseImpl::position(self);
        let scale = ITopLevelImpl::desktop_scaling(self);
        Some(Matrix::new(scale, 0.0, 0.0, scale, f64::from(origin.x), f64::from(origin.y)))
    }

    fn set_cursor(&self, _cursor: Option<Rc<dyn ICursorImpl>>) {}

    fn closed(&self) -> Option<Rc<dyn Fn()>> {
        get(&self.closed)
    }

    fn set_closed(&self, value: Option<Rc<dyn Fn()>>) {
        set(&self.closed, value)
    }

    fn lost_focus(&self) -> Option<Rc<dyn Fn()>> {
        get(&self.lost_focus)
    }

    fn set_lost_focus(&self, value: Option<Rc<dyn Fn()>>) {
        set(&self.lost_focus, value)
    }

    fn create_popup(&self) -> Option<Rc<dyn IPopupImpl>> {
        if self.options.read().overlay_popups {
            None
        } else {
            let popup: Rc<dyn IPopupImpl> = HeadlessWindowImpl::new_popup(self.rc());
            Some(popup)
        }
    }

    #[cfg(feature = "language-binding")]
    fn create_popup_for_given(&self) -> Option<Rc<dyn IPopupImpl>> {
        Some(HeadlessWindowImpl::new_popup(self.rc()))
    }

    fn set_transparency_level_hint(&self, transparency_levels: &[WindowTransparencyLevel]) {
        for item in transparency_levels {
            if *item == WindowTransparencyLevel::transparent() {
                self.transparency_level.set(*item);
                return;
            }
        }

        self.transparency_level.set(WindowTransparencyLevel::none());
    }

    fn transparency_level(&self) -> WindowTransparencyLevel {
        self.transparency_level.get()
    }

    fn acrylic_compensation_levels(&self) -> AcrylicPlatformCompensationLevels {
        AcrylicPlatformCompensationLevels::new(1.0, 1.0, 1.0)
    }

    fn set_frame_theme_variant(&self, _theme_variant: Option<PlatformThemeVariant>) {}

    fn as_any(&self) -> &dyn Any {
        self
    }

    // The class implements the window and the popup interface, whatever it was created as.
    fn as_window_base_impl(&self) -> Option<&dyn IWindowBaseImpl> {
        Some(self)
    }

    fn as_window_impl(&self) -> Option<&dyn IWindowImpl> {
        Some(self)
    }

    fn as_popup_impl(&self) -> Option<&dyn IPopupImpl> {
        Some(self)
    }
}

impl IWindowBaseImpl for HeadlessWindowImpl {
    fn frame_size(&self) -> Option<Size> {
        None
    }

    fn show(&self, activate: bool, _is_dialog: bool) {
        if activate {
            self.z_order.set(next_global_z_order());
            // A popup is on top and is never the active window, as on every platform with a screen.
            if !self.is_popup {
                self.post_activated();
            }
        }
    }

    fn hide(&self) {
        let weak = self.this.clone();
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(deactivated) = weak.upgrade().and_then(|this| get(&this.deactivated)) {
                    deactivated();
                }
            },
            DispatcherPriority::INPUT,
        );
    }

    fn position(&self) -> PixelPoint {
        if self.is_popup || self.options.read().supports_window_positioning {
            self.position.get()
        } else {
            PixelPoint::default()
        }
    }

    fn position_changed(&self) -> Option<Rc<dyn Fn(PixelPoint)>> {
        get(&self.position_changed)
    }

    fn set_position_changed(&self, value: Option<Rc<dyn Fn(PixelPoint)>>) {
        set(&self.position_changed, value)
    }

    fn activate(&self) {
        self.z_order.set(next_global_z_order());
        self.post_activated();
    }

    fn deactivated(&self) -> Option<Rc<dyn Fn()>> {
        get(&self.deactivated)
    }

    fn set_deactivated(&self, value: Option<Rc<dyn Fn()>>) {
        set(&self.deactivated, value)
    }

    fn activated(&self) -> Option<Rc<dyn Fn()>> {
        get(&self.activated)
    }

    fn set_activated(&self, value: Option<Rc<dyn Fn()>>) {
        set(&self.activated, value)
    }

    fn max_auto_size_hint(&self) -> Size {
        Size::new(1920.0, 1080.0)
    }

    fn set_topmost(&self, _value: bool) {}
}

impl IWindowImpl for HeadlessWindowImpl {
    fn window_state(&self) -> WindowState {
        self.window_state.get()
    }

    fn set_window_state(&self, value: WindowState) {
        self.window_state.set(value);
    }

    fn window_state_getter_is_usable(&self) -> bool {
        false
    }

    fn window_state_changed(&self) -> Option<Rc<dyn Fn(WindowState)>> {
        get(&self.window_state_changed)
    }

    fn set_window_state_changed(&self, value: Option<Rc<dyn Fn(WindowState)>>) {
        set(&self.window_state_changed, value)
    }

    fn set_title(&self, _title: Option<&str>) {}

    fn set_parent(&self, _parent: Option<Rc<dyn IWindowImpl>>) {}

    fn set_enabled(&self, _enable: bool) {}

    fn got_input_when_disabled(&self) -> Option<Rc<dyn Fn()>> {
        get(&self.got_input_when_disabled)
    }

    fn set_got_input_when_disabled(&self, value: Option<Rc<dyn Fn()>>) {
        set(&self.got_input_when_disabled, value)
    }

    fn set_window_decorations(&self, _enabled: WindowDecorations) {}

    fn set_icon(&self, _icon: Option<Rc<dyn IWindowIconImpl>>) {}

    fn show_taskbar_icon(&self, _value: bool) {}

    fn can_resize(&self, _value: bool) {}

    fn set_can_minimize(&self, _value: bool) {}

    fn set_can_maximize(&self, _value: bool) {}

    fn closing(&self) -> Option<Rc<dyn Fn(WindowCloseReason) -> bool>> {
        get(&self.closing)
    }

    fn set_closing(&self, value: Option<Rc<dyn Fn(WindowCloseReason) -> bool>>) {
        set(&self.closing, value)
    }

    fn is_client_area_extended_to_decorations(&self) -> bool {
        false
    }

    fn extend_client_area_to_decorations_changed(&self) -> Option<Rc<dyn Fn(bool)>> {
        get(&self.extend_client_area_to_decorations_changed)
    }

    fn set_extend_client_area_to_decorations_changed(&self, value: Option<Rc<dyn Fn(bool)>>) {
        set(&self.extend_client_area_to_decorations_changed, value)
    }

    fn needs_managed_decorations(&self) -> bool {
        false
    }

    fn requested_drawn_decorations(&self) -> PlatformRequestedDrawnDecoration {
        PlatformRequestedDrawnDecoration::empty()
    }

    fn extended_margins(&self) -> Thickness {
        Thickness::default()
    }

    fn off_screen_margin(&self) -> Thickness {
        Thickness::default()
    }

    fn begin_move_drag(&self, _e: &WindowDragTrigger) {}

    fn begin_resize_drag(&self, _edge: WindowEdge, _e: &WindowDragTrigger) {}

    fn resize(&self, client_size: Size, reason: WindowResizeReason) {
        if self.surface.client_size() == client_size {
            return;
        }

        // Emulate X11 behavior here
        if self.is_popup {
            self.do_resize(client_size, reason);
        } else {
            let weak = self.this.clone();
            Dispatcher::ui_thread().post_local(
                move || {
                    if let Some(this) = weak.upgrade() {
                        this.do_resize(client_size, reason);
                    }
                },
                DispatcherPriority::SEND,
            );
        }
    }

    fn move_(&self, point: PixelPoint) {
        if !self.options.read().supports_window_positioning {
            return;
        }
        self.position.set(point);
        if let Some(position_changed) = get(&self.position_changed) {
            position_changed(point);
        }
    }

    fn set_min_max_size(&self, _min_size: Size, _max_size: Size) {}

    fn set_extend_client_area_to_decorations_hint(&self, _extend_into_client_area_hint: bool) {}

    fn set_extend_client_area_title_bar_height_hint(&self, _title_bar_height: f64) {}
}

impl IPopupImpl for HeadlessWindowImpl {
    fn popup_positioner(&self) -> Option<Rc<dyn IPopupPositioner>> {
        self.popup_positioner.borrow().clone()
    }

    fn set_window_manager_add_shadow_hint(&self, _enabled: bool) {}

    fn take_focus(&self) {}

    fn set_hit_test_visible(&self, _is_hit_test_visible: bool) {}
}

/// Standalone simulated input and framebuffer capture methods on [`HeadlessWindowImpl`].
impl HeadlessWindowImpl {
    /// The last rendered frame, shared without a copy (not from upstream, #2042).
    pub fn last_frame(&self) -> Option<crate::HeadlessFrame> {
        if let Some(frame) = self.surface.last_frame() {
            return Some(frame);
        }
        #[cfg(all(target_os = "macos", feature = "metal"))]
        if let Some(mtl_surface) = &self.metal_surface {
            if let Some((size, pixels)) = mtl_surface.last_frame() {
                let dpi = Vector::new(96.0 * self.surface.render_scaling(), 96.0 * self.surface.render_scaling());
                return Some(crate::HeadlessFrame::from_bgra(size, dpi, pixels, u64::from(mtl_surface.frames())));
            }
        }
        #[cfg(feature = "vulkan")]
        if let Some(vk_surface) = &self.vulkan_surface {
            if let Some((size, pixels)) = vk_surface.last_frame() {
                let dpi = Vector::new(96.0 * self.surface.render_scaling(), 96.0 * self.surface.render_scaling());
                return Some(crate::HeadlessFrame::from_rgba(size, dpi, pixels, u64::from(vk_surface.frames())));
            }
        }
        None
    }

    /// Number of frames rendered by this window's active surface (works even when GPU readback is disabled).
    pub fn frame_number(&self) -> u64 {
        #[cfg(all(target_os = "macos", feature = "metal"))]
        if let Some(mtl_surface) = &self.metal_surface {
            return u64::from(mtl_surface.frames());
        }
        #[cfg(feature = "vulkan")]
        if let Some(vk_surface) = &self.vulkan_surface {
            return u64::from(vk_surface.frames());
        }
        self.surface.last_frame().map_or(0, |frame| frame.number())
    }

    /// Simulates a keyboard key-down event.
    pub fn key_press(&self, key: Key, modifiers: RawInputModifiers, physical_key: PhysicalKey, key_symbol: Option<&str>) {
        self.key_event(true, key, modifiers, physical_key, key_symbol, KeyDeviceType::Keyboard);
    }

    /// Simulates a keyboard key-up event.
    pub fn key_release(&self, key: Key, modifiers: RawInputModifiers, physical_key: PhysicalKey, key_symbol: Option<&str>) {
        self.key_event(false, key, modifiers, physical_key, key_symbol, KeyDeviceType::Keyboard);
    }

    /// A key of a device going down or up (not from upstream, #2042): the buttons of a gamepad
    /// and of a remote arrive as keys of their device.
    pub fn key_event(
        &self,
        down: bool,
        key: Key,
        modifiers: RawInputModifiers,
        physical_key: PhysicalKey,
        key_symbol: Option<&str>,
        device: KeyDeviceType,
    ) {
        self.invoke_input(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Keyboard,
            self.timestamp(),
            PlatformRawInputEventKind::Key(PlatformRawKeyEvent {
                event_type: if down { RawKeyEventType::KeyDown } else { RawKeyEventType::KeyUp },
                key,
                modifiers,
                physical_key,
                key_device_type: device,
                key_symbol: key_symbol.map(str::to_owned),
                key_text: None,
                alternate_key_text: None,
                consumed_modifiers: None,
                platform_key_info: None,
                platform_event_cookie: None,
                platform_cookie_data: None,
            }),
        ));
    }

    /// Simulates committed text input.
    pub fn text_input(&self, text: &str) {
        self.invoke_input(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Keyboard,
            0,
            PlatformRawInputEventKind::Text(PlatformRawTextEvent::new(text.to_owned())),
        ));
    }

    /// Simulates a mouse button press.
    pub fn mouse_down(&self, point: Point, button: MouseButton, modifiers: RawInputModifiers) {
        let event_type = match button {
            MouseButton::Left => RawPointerEventType::LeftButtonDown,
            MouseButton::Right => RawPointerEventType::RightButtonDown,
            MouseButton::Middle => RawPointerEventType::MiddleButtonDown,
            MouseButton::XButton1 => RawPointerEventType::XButton1Down,
            MouseButton::XButton2 => RawPointerEventType::XButton2Down,
            _ => RawPointerEventType::Move,
        };
        self.invoke_input(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            self.timestamp(),
            PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent::new(
                event_type,
                RawPointerPoint::at(point),
                modifiers,
            )),
        ));
    }

    /// Simulates a mouse move.
    pub fn mouse_move(&self, point: Point, modifiers: RawInputModifiers) {
        self.invoke_input(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            self.timestamp(),
            PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent::new(
                RawPointerEventType::Move,
                RawPointerPoint::at(point),
                modifiers,
            )),
        ));
    }

    /// Simulates a mouse button release.
    pub fn mouse_up(&self, point: Point, button: MouseButton, modifiers: RawInputModifiers) {
        let event_type = match button {
            MouseButton::Left => RawPointerEventType::LeftButtonUp,
            MouseButton::Right => RawPointerEventType::RightButtonUp,
            MouseButton::Middle => RawPointerEventType::MiddleButtonUp,
            MouseButton::XButton1 => RawPointerEventType::XButton1Up,
            MouseButton::XButton2 => RawPointerEventType::XButton2Up,
            _ => RawPointerEventType::Move,
        };
        self.invoke_input(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            self.timestamp(),
            PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent::new(
                event_type,
                RawPointerPoint::at(point),
                modifiers,
            )),
        ));
    }

    /// Simulates a mouse wheel event.
    pub fn mouse_wheel(&self, point: Point, delta: Vector, modifiers: RawInputModifiers) {
        self.invoke_input(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            self.timestamp(),
            PlatformRawInputEventKind::Wheel(PlatformRawWheelEvent::new(
                RawPointerPoint::at(point),
                delta,
                modifiers,
            )),
        ));
    }

    /// Simulates a touch contact event.
    pub fn touch(&self, point: Point, touch_point_id: i64, type_: RawPointerEventType, modifiers: RawInputModifiers) {
        self.invoke_input(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Touch,
            self.timestamp(),
            PlatformRawInputEventKind::Touch(PlatformRawTouchEvent::new(
                type_,
                RawPointerPoint::at(point),
                touch_point_id,
                modifiers,
            )),
        ));
    }

    /// Simulates a drag-and-drop target event.
    pub fn drag_drop(
        &self,
        point: Point,
        type_: RawDragEventType,
        data: Rc<dyn IDataTransfer>,
        effects: DragDropEffects,
        modifiers: RawInputModifiers,
    ) {
        self.invoke_input(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::DragDrop,
            self.timestamp(),
            PlatformRawInputEventKind::Drag(PlatformRawDragEvent {
                event_type: type_,
                location: Cell::new(point),
                data_transfer: data,
                effects: Cell::new(effects),
                input_modifiers: modifiers,
            }),
        ));
    }

    /// Changes the render scaling (DPI scaling) of the headless window.
    pub fn set_render_scaling(&self, scaling: f64) {
        if scaling <= 0.0 {
            panic!("Scaling must be greater than zero. (Parameter 'scaling')");
        }

        if self.surface.render_scaling() == scaling {
            return;
        }

        let old_scaled_size = self.surface.client_size();
        self.surface.set_render_scaling(scaling);
        #[cfg(feature = "vulkan")]
        self.sync_vulkan_surface_metrics();
        #[cfg(all(target_os = "macos", feature = "metal"))]
        self.sync_metal_surface_metrics();
        if let Some(scaling_changed) = get(&self.scaling_changed) {
            scaling_changed(scaling);
        }
        IWindowImpl::resize(self, old_scaled_size, WindowResizeReason::DpiChange);
    }
}
