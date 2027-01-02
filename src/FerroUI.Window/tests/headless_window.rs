//! Standalone integration tests for `ferroui-window`: raw-window-handle 0.6 extraction,
//! headless window lifecycle, multi-window properties, IME, custom RGBA cursors,
//! thread-safe `EventLoopProxy` wakeups/user events, and native popups.

use ferroui_window::raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, AppKitDisplayHandle, AppKitWindowHandle, RawDisplayHandle,
    RawWindowHandle, UiKitDisplayHandle, UiKitWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
    WebCanvasWindowHandle, WebDisplayHandle, WebWindowHandle, Win32WindowHandle, WindowsDisplayHandle,
    XcbDisplayHandle, XcbWindowHandle, XlibDisplayHandle, XlibWindowHandle,
};
use ferroui_window::{PlatformHandle, PlatformRawHandle, RawDisplayKind, RawHandlesInfo, RawWindowKind};
use std::ffi::c_void;
use std::num::{NonZeroIsize, NonZeroU32};
use std::ptr::NonNull;

#[test]
fn raw_handles_info_extracts_all_platforms() {
    let mut dummy_a = 1usize;
    let mut dummy_b = 2usize;
    let ptr_a = NonNull::from(&mut dummy_a).cast::<c_void>();
    let ptr_b = NonNull::from(&mut dummy_b).cast::<c_void>();
    let addr_a = ptr_a.as_ptr() as usize;
    let addr_b = ptr_b.as_ptr() as usize;

    // Win32 (with HINSTANCE in extra_ptr)
    let mut win32 = Win32WindowHandle::new(NonZeroIsize::new(0x1111).unwrap());
    win32.hinstance = NonZeroIsize::new(0x2222);
    let info = RawHandlesInfo::from_raw(
        Some(RawWindowHandle::Win32(win32)),
        Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
    );
    assert_eq!(
        info,
        RawHandlesInfo {
            window_kind: RawWindowKind::Win32,
            window_ptr: 0x1111,
            extra_ptr: 0x2222,
            display_kind: RawDisplayKind::Windows,
            display_ptr: 0,
        }
    );

    // AppKit
    let info = RawHandlesInfo::from_raw(
        Some(RawWindowHandle::AppKit(AppKitWindowHandle::new(ptr_a))),
        Some(RawDisplayHandle::AppKit(AppKitDisplayHandle::new())),
    );
    assert_eq!(info.window_kind, RawWindowKind::AppKit);
    assert_eq!(info.window_ptr, addr_a);
    assert_eq!(info.display_kind, RawDisplayKind::AppKit);

    // UIKit (with UIViewController in extra_ptr)
    let mut uikit = UiKitWindowHandle::new(ptr_a);
    uikit.ui_view_controller = Some(ptr_b);
    let info = RawHandlesInfo::from_raw(
        Some(RawWindowHandle::UiKit(uikit)),
        Some(RawDisplayHandle::UiKit(UiKitDisplayHandle::new())),
    );
    assert_eq!(info.window_kind, RawWindowKind::UiKit);
    assert_eq!(info.window_ptr, addr_a);
    assert_eq!(info.extra_ptr, addr_b);
    assert_eq!(info.display_kind, RawDisplayKind::UiKit);

    // Xlib (with visual_id in extra_ptr and Display* in display_ptr)
    let mut xlib = XlibWindowHandle::new(0x3333);
    xlib.visual_id = 0x44;
    let info = RawHandlesInfo::from_raw(
        Some(RawWindowHandle::Xlib(xlib)),
        Some(RawDisplayHandle::Xlib(XlibDisplayHandle::new(Some(ptr_b), 0))),
    );
    assert_eq!(info.window_kind, RawWindowKind::Xlib);
    assert_eq!(info.window_ptr, 0x3333);
    assert_eq!(info.extra_ptr, 0x44);
    assert_eq!(info.display_kind, RawDisplayKind::Xlib);
    assert_eq!(info.display_ptr, addr_b);

    // Xcb
    let mut xcb = XcbWindowHandle::new(NonZeroU32::new(0x5555).unwrap());
    xcb.visual_id = NonZeroU32::new(0x66);
    let info = RawHandlesInfo::from_raw(
        Some(RawWindowHandle::Xcb(xcb)),
        Some(RawDisplayHandle::Xcb(XcbDisplayHandle::new(Some(ptr_b), 0))),
    );
    assert_eq!(info.window_kind, RawWindowKind::Xcb);
    assert_eq!(info.window_ptr, 0x5555);
    assert_eq!(info.extra_ptr, 0x66);
    assert_eq!(info.display_kind, RawDisplayKind::Xcb);
    assert_eq!(info.display_ptr, addr_b);

    // Wayland
    let info = RawHandlesInfo::from_raw(
        Some(RawWindowHandle::Wayland(WaylandWindowHandle::new(ptr_a))),
        Some(RawDisplayHandle::Wayland(WaylandDisplayHandle::new(ptr_b))),
    );
    assert_eq!(info.window_kind, RawWindowKind::Wayland);
    assert_eq!(info.window_ptr, addr_a);
    assert_eq!(info.display_kind, RawDisplayKind::Wayland);
    assert_eq!(info.display_ptr, addr_b);

    // Android
    let info = RawHandlesInfo::from_raw(
        Some(RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(ptr_a))),
        Some(RawDisplayHandle::Android(AndroidDisplayHandle::new())),
    );
    assert_eq!(info.window_kind, RawWindowKind::Android);
    assert_eq!(info.window_ptr, addr_a);
    assert_eq!(info.display_kind, RawDisplayKind::Android);

    // Web (id + canvas pointer)
    let info = RawHandlesInfo::from_raw(
        Some(RawWindowHandle::Web(WebWindowHandle::new(77))),
        Some(RawDisplayHandle::Web(WebDisplayHandle::new())),
    );
    assert_eq!(info.window_kind, RawWindowKind::Web);
    assert_eq!(info.window_ptr, 77);
    assert_eq!(info.display_kind, RawDisplayKind::Web);

    let info_canvas = RawHandlesInfo::from_raw(
        Some(RawWindowHandle::WebCanvas(WebCanvasWindowHandle::new(ptr_a))),
        Some(RawDisplayHandle::Web(WebDisplayHandle::new())),
    );
    assert_eq!(info_canvas.window_kind, RawWindowKind::Web);
    assert_eq!(info_canvas.window_ptr, addr_a);

    // Headless
    let headless = RawHandlesInfo::from_raw(None, None);
    assert_eq!(headless, RawHandlesInfo::headless());
    assert!(headless.is_headless());
}

