//! Cross-platform standalone OS windowing facade for FerroUI.
//!
//! `ferroui-window` provides a `winit 0.30` / `SDL3`-class standalone windowing API
//! over FerroUI's decoupled platform backends (`wayland`, `x11`, `linuxframebuffer`,
//! `macos`, `win32`, `ios`, `android`, `browser`, `headless`, `vnc`) with unified
//! `raw-window-handle` 0.6 support and **zero** dependency on `ferroui-base`,
//! `ferroui-controls`, `ferroui-dialogs`, or any rendering backend.
//!
//! # Key Features
//! - Push-based [`EventLoop::run_app`] (`winit 0.30` model) and poll-based
//!   [`EventLoop::pump_events`] / [`EventLoop::pump_events_collect`] (`SDL3` model).
//! - Thread-safe [`EventLoopProxy`] (`Send + Sync + Clone`) for cross-thread wakeups
//!   and custom user events.
//! - [`WindowBuilder`] and [`Window`] implementing `raw-window-handle` 0.6
//!   ([`HasWindowHandle`] & [`HasDisplayHandle`]).
//! - Strongly-typed [`WindowEvent`] enum covering resize, move, scale factor, focus,
//!   close, redraw, keyboard, text, pointer, wheel, touch, gestures, drag-and-drop,
//!   theme, occlusion, and IME.
//! - Built-in OS extras: [`Screens`], [`Clipboard`], [`DragAndDrop`], [`FileDialog`],
//!   [`TrayIcon`], [`NativeMenu`], [`Cursor`], [`SystemBackdrop`], [`SafeAreaInsets`],
//!   [`Haptics`], and [`IAccessibilityNode`] root hooks.

pub mod backend;
pub mod error;
pub mod event;
pub mod event_loop;
pub mod extras;
pub mod popup;
pub mod raw_handles;
pub mod window;

pub use backend::{BackendKind, EventLoopOptions};
pub use error::{Result, WindowError};
pub use event::{
    translate_raw_input, ControlFlow, DragDropEvent, DragDropEventKind, ElementState, Event, ImeEvent, KeyboardEvent,
    MouseButton, PinchGestureEvent, PointerButtonEvent, PointerMovedEvent, PointerWheelEvent, PumpStatus,
    TextInputEvent, TouchEvent, TouchPhase, WindowEvent,
};
pub use event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy, WindowAppHandler};
pub use extras::{
    AcrylicKind, BackdropMicaKind, BackdropSupport, Clipboard, Cursor, DragAndDrop, FileDialog, Haptics, NativeHandle,
    NativeMenu, NativeMenuItem, SafeAreaInsets, Screens, SystemBackdrop, TrayIcon,
};
pub use popup::{Popup, PopupBuilder};
pub use raw_handles::{RawDisplayKind, RawHandlesInfo, RawWindowKind};
pub use window::{IntoWindowDecorations, Window, WindowBuilder};

