//! The one top-level of the platform (the port of
//! `FramebufferToplevelImpl.cs`): it covers the output and has no frame,
//! no cursor and no popups.

use crate::input::{IInputBackend, IScreenInfoProvider};
use crate::output::IOutputBackend;
use crate::raw_event_grouping::{IRawEventGrouperDispatchQueue, RawEvent, RawEventGrouper};
use ferroui_geometry::{PixelPoint, Point, Rect, Size, SurfaceOrientation};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_graphics_contracts::platform::ISurfaceOrientation;
use ferroui_platform_core::platform::IOptionalFeatureProvider;
use ferroui_platform_core::IDisposable;
use ferroui_windowing_contracts::input::raw::{PlatformRawInputEvent, PlatformRawInputEventKind, WindowId};
use ferroui_windowing_contracts::platform::{
    AcrylicPlatformCompensationLevels, ICursorImpl, IPlatformHandle, IPopupImpl, ITopLevelImpl, PlatformThemeVariant,
    WindowResizeReason, WindowTransparencyLevel,
};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

type InputCallback = Rc<dyn Fn(Rc<PlatformRawInputEvent>)>;

/// The callbacks of the top-level, which the input queue reaches too.
#[derive(Default)]
struct Callbacks {
    input: RefCell<Option<InputCallback>>,
    paint: RefCell<Option<Rc<dyn Fn(Rect)>>>,
    resized: RefCell<Option<Rc<dyn Fn(Size, WindowResizeReason)>>>,
    scaling_changed: RefCell<Option<Rc<dyn Fn(f64)>>>,
    transparency_level_changed: RefCell<Option<Rc<dyn Fn(WindowTransparencyLevel)>>>,
    closed: RefCell<Option<Rc<dyn Fn()>>>,
    lost_focus: RefCell<Option<Rc<dyn Fn()>>>,
}

pub struct FramebufferToplevelImpl {
    window_id: WindowId,
    output_backend: Arc<dyn IOutputBackend>,
    input_backend: Rc<dyn IInputBackend>,
    input_queue: Rc<RawEventGrouper>,
    callbacks: Rc<Callbacks>,
}

impl FramebufferToplevelImpl {
    /// Creates the top-level over an output and starts the input backend.
    /// `queue` is the raw event queue of the platform.
    pub fn new(
        output_backend: Arc<dyn IOutputBackend>,
        input_backend: Rc<dyn IInputBackend>,
        queue: Option<Rc<dyn IRawEventGrouperDispatchQueue>>,
    ) -> Rc<Self> {
        let window_id = WindowId::next();
        let callbacks = Rc::new(Callbacks::default());
        let input_queue = {
            let callbacks = callbacks.clone();
            Rc::new(RawEventGrouper::new(
                move |grouped_input| {
                    let input = callbacks.input.borrow().clone();
                    if let Some(input) = input {
                        input(grouped_input);
                    }
                },
                queue,
            ))
        };

        let this = Rc::new(Self {
            window_id,
            output_backend,
            input_backend,
            input_queue,
            callbacks,
        });

        // The backend calls on the UI thread (the reference posts each
        // event to it here, with the priority `Send`). Hardware cursor plane
        // position and touch auto-hide update immediately before event grouping
        // so pointer motion stays decoupled from UI-thread frame latency.
        let input_queue = this.input_queue.clone();
        let hw_cursor = this.output_backend.hardware_cursor();
        let screen: Rc<dyn IScreenInfoProvider> = this.clone();
        this.input_backend.initialize(
            screen,
            Rc::new(move |e: RawEvent| {
                if let Some(cursor) = &hw_cursor {
                    match e.kind() {
                        PlatformRawInputEventKind::Pointer(pointer) => {
                            cursor.set_logical_position(pointer.point.position);
                        }
                        PlatformRawInputEventKind::Wheel(wheel) => {
                            cursor.set_logical_position(wheel.point.position);
                        }
                        PlatformRawInputEventKind::Touch(_) => {
                            cursor.on_touch_input();
                        }
                        _ => {}
                    }
                }
                input_queue.handle_event(e);
            }),
        );
        this
    }

    pub fn frame_size(&self) -> Option<Size> {
        None
    }

    /// The output backend driving this top-level.
    pub fn output_backend(&self) -> &Arc<dyn IOutputBackend> {
        &self.output_backend
    }
}

impl IScreenInfoProvider for FramebufferToplevelImpl {
    fn scaled_size(&self) -> Size {
        self.output_backend.pixel_size().to_size(self.render_scaling())
    }

    fn as_surface_orientation(&self) -> Option<&dyn ISurfaceOrientation> {
        Some(self)
    }

    fn window_id(&self) -> WindowId {
        self.window_id
    }
}

impl ISurfaceOrientation for FramebufferToplevelImpl {
    fn orientation(&self) -> SurfaceOrientation {
        match self.output_backend.as_surface_orientation() {
            Some(surface_orientation) => surface_orientation.orientation(),
            None => SurfaceOrientation::Rotation0,
        }
    }
}