#[test]
fn raw_handles_info_from_platform_handle_descriptors() {
    let hwnd = PlatformHandle::new(0x1234, Some("HWND"));
    let info = RawHandlesInfo::from_has_handles(&PlatformRawHandle(&hwnd));
    assert_eq!(info.window_kind, RawWindowKind::Win32);
    assert_eq!(info.window_ptr, 0x1234);
    assert_eq!(info.display_kind, RawDisplayKind::Windows);

    let stub = PlatformHandle::new(0, Some("STUB"));
    let stub_info = RawHandlesInfo::from_has_handles(&PlatformRawHandle(&stub));
    assert!(stub_info.is_headless());
}

#[cfg(feature = "headless")]
mod headless_tests {
    use ferroui_window::contracts::input::{
        PlatformRawInputEvent, PlatformRawInputEventKind, PlatformRawPointerEvent, RawPointerEventType, RawPointerPoint,
    };
    use ferroui_window::headless::{FerroHeadlessPlatformOptions, HeadlessPlatform, HeadlessWindowImpl};
    use ferroui_window::{
        BackendKind, Cursor, Event, EventLoop, ImeEvent, InputDeviceId, InputDeviceKind, Point, PopupAnchor,
        PopupBuilder, PopupGravity, RawInputModifiers, Rect, Size, WindowBuilder, WindowDecorations, WindowDragTrigger,
        WindowEdge, WindowError, WindowEvent, WindowState,
    };
    use std::rc::Rc;
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use std::time::Duration;

    static UI_TEST_LOCK: Mutex<()> = Mutex::new(());