// Layer 0–2 contracts & standard handle traits re-exported for ergonomic standalone use.
pub use ferroui_accessibility_contracts::{self as accessibility, IAccessibilityNode};
pub use ferroui_geometry::{self as geometry, PixelPoint, PixelRect, PixelSize, Point, Rect, Size, Thickness, Vector};
pub use ferroui_graphics_contracts as graphics;
pub use ferroui_platform_core as core;
pub use ferroui_windowing_contracts as contracts;
pub use ferroui_windowing_contracts::input::text_input::{ITextInputMethodImpl, TextInputOptionsData};
pub use ferroui_windowing_contracts::input::{
    DragDropEffects, InputDeviceId, InputDeviceKind, Key, KeyDeviceType, KeyGesture, KeyModifiers, PhysicalKey,
    PlatformRawInputEvent, RawInputModifiers, StandardCursorType, WindowDragTrigger, WindowId,
};
pub use ferroui_windowing_contracts::menu::MenuItemToggleType;
pub use ferroui_windowing_contracts::platform::{
    FeedbackAction, FeedbackType, INativePlatformHandleSurface, IPlatformHandle, IPlatformIconLoader, IPopupImpl,
    IScreenImpl, ITopLevelImpl, IWindowBaseImpl, IWindowIconImpl, IWindowImpl, IWindowingPlatform, PlatformHandle,
    PlatformRawHandle, PlatformThemeVariant, Screen, WindowCloseReason, WindowDecorations, WindowEdge,
    WindowResizeReason, WindowState, WindowTransparencyLevel,
};
pub use ferroui_windowing_contracts::popup_positioning::{
    IPopupPositioner, PopupAnchor, PopupGravity, PopupPositionerConstraintAdjustment, PopupPositionerParameters,
};
pub use ferroui_windowing_contracts::storage::{
    FilePickerFileType, FilePickerOpenOptions, FilePickerSaveOptions, FolderPickerOpenOptions, WellKnownFolder,
};
pub use raw_window_handle::{
    self, DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
    WindowHandle,
};

// Feature-gated platform backend crate re-exports for escape-hatch access.
#[cfg(all(feature = "x11", target_os = "linux"))]
pub use ferroui_x11 as x11;
#[cfg(all(feature = "wayland", target_os = "linux"))]
pub use ferroui_wayland as wayland;
#[cfg(all(feature = "linuxframebuffer", target_os = "linux"))]
pub use ferroui_linuxframebuffer as linuxframebuffer;
#[cfg(all(feature = "macos", target_os = "macos"))]
pub use ferroui_native as macos;
#[cfg(all(feature = "win32", windows))]
pub use ferroui_win32 as win32;
#[cfg(all(feature = "ios", target_os = "ios"))]
pub use ferroui_ios as ios;
#[cfg(all(feature = "android", target_os = "android"))]
pub use ferroui_android as android;
#[cfg(all(feature = "browser", target_arch = "wasm32"))]
pub use ferroui_browser as browser;
#[cfg(feature = "headless")]
pub use ferroui_headless as headless;
#[cfg(feature = "vnc")]
pub use ferroui_headless_vnc as vnc;