impl IOptionalFeatureProvider for FramebufferToplevelImpl {
    fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
        None
    }
}

impl IDisposable for FramebufferToplevelImpl {
    /// # Panics
    /// Always: the top-level of the platform lives as long as the
    /// process, as in the reference.
    fn dispose(&self) {
        panic!("Specified method is not supported.");
    }
}

impl ITopLevelImpl for FramebufferToplevelImpl {
    fn window_id(&self) -> WindowId {
        self.window_id
    }

    fn desktop_scaling(&self) -> f64 {
        1.0
    }

    fn handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        self.output_backend.platform_handle()
    }

    fn client_size(&self) -> Size {
        self.scaled_size()
    }

    fn render_scaling(&self) -> f64 {
        self.output_backend.scaling()
    }

    fn surfaces(&self) -> Vec<Arc<dyn IPlatformRenderSurface>> {
        vec![self.output_backend.clone().as_render_surface()]
    }

    fn input(&self) -> Option<InputCallback> {
        self.callbacks.input.borrow().clone()
    }

    fn set_input(&self, value: Option<InputCallback>) {
        *self.callbacks.input.borrow_mut() = value;
    }

    fn paint(&self) -> Option<Rc<dyn Fn(Rect)>> {
        self.callbacks.paint.borrow().clone()
    }

    fn set_paint(&self, value: Option<Rc<dyn Fn(Rect)>>) {
        *self.callbacks.paint.borrow_mut() = value;
    }

    fn resized(&self) -> Option<Rc<dyn Fn(Size, WindowResizeReason)>> {
        self.callbacks.resized.borrow().clone()
    }

    fn set_resized(&self, value: Option<Rc<dyn Fn(Size, WindowResizeReason)>>) {
        *self.callbacks.resized.borrow_mut() = value;
    }

    fn scaling_changed(&self) -> Option<Rc<dyn Fn(f64)>> {
        self.callbacks.scaling_changed.borrow().clone()
    }

    fn set_scaling_changed(&self, value: Option<Rc<dyn Fn(f64)>>) {
        *self.callbacks.scaling_changed.borrow_mut() = value;
    }

    fn transparency_level_changed(&self) -> Option<Rc<dyn Fn(WindowTransparencyLevel)>> {
        self.callbacks.transparency_level_changed.borrow().clone()
    }

    fn set_transparency_level_changed(&self, value: Option<Rc<dyn Fn(WindowTransparencyLevel)>>) {
        *self.callbacks.transparency_level_changed.borrow_mut() = value;
    }

    fn point_to_client(&self, point: PixelPoint) -> Point {
        point.to_point(1.0)
    }

    fn point_to_screen(&self, point: Point) -> PixelPoint {
        PixelPoint::from_point(point, 1.0)
    }

    fn set_cursor(&self, cursor: Option<Rc<dyn ICursorImpl>>) {
        if let Some(hw_cursor) = self.output_backend.hardware_cursor() {
            hw_cursor.set_cursor_impl(cursor.as_deref());
        }
    }

    fn closed(&self) -> Option<Rc<dyn Fn()>> {
        self.callbacks.closed.borrow().clone()
    }

    fn set_closed(&self, value: Option<Rc<dyn Fn()>>) {
        *self.callbacks.closed.borrow_mut() = value;
    }

    fn lost_focus(&self) -> Option<Rc<dyn Fn()>> {
        self.callbacks.lost_focus.borrow().clone()
    }

    fn set_lost_focus(&self, value: Option<Rc<dyn Fn()>>) {
        *self.callbacks.lost_focus.borrow_mut() = value;
    }

    fn create_popup(&self) -> Option<Rc<dyn IPopupImpl>> {
        None
    }

    fn set_transparency_level_hint(&self, _transparency_levels: &[WindowTransparencyLevel]) {}

    fn transparency_level(&self) -> WindowTransparencyLevel {
        WindowTransparencyLevel::none()
    }

    fn acrylic_compensation_levels(&self) -> AcrylicPlatformCompensationLevels {
        AcrylicPlatformCompensationLevels::new(1.0, 1.0, 1.0)
    }

    fn set_frame_theme_variant(&self, _theme_variant: Option<PlatformThemeVariant>) {}

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests for this file.
    use super::*;
    use crate::input::null_input::NullInputBackend;
    use crate::native_unsafe_methods::fb_var_screeninfo;
    use crate::output::{FbDevOutputOptions, FbdevOutput, FileFbDevice};

    #[test]
    fn the_client_size_is_the_size_of_the_output_divided_by_its_scaling() {
        let path = std::env::temp_dir().join(format!("ferroui-linuxfb-toplevel-{}.fb", std::process::id()));
        let var_info = fb_var_screeninfo { xres: 320, yres: 240, bits_per_pixel: 32, ..Default::default() };
        let device = FileFbDevice::create(&path.to_string_lossy(), var_info).unwrap();
        let options = FbDevOutputOptions { scaling: 2.0, ..Default::default() };
        let output = FbdevOutput::with_device(Box::new(device), options).unwrap();
        let top_level = FramebufferToplevelImpl::new(output.clone(), Rc::new(NullInputBackend::new()), None);

        assert_eq!(top_level.render_scaling(), 2.0);
        assert_eq!(top_level.client_size(), Size::new(160.0, 120.0));
        assert_eq!(top_level.scaled_size(), Size::new(160.0, 120.0));
        assert_eq!(top_level.desktop_scaling(), 1.0);
        assert_eq!(top_level.orientation(), SurfaceOrientation::Rotation0);
        assert!(top_level.handle().is_none() && top_level.create_popup().is_none() && top_level.frame_size().is_none());
        assert_eq!(top_level.surfaces().len(), 1);
        assert!(top_level.surfaces()[0].as_framebuffer_surface().is_some());
        assert_eq!(top_level.point_to_client(PixelPoint::new(3, 4)), Point::new(3.0, 4.0));
        assert_eq!(top_level.point_to_screen(Point::new(3.0, 4.0)), PixelPoint::new(3, 4));

        output.set_scaling(1.0);
        assert_eq!(top_level.client_size(), Size::new(320.0, 240.0));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn toplevel_routes_cursor_shapes_pointer_positions_and_touch_auto_hide_to_hardware_cursor() {
        use crate::output::drm_cursor::tests::MockCursorPlaneOps;
        use crate::output::{DrmCursorFactory, DrmHardwareCursorController};
        use crate::{DrmOutputOptions, HardwareCursorPolicy};
        use ferroui_geometry::PixelSize;
        use ferroui_windowing_contracts::input::raw::{
            InputDeviceId, InputDeviceKind, PlatformRawPointerEvent, PlatformRawTouchEvent, RawPointerEventType,
            RawPointerPoint,
        };
        use ferroui_windowing_contracts::input::{RawInputModifiers, StandardCursorType};
        use ferroui_windowing_contracts::platform::ICursorFactory;

        struct MockCursorOutput {
            cursor: Arc<DrmHardwareCursorController>,
        }
        impl IPlatformRenderSurface for MockCursorOutput {
            fn as_any(&self) -> &dyn Any {
                self
            }
        }
        impl IOutputBackend for MockCursorOutput {
            fn pixel_size(&self) -> PixelSize {
                PixelSize::new(1280, 720)
            }
            fn scaling(&self) -> f64 {
                1.0
            }
            fn set_scaling(&self, _value: f64) {}
            fn as_render_surface(self: Arc<Self>) -> Arc<dyn IPlatformRenderSurface> {
                self
            }
            fn hardware_cursor(&self) -> Option<Arc<DrmHardwareCursorController>> {
                Some(self.cursor.clone())
            }
        }

        struct TestInput {
            cb: RefCell<Option<Rc<dyn Fn(RawEvent)>>>,
        }
        impl IInputBackend for TestInput {
            fn initialize(&self, _screen: Rc<dyn IScreenInfoProvider>, on_input: Rc<dyn Fn(RawEvent)>) {
                *self.cb.borrow_mut() = Some(on_input);
            }
        }

        let ops = MockCursorPlaneOps::new(true);
        let opts = DrmOutputOptions { cursor_policy: HardwareCursorPolicy::Auto, ..Default::default() };
        let cursor =
            DrmHardwareCursorController::new_with_ops(ops, 10, PixelSize::new(1280, 720), &opts).unwrap();
        let output = Arc::new(MockCursorOutput { cursor: cursor.clone() });
        let input = Rc::new(TestInput { cb: RefCell::new(None) });
        let top_level = FramebufferToplevelImpl::new(output, input.clone(), None);

        let factory = DrmCursorFactory;
        top_level.set_cursor(Some(factory.get_cursor(StandardCursorType::Hand)));
        assert!(!cursor.is_visible(), "Auto policy keeps cursor hidden before pointer input");

        let emit = input.cb.borrow().clone().unwrap();
        let wid = ITopLevelImpl::window_id(&*top_level);
        let ptr_event = Rc::new(PlatformRawInputEvent::new(
            wid,
            InputDeviceId::new(1),
            InputDeviceKind::Mouse,
            1,
            PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent::new(
                RawPointerEventType::Move,
                RawPointerPoint::at(Point::new(320.0, 240.0)),
                RawInputModifiers::NONE,
            )),
        ));
        emit(ptr_event);
        assert!(cursor.is_visible());
        assert_eq!(cursor.physical_position(), (320, 240));

        let touch_event = Rc::new(PlatformRawInputEvent::new(
            wid,
            InputDeviceId::new(2),
            InputDeviceKind::Touch,
            2,
            PlatformRawInputEventKind::Touch(PlatformRawTouchEvent::new(
                RawPointerEventType::TouchBegin,
                RawPointerPoint::at(Point::new(100.0, 100.0)),
                1,
                RawInputModifiers::NONE,
            )),
        ));
        emit(touch_event);
        assert!(!cursor.is_visible());
        assert_eq!(cursor.stats().touch_auto_hides, 1);
    }
}