    struct UiTestGuard(MutexGuard<'static, ()>);
    impl UiTestGuard {
        fn lock() -> Self {
            let guard = UI_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
            ferroui_window::core::threading::Dispatcher::reset_for_unit_tests();
            Self(guard)
        }
    }
    impl Drop for UiTestGuard {
        fn drop(&mut self) {
            ferroui_window::core::threading::Dispatcher::reset_for_unit_tests();
            let _ = &self.0;
        }
    }

    #[test]
    fn headless_window_lifecycle_properties_ime_cursor_and_raw_handles() {
        let _guard = UiTestGuard::lock();
        let event_loop = EventLoop::headless().expect("headless event loop");

        let parent = event_loop
            .active()
            .create_window(
                WindowBuilder::new()
                    .with_title("Parent Window")
                    .with_inner_size(Size::new(640.0, 480.0)),
            )
            .expect("parent window");

        let child = event_loop
            .active()
            .create_window(
                WindowBuilder::new()
                    .with_title("Child Dialog")
                    .with_parent(&parent)
                    .with_inner_size(Size::new(320.0, 200.0))
                    .with_decorations(false)
                    .with_opacity(0.8),
            )
            .expect("child window");

        assert_eq!(child.decorations(), WindowDecorations::None);
        assert!((child.opacity() - 0.8).abs() < 1e-9);
        assert!(child.is_enabled());

        // Multi-window ownership, modality, z-order, decorations (bool & enum), opacity, min/max size, drags.
        child.set_parent(Some(&parent));
        child.set_parent(None);
        child.set_enabled(false);
        assert!(!child.is_enabled());
        child.set_enabled(true);
        assert!(child.is_enabled());

        child.show_with_options(true, true);
        child.set_topmost(true);
        assert!(child.is_topmost());

        child.set_decorations(true);
        assert_eq!(child.decorations(), WindowDecorations::Full);
        child.set_decorations(WindowDecorations::BorderOnly);
        assert_eq!(child.decorations(), WindowDecorations::BorderOnly);
        child.set_decorations(false);
        assert_eq!(child.decorations(), WindowDecorations::None);

        child.set_opacity(0.5);
        assert!((child.opacity() - 0.5).abs() < 1e-9);
        child.set_opacity(1.5);
        assert!((child.opacity() - 1.0).abs() < 1e-9);

        child.set_min_size(Size::new(160.0, 120.0));
        child.set_max_size(Some(Size::new(1024.0, 768.0)));
        assert_eq!(child.min_size(), Size::new(160.0, 120.0));
        assert_eq!(child.max_size(), Size::new(1024.0, 768.0));
        child.set_min_size(None);
        assert_eq!(child.min_size(), Size::new(0.0, 0.0));

        child.set_window_state(WindowState::Maximized);
        assert_eq!(child.window_state(), WindowState::Maximized);

        let trigger = WindowDragTrigger::default();
        child.begin_move_drag(&trigger);
        child.begin_resize_drag(WindowEdge::SouthEast, &trigger);

        // IME controls.
        let ime_rect = Rect::new(12.0, 24.0, 2.0, 18.0);
        child.set_ime_cursor_rect(ime_rect);
        assert_eq!(child.ime_cursor_rect(), ime_rect);
        child.set_ime_active(true);
        assert!(child.is_ime_active());
        child.set_ime_active(false);
        assert!(!child.is_ime_active());

        // Custom RGBA cursor (valid + invalid buffer validation).
        let rgba = vec![255u8; 4 * 4 * 4];
        let custom_cursor = Cursor::from_rgba(&rgba, 4, 4, 1, 1).expect("custom headless RGBA cursor");
        child.set_cursor(Some(&custom_cursor));
        child.set_cursor(None);
        assert!(matches!(
            Cursor::from_rgba(&rgba[..8], 4, 4, 0, 0),
            Err(WindowError::InvalidArgument(_))
        ));

        // Compositor/host escape hatches & RawHandlesInfo.
        let top_level = child.top_level_impl();
        assert_eq!(top_level.window_id(), child.id());
        assert!(!child.render_surfaces().is_empty());
        assert!(!(child.render_surfaces_provider())().is_empty());

        let handles = child.raw_handles_info().expect("headless raw_handles_info");
        assert!(handles.is_headless());

        child.close();
        assert!(matches!(child.raw_handles_info(), Err(WindowError::HandleUnavailable(_))));
    }

    #[test]
    fn headless_pump_events_collect_proxy_user_events_and_pointer_transitions() {
        let _guard = UiTestGuard::lock();
        let mut event_loop = EventLoop::headless().expect("headless event loop");
        let proxy = event_loop.create_proxy();

        let window = event_loop
            .active()
            .create_window(WindowBuilder::new().with_title("Event Window").with_inner_size(Size::new(400.0, 300.0)))
            .expect("window");

        // Post user events and wake up from a background thread.
        let bg_proxy = proxy.clone();
        let bg = std::thread::spawn(move || {
            bg_proxy.post_user_event(0xCAFE, 0x1234).expect("post_user_event");
            bg_proxy.wake_up();
        });
        bg.join().expect("join background proxy thread");

        // Trigger WindowStateChanged callback, pointer enter/move/leave, and IME enable/disable.
        if let Some(cb) = window.raw_impl().window_state_changed() {
            cb(WindowState::Minimized);
            cb(WindowState::Normal);
        }
        let hw = window
            .raw_impl()
            .as_any()
            .downcast_ref::<HeadlessWindowImpl>()
            .expect("HeadlessWindowImpl");
        hw.mouse_move(Point::new(15.0, 25.0), RawInputModifiers::NONE);
        if let Some(input_cb) = window.raw_impl().input() {
            input_cb(Rc::new(PlatformRawInputEvent::new(
                window.id(),
                InputDeviceId::PRIMARY,
                InputDeviceKind::Mouse,
                100,
                PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent::new(
                    RawPointerEventType::LeaveWindow,
                    RawPointerPoint::at(Point::new(15.0, 25.0)),
                    RawInputModifiers::NONE,
                )),
            )));
        }
        window.set_ime_active(true);
        window.set_ime_active(false);

        let events = event_loop.pump_events_collect(Some(Duration::ZERO));
        assert!(events.iter().any(|e| matches!(e, Event::Resumed)));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { event: WindowEvent::UserEvent(0xCAFE, 0x1234), .. }
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { event: WindowEvent::WindowStateChanged(WindowState::Minimized), .. }
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { event: WindowEvent::WindowStateChanged(WindowState::Normal), .. }
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { event: WindowEvent::PointerEntered { position, .. }, .. }
                if *position == Point::new(15.0, 25.0)
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { event: WindowEvent::PointerMoved(_), .. }
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { event: WindowEvent::PointerLeft { .. }, .. }
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { event: WindowEvent::Ime(ImeEvent::Enabled), .. }
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { event: WindowEvent::Ime(ImeEvent::Disabled), .. }
        )));
    }

    #[test]
    fn headless_popup_overlay_unsupported_and_native_popup_api() {
        let _guard = UiTestGuard::lock();

        // 1. Default headless uses overlay popups, so native `create_popup()` returns Unsupported.
        {
            let event_loop = EventLoop::headless().expect("headless event loop");
            let window = event_loop
                .active()
                .create_window(WindowBuilder::new().with_inner_size(Size::new(500.0, 400.0)))
                .expect("window");
            assert!(matches!(window.create_popup(), Err(WindowError::Unsupported(_))));
        }

        // 2. Native-popup headless backend supports PopupBuilder, IPopupPositioner, and Popup lifecycle.
        ferroui_window::core::threading::Dispatcher::reset_for_unit_tests();
        let platform = HeadlessPlatform::new(FerroHeadlessPlatformOptions {
            overlay_popups: false,
            ..FerroHeadlessPlatformOptions::default()
        });
        let mut event_loop: EventLoop<()> = EventLoop::with_platform(platform, BackendKind::Headless);
        let window = event_loop
            .active()
            .create_window(WindowBuilder::new().with_inner_size(Size::new(800.0, 600.0)))
            .expect("owner window");

        let builder = PopupBuilder::new()
            .with_size(Size::new(220.0, 140.0))
            .with_anchor_rect(Rect::new(40.0, 50.0, 100.0, 24.0))
            .with_anchor(PopupAnchor::BOTTOM_LEFT)
            .with_gravity(PopupGravity::BOTTOM_RIGHT)
            .with_shadow(true)
            .with_hit_test_visible(true);
        let params = builder.positioner_parameters();

        let popup = window.create_popup_with(builder).expect("native headless popup");
        assert_ne!(popup.id(), window.id());
        assert!(popup.positioner().is_some());
        popup.update_position(params).expect("update popup position");
        assert_eq!(popup.top_level_impl().window_id(), popup.id());
        assert!(!popup.render_surfaces().is_empty());
        assert!(popup.raw_handles_info().expect("popup raw handles").is_headless());

        popup.request_redraw();
        let events = event_loop.pump_events_collect(Some(Duration::ZERO));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { window_id, event: WindowEvent::RedrawRequested { .. } }
                if *window_id == popup.id()
        )));

        popup.hide();
        popup.show();
        popup.close();
        assert!(matches!(popup.raw_handles_info(), Err(WindowError::HandleUnavailable(_))));
    }

    #[test]
    fn two_standalone_headless_event_loops_isolate_services_with_zero_locator_mutations() {
        use ferroui_window::core::LocatorExtensions;
        let _guard = UiTestGuard::lock();
        let scope = ferroui_window::core::FerroLocator::enter_scope();
        let locator = ferroui_window::core::FerroLocator::current();

        // Start from a completely empty FerroLocator scope.
        assert!(locator.get_service::<dyn ferroui_window::contracts::platform::IWindowingPlatform>().is_none());
        assert!(locator.get_service::<dyn ferroui_window::contracts::input::platform::IClipboard>().is_none());
        assert!(locator.get_service::<dyn ferroui_window::contracts::platform::ICursorFactory>().is_none());
        assert!(locator.get_service::<dyn ferroui_window::contracts::platform::IPlatformSettings>().is_none());
        assert!(locator.get_service::<dyn ferroui_window::contracts::platform::IPlatformIconLoader>().is_none());

        // Construct two independent standalone EventLoop instances.
        let mut loop_a = EventLoop::headless().expect("first headless event loop");
        let mut loop_b = EventLoop::headless().expect("second headless event loop");

        // Verify ActiveBackend resolves services directly from explicit struct fields,
        // and each instance owns distinct, isolated handles.
        let clip_a = loop_a.active().clipboard().expect("loop A clipboard");
        let clip_b = loop_b.active().clipboard().expect("loop B clipboard");
        assert!(!Rc::ptr_eq(clip_a.raw(), clip_b.raw()), "each EventLoop must own an isolated clipboard");

        assert!(loop_a.active().create_cursor(ferroui_window::StandardCursorType::Arrow).is_some());
        assert!(loop_b.active().create_cursor(ferroui_window::StandardCursorType::Hand).is_some());
        let _ = loop_a.active().theme_variant();
        let _ = loop_b.active().theme_variant();
        let _ = loop_a.active().screens().all();
        let _ = loop_b.active().screens().all();

        let icons_a = loop_a.active().icon_loader().expect("loop A icon_loader");
        let icons_b = loop_b.active().icon_loader().expect("loop B icon_loader");
        assert!(!Rc::ptr_eq(&icons_a, &icons_b), "each EventLoop must own an isolated icon loader");

        // Create and pump windows independently on both instances.
        let win_a = loop_a
            .active()
            .create_window(WindowBuilder::new().with_title("Loop A").with_inner_size(Size::new(320.0, 240.0)))
            .expect("window A");
        let win_b = loop_b
            .active()
            .create_window(WindowBuilder::new().with_title("Loop B").with_inner_size(Size::new(640.0, 480.0)))
            .expect("window B");
        assert_ne!(win_a.id(), win_b.id());

        win_a.request_redraw();
        win_b.request_redraw();
        let events_a = loop_a.pump_events_collect(Some(Duration::ZERO));
        let events_b = loop_b.pump_events_collect(Some(Duration::ZERO));
        assert!(events_a.iter().any(|e| matches!(
            e,
            Event::WindowEvent { window_id, event: WindowEvent::RedrawRequested { .. } } if *window_id == win_a.id()
        )));
        assert!(events_b.iter().any(|e| matches!(
            e,
            Event::WindowEvent { window_id, event: WindowEvent::RedrawRequested { .. } } if *window_id == win_b.id()
        )));

        // Verify ZERO FerroLocator mutations occurred throughout the entire multi-instance lifecycle.
        assert!(locator.get_service::<dyn ferroui_window::contracts::platform::IWindowingPlatform>().is_none());
        assert!(locator.get_service::<dyn ferroui_window::contracts::input::platform::IClipboard>().is_none());
        assert!(locator.get_service::<dyn ferroui_window::contracts::platform::ICursorFactory>().is_none());
        assert!(locator.get_service::<dyn ferroui_window::contracts::platform::IPlatformSettings>().is_none());
        assert!(locator.get_service::<dyn ferroui_window::contracts::platform::IPlatformIconLoader>().is_none());

        win_a.close();
        win_b.close();
        scope.dispose();
    }
}