#[cfg(all(test, feature = "headless"))]
mod tests {
    use super::*;
    use ferroui_accessibility_contracts::{AccessibilityRole, IAccessibilityNode};
    use ferroui_windowing_contracts::input::{
        DataTransfer, PlatformRawDragEvent, PlatformRawGestureEvent, PlatformRawInputEventKind, PlatformRawKeyEvent,
        PlatformRawPointerEvent, PlatformRawTextEvent, PlatformRawTouchEvent, PlatformRawWheelEvent, RawDragEventType,
        RawKeyEventType, RawPointerEventType, RawPointerPoint,
    };
    use std::any::Any;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    struct DummyA11yNode;
    impl IAccessibilityNode for DummyA11yNode {
        fn node_id(&self) -> ferroui_accessibility_contracts::AccessibilityNodeId {
            ferroui_accessibility_contracts::AccessibilityNodeId(1)
        }
        fn role(&self) -> AccessibilityRole {
            AccessibilityRole::Window
        }
        fn name(&self) -> Option<String> {
            Some("Standalone Window".to_string())
        }
        fn parent(&self) -> Option<Rc<dyn IAccessibilityNode>> {
            None
        }
        fn children(&self) -> Vec<Rc<dyn IAccessibilityNode>> {
            Vec::new()
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    static UI_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct UiTestGuard(std::sync::MutexGuard<'static, ()>);
    impl UiTestGuard {
        fn lock() -> Self {
            let guard = UI_TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            ferroui_platform_core::threading::Dispatcher::reset_for_unit_tests();
            Self(guard)
        }
    }
    impl Drop for UiTestGuard {
        fn drop(&mut self) {
            ferroui_platform_core::threading::Dispatcher::reset_for_unit_tests();
            let _ = &self.0;
        }
    }

    #[test]
    fn headless_event_loop_run_app_and_proxy_wakeup() {
        let _guard = UiTestGuard::lock();
        #[derive(Debug, PartialEq, Eq)]
        enum Msg {
            Ping(u32),
            Quit,
        }

        let event_loop: EventLoop<Msg> = EventLoop::with_backend(BackendKind::Headless).expect("headless event loop");
        assert_eq!(event_loop.backend_kind(), BackendKind::Headless);

        let proxy = event_loop.create_proxy();
        let proxy_clone: EventLoopProxy<Msg> = proxy.clone();
        // Assert Send + Sync + Clone at compile time.
        fn assert_send_sync_clone<T: Send + Sync + Clone>(_: &T) {}
        assert_send_sync_clone(&proxy_clone);

        let (redraw_tx, redraw_rx) = std::sync::mpsc::channel::<()>();
        let handle = std::thread::spawn(move || {
            redraw_rx.recv().expect("redraw signal");
            proxy_clone.send_event(Msg::Ping(42)).expect("send ping");
            proxy_clone.send_event(Msg::Quit).expect("send quit");
        });

        struct App {
            window: Option<Window>,
            resumed: bool,
            exited: bool,
            received: Vec<Msg>,
            redraws: usize,
            redraw_tx: Option<std::sync::mpsc::Sender<()>>,
        }

        impl WindowAppHandler<Msg> for App {
            fn resumed(&mut self, el: &ActiveEventLoop<Msg>) {
                self.resumed = true;
                let win = el
                    .create_window(
                        WindowBuilder::new()
                            .with_title("Headless Test")
                            .with_inner_size(Size::new(640.0, 480.0))
                            .with_accessibility_root(|| Some(Rc::new(DummyA11yNode))),
                    )
                    .expect("create headless window");
                assert_eq!(win.title().as_deref(), Some("Headless Test"));
                assert_eq!(win.inner_size(), Size::new(640.0, 480.0));
                assert!(win.accessibility_root().is_some());
                // Headless has no native OS window surface, so raw-window-handle reports Unavailable.
                assert!(matches!(win.window_handle(), Err(HandleError::Unavailable)));
                assert!(matches!(win.display_handle(), Err(HandleError::Unavailable)));
                win.request_redraw();
                self.window = Some(win);
            }

            fn window_event(&mut self, _el: &ActiveEventLoop<Msg>, _id: WindowId, event: WindowEvent) {
                if matches!(event, WindowEvent::RedrawRequested { .. }) {
                    self.redraws += 1;
                    if let Some(tx) = self.redraw_tx.take() {
                        let _ = tx.send(());
                    }
                }
            }

            fn user_event(&mut self, el: &ActiveEventLoop<Msg>, event: Msg) {
                if event == Msg::Quit {
                    self.received.push(event);
                    el.exit();
                } else {
                    self.received.push(event);
                }
            }

            fn exiting(&mut self, _el: &ActiveEventLoop<Msg>) {
                self.exited = true;
            }
        }

        let mut app = App {
            window: None,
            resumed: false,
            exited: false,
            received: Vec::new(),
            redraws: 0,
            redraw_tx: Some(redraw_tx),
        };
        event_loop.run_app(&mut app).expect("run_app");
        handle.join().expect("thread join");

        assert!(app.resumed);
        assert!(app.exited);
        assert_eq!(app.redraws, 1);
        assert_eq!(app.received, vec![Msg::Ping(42), Msg::Quit]);
    }

    #[test]
    fn pump_events_and_os_extras_work_standalone() {
        let _guard = UiTestGuard::lock();
        let mut event_loop: EventLoop<String> =
            EventLoop::with_backend(BackendKind::Headless).expect("headless event loop");
        let proxy = event_loop.create_proxy();

        let window = event_loop
            .active()
            .create_window(WindowBuilder::new().with_title("Pump Window").with_inner_size(Size::new(320.0, 240.0)))
            .expect("window");

        // Verify OS extras accessors work without panicking on headless.
        let _screens = event_loop.active().screens();
        let _clipboard = window.clipboard();
        let _cursor = event_loop.active().create_cursor(StandardCursorType::Arrow);
        let _theme = event_loop.active().theme_variant();
        let clicked = Arc::new(AtomicUsize::new(0));
        let clicked_cb = clicked.clone();
        let menu = NativeMenu::new();
        menu.add_item(&NativeMenuItem::new("Open").on_click(move || {
            clicked_cb.fetch_add(1, Ordering::Relaxed);
        }));
        menu.add_separator();
        assert_eq!(menu.as_model().items().len(), 2);
        menu.as_model().items()[0].raise_clicked();
        assert_eq!(clicked.load(Ordering::Relaxed), 1);

        let backdrop = SystemBackdrop::mica(BackdropMicaKind::Base);
        let _support = window.set_system_backdrop(Some(&backdrop));

        proxy.send_event("hello-pump".to_string()).expect("send user event");
        window.resize(Size::new(500.0, 300.0));
        window.push_ime_event(ImeEvent::Preedit { text: "nihon".to_string(), cursor: Some((0, 5)) });
        window.request_redraw();

        let events = event_loop.pump_events_collect(Some(Duration::ZERO));
        assert!(events.iter().any(|e| matches!(e, Event::Resumed)));
        assert!(events.iter().any(|e| matches!(e, Event::UserEvent(s) if s == "hello-pump")));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { event: WindowEvent::Resized { size, .. }, .. } if *size == Size::new(500.0, 300.0)
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { event: WindowEvent::Ime(ImeEvent::Preedit { text, .. }), .. } if text == "nihon"
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::WindowEvent { event: WindowEvent::RedrawRequested { .. }, .. }
        )));

        event_loop.active().exit();
        let exit_events = event_loop.pump_events_collect(Some(Duration::ZERO));
        assert!(exit_events.iter().any(|e| matches!(e, Event::Exiting)));
    }

    #[test]
    fn raw_window_handle_06_bridges_all_native_descriptors() {
        for (descriptor, expect_display) in [
            ("XID", false),
            ("HWND", true),
            ("wl_surface", false),
            ("NSView", true),
            ("UIView", true),
            ("ANativeWindow", true),
            ("Canvas", true),
        ] {
            let handle = PlatformHandle::new(0x1234, Some(descriptor));
            let raw = PlatformRawHandle(&handle);
            assert!(raw.window_handle().is_ok(), "window_handle failed for {descriptor}");
            if expect_display {
                assert!(raw.display_handle().is_ok(), "display_handle failed for {descriptor}");
            }
        }
    }

    #[test]
    fn raw_input_translation_covers_all_input_kinds() {
        let wid = WindowId(1);
        let dev = InputDeviceId::PRIMARY;

        let key_ev = PlatformRawInputEvent::new(
            wid,
            dev,
            InputDeviceKind::Keyboard,
            10,
            PlatformRawInputEventKind::Key(PlatformRawKeyEvent {
                event_type: RawKeyEventType::KeyDown,
                key: Key::A,
                modifiers: RawInputModifiers::CONTROL,
                physical_key: PhysicalKey::A,
                key_device_type: KeyDeviceType::Keyboard,
                key_symbol: Some("a".to_string()),
                key_text: Some("a".to_string()),
                alternate_key_text: None,
                consumed_modifiers: None,
                platform_key_info: None,
                platform_event_cookie: None,
                platform_cookie_data: None,
            }),
        );
        assert!(matches!(
            translate_raw_input(&key_ev),
            Some(WindowEvent::KeyboardInput(KeyboardEvent { state: ElementState::Pressed, key: Key::A, .. }))
        ));

        let text_ev = PlatformRawInputEvent::new(
            wid,
            dev,
            InputDeviceKind::Keyboard,
            11,
            PlatformRawInputEventKind::Text(PlatformRawTextEvent::new("hi".to_string())),
        );
        assert!(matches!(
            translate_raw_input(&text_ev),
            Some(WindowEvent::TextInput(TextInputEvent { text, .. })) if text == "hi"
        ));

        let move_ev = PlatformRawInputEvent::new(
            wid,
            dev,
            InputDeviceKind::Mouse,
            12,
            PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent::new(
                RawPointerEventType::Move,
                RawPointerPoint::at(Point::new(10.0, 20.0)),
                RawInputModifiers::NONE,
            )),
        );
        assert!(matches!(
            translate_raw_input(&move_ev),
            Some(WindowEvent::PointerMoved(PointerMovedEvent { position, left_window: false, .. }))
                if position == Point::new(10.0, 20.0)
        ));

        let btn_ev = PlatformRawInputEvent::new(
            wid,
            dev,
            InputDeviceKind::Mouse,
            13,
            PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent::new(
                RawPointerEventType::LeftButtonDown,
                RawPointerPoint::at(Point::new(10.0, 20.0)),
                RawInputModifiers::NONE,
            )),
        );
        assert!(matches!(
            translate_raw_input(&btn_ev),
            Some(WindowEvent::PointerButton(PointerButtonEvent {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            }))
        ));

        let wheel_ev = PlatformRawInputEvent::new(
            wid,
            dev,
            InputDeviceKind::Mouse,
            14,
            PlatformRawInputEventKind::Wheel(PlatformRawWheelEvent::new(
                RawPointerPoint::at(Point::new(5.0, 5.0)),
                Vector::new(0.0, 1.0),
                RawInputModifiers::NONE,
            )),
        );
        assert!(matches!(
            translate_raw_input(&wheel_ev),
            Some(WindowEvent::PointerWheel(PointerWheelEvent { delta, .. })) if delta == Vector::new(0.0, 1.0)
        ));

        let touch_ev = PlatformRawInputEvent::new(
            wid,
            dev,
            InputDeviceKind::Touch,
            15,
            PlatformRawInputEventKind::Touch(PlatformRawTouchEvent::new(
                RawPointerEventType::TouchBegin,
                RawPointerPoint::at(Point::new(30.0, 40.0)),
                7,
                RawInputModifiers::NONE,
            )),
        );
        assert!(matches!(
            translate_raw_input(&touch_ev),
            Some(WindowEvent::Touch(TouchEvent { phase: TouchPhase::Started, pointer_id: 7, .. }))
        ));

        let gesture_ev = PlatformRawInputEvent::new(
            wid,
            dev,
            InputDeviceKind::Touch,
            16,
            PlatformRawInputEventKind::Gesture(PlatformRawGestureEvent {
                event_type: RawPointerEventType::Magnify,
                position: Point::new(50.0, 50.0),
                delta: Vector::new(0.25, 0.0),
                input_modifiers: RawInputModifiers::NONE,
            }),
        );
        assert!(matches!(
            translate_raw_input(&gesture_ev),
            Some(WindowEvent::PinchGesture(PinchGestureEvent { delta, .. })) if delta == Vector::new(0.25, 0.0)
        ));

        let drag_ev = PlatformRawInputEvent::new(
            wid,
            dev,
            InputDeviceKind::DragDrop,
            17,
            PlatformRawInputEventKind::Drag(PlatformRawDragEvent {
                event_type: RawDragEventType::Drop,
                location: std::cell::Cell::new(Point::new(12.0, 34.0)),
                data_transfer: DataTransfer::new(),
                effects: std::cell::Cell::new(DragDropEffects::COPY),
                input_modifiers: RawInputModifiers::NONE,
            }),
        );
        assert!(matches!(
            translate_raw_input(&drag_ev),
            Some(WindowEvent::DragDrop(DragDropEvent { kind: DragDropEventKind::Dropped, .. }))
        ));
    }
}
