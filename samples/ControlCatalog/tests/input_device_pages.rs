//! Tests of the input device showcase and live diagnostic pages in the `Interaction` section:
//! `Gamepad`, `Keyboard & IME`, `Mouse`, `Pen & Stylus`, and `Touch & Multi-Touch`.

use super::support::*;
use crate::view_models::MainWindowViewModel;
use crate::{register_types, App};
use ferroui_base::input::raw::{
    RawKeyEventArgs, RawKeyEventType, RawMouseWheelEventArgs, RawPointerEventArgs, RawPointerEventType,
    RawTextInputEventArgs,
};
use ferroui_base::input::{
    IInputDevice, IKeyboardDevice, IKeyboardNavigationHandler, InputManager, Key, KeyDeviceType, KeyModifiers,
    KeyboardDevice, KeyboardNavigationHandler, MouseDevice, NavigationMethod, PhysicalKey, Pointer, PointerType,
    RawInputModifiers,
};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::rendering::testing::ManualRenderLoop;
use ferroui_base::styling::IThemeVariantHost;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{FerroLocator, LocatorExtensions, Point, Ref, Vector, Visual};
use ferroui_controls::media::{FocusVisualKind, RevealFocus};
use ferroui_controls::presentation_source::IRendererFactory;
use ferroui_controls::testing::{
    CompositorTestServices, MockWindowingPlatform, UnitTestApplication, UnitTestApplicationScope,
};
use ferroui_controls::{
    Application, Button, CheckBox, ComboBox, CommandBar, ContentPage, Control, ScrollViewer, TextBlock, TextBox, Window,
};
use std::rc::Rc;
use std::sync::Arc;

struct TestHost {
    window: Ref<Window>,
    render_loop: Arc<ManualRenderLoop>,
    _compositor: Rc<Compositor>,
    _app: UnitTestApplicationScope,
}

impl TestHost {
    fn start(page: Ref<ContentPage>) -> Self {
        register_types();
        let keyboard = KeyboardDevice::new();
        let clock = Rc::new(TestGlobalClock::default());
        let mut services = catalog_services_with_clock(clock)
            .with_input_manager(Rc::new(InputManager::new()))
            .with_keyboard_device({
                let keyboard = keyboard.clone();
                move || Some(keyboard.clone() as Rc<dyn IKeyboardDevice>)
            })
            .with_keyboard_navigation(|| Some(KeyboardNavigationHandler::new() as Rc<dyn IKeyboardNavigationHandler>));
        services.theme = None;
        let app = UnitTestApplication::start_with(services, || App::new().upcast());
        FerroLocator::current_mutable()
            .bind::<dyn IThemeVariantHost>()
            .to_constant(Application::current().expect("the application").as_theme_variant_host());
        FerroLocator::current_mutable().bind::<dyn IRendererFactory>().to_func(|| None);

        let render_loop = ManualRenderLoop::new();
        let compositor = CompositorTestServices::create_dummy_compositor(Some(render_loop.clone()));
        let window_impl = MockWindowingPlatform::create_window_mock_with_size(1100.0, 900.0);
        window_impl.setup_compositor(Some(compositor.clone()));
        {
            let weak_parent = Rc::downgrade(&window_impl);
            let compositor = compositor.clone();
            window_impl.setup_create_popup(move |_| {
                let parent: Rc<dyn ferroui_controls::platform::ITopLevelImpl> = weak_parent.upgrade()?;
                let popup = ferroui_controls::testing::MockWindowImpl::popup(parent);
                popup.setup_compositor(Some(compositor.clone()));
                Some(popup as Rc<dyn ferroui_controls::platform::IPopupImpl>)
            });
        }

        let window = Window::with_impl(window_impl);
        window.set_width(1100.0);
        window.set_height(900.0);
        window.set_content(Some(Control::boxed(page)));
        window.show();

        let host = Self { window, render_loop, _compositor: compositor, _app: app };
        host.settle();
        host
    }

    fn settle(&self) {
        for _ in 0..3 {
            Dispatcher::ui_thread().run_jobs(None);
            self.render_loop.tick();
            Dispatcher::ui_thread().run_jobs(None);
        }
    }

    fn close(self) {
        self.window.close();
        self.settle();
    }
}

fn find_by_name<T: ferroui_base::ObjectType>(root: &Visual, name: &str) -> Ref<T> {
    root.get_visual_descendants()
        .filter_map(|v| {
            let styled = v.clone().cast::<ferroui_base::StyledElement>()?;
            if styled.name().as_deref() == Some(name) {
                v.cast::<T>()
            } else {
                None
            }
        })
        .next()
        .unwrap_or_else(|| panic!("expected control named {name}"))
}

fn focused_name(window: &Window) -> Option<String> {
    window
        .focus_manager()
        .get_focused_element()
        .map(|el| el.name().unwrap_or_else(|| el.get_type().name().to_owned()))
}

fn send_key(host: &TestHost, key: Key, physical: PhysicalKey, device_type: KeyDeviceType) {
    let keyboard = FerroLocator::current().get_required_service::<dyn IKeyboardDevice>();
    let device: Rc<dyn IInputDevice> = keyboard;
    let input = host.window.platform_impl().and_then(|p| p.input()).expect("window input callback");
    let root = host.window.input_root();
    let down: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(RawKeyEventArgs::new(
        device.clone(),
        1,
        root.clone(),
        RawKeyEventType::KeyDown,
        key,
        RawInputModifiers::NONE,
        physical,
        None,
        device_type,
    ));
    ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*input, Default::default(), &down);
    let up: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(RawKeyEventArgs::new(
        device,
        2,
        root,
        RawKeyEventType::KeyUp,
        key,
        RawInputModifiers::NONE,
        physical,
        None,
        device_type,
    ));
    ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*input, Default::default(), &up);
    host.settle();
}

#[test]
fn interaction_section_lists_all_input_device_pages() {
    let _app = start_catalog_application();
    let vm = MainWindowViewModel::new();
    let sections = vm.home_sections();
    let interaction = sections
        .iter()
        .find(|s| s.title() == "Interaction")
        .expect("Interaction section");
    let headers: Vec<String> = interaction
        .items()
        .expect("Interaction items")
        .iter()
        .map(|p| p.header())
        .collect();
    for expected in ["Gamepad", "Keyboard & IME", "Mouse", "Pen & Stylus", "Touch & Multi-Touch"] {
        assert!(headers.iter().any(|h| h == expected), "missing {expected} in {headers:?}");
    }
}

#[test]
fn gamepad_page_virtual_pad_xy_focus_overrides_reveal_and_scroll_navigation_work() {
    let host = TestHost::start(crate::pages::gamepad_page::page());
    let window = &host.window;

    // 1. Focus Start Target via virtual button, then use Virtual D-Pad Right -> explicit override to XYTargetFar.
    let focus_start = find_by_name::<Button>(window, "SimFocusStart");
    focus_start.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    host.settle();
    assert_eq!(Some("XYTargetStart".to_owned()), focused_name(window));

    let sim_right = find_by_name::<Button>(window, "SimDpadRight");
    sim_right.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    host.settle();
    assert_eq!(Some("XYTargetFar".to_owned()), focused_name(window));

    // Verify live diagnostics reflect Gamepad Right event and updated focus.
    let last_key = find_by_name::<TextBlock>(window, "GamepadDiagLastKey");
    let device_type = find_by_name::<TextBlock>(window, "GamepadDiagDeviceType");
    let focused_lbl = find_by_name::<TextBlock>(window, "GamepadDiagFocused");
    assert_eq!(Some("Right"), last_key.text().as_deref());
    assert_eq!(Some("Gamepad"), device_type.text().as_deref());
    assert!(focused_lbl.text().as_deref().unwrap_or("").contains("XYTargetFar"));

    // 2. Switch simulator to Remote and press Left -> override back to XYTargetStart.
    let picker = find_by_name::<ComboBox>(window, "GamepadSimDevicePicker");
    picker.set_selected_index(1);
    host.settle();
    let sim_left = find_by_name::<Button>(window, "SimDpadLeft");
    sim_left.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    host.settle();
    assert_eq!(Some("XYTargetStart".to_owned()), focused_name(window));
    assert_eq!(Some("Remote"), device_type.text().as_deref());

    // 3. Toggle RevealFocus on and confirm it restores when window closes.
    let vis_picker = find_by_name::<ComboBox>(window, "FocusVisualKindPicker");
    vis_picker.set_selected_index(1);
    host.settle();
    assert_eq!(FocusVisualKind::Reveal, RevealFocus::focus_visual_kind());

    // 4. Test CommandBar overflow trap (#1661): open overflow with Gamepad Enter, Left stays inside, Escape closes.
    let bar = find_by_name::<CommandBar>(window, "GamepadCommandBar");
    let opener = bar
        .get_visual_descendants()
        .filter_map(|v| v.cast::<Button>())
        .find(|b| b.name().as_deref() == Some("PART_OverflowButton"))
        .expect("CommandBar PART_OverflowButton");
    assert!(opener.focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
    host.settle();
    send_key(&host, Key::Enter, PhysicalKey::Enter, KeyDeviceType::Gamepad);
    assert!(bar.is_open(), "Gamepad Enter should open CommandBar overflow");
    send_key(&host, Key::Left, PhysicalKey::ArrowLeft, KeyDeviceType::Gamepad);
    assert_ne!(Some("OverflowLeftPane".to_owned()), focused_name(window));
    send_key(&host, Key::Escape, PhysicalKey::Escape, KeyDeviceType::Gamepad);
    assert!(!bar.is_open(), "Gamepad Escape should close CommandBar overflow");
    assert_eq!(Some("PART_OverflowButton".to_owned()), focused_name(window));

    // 5. ScrollViewer scroller-first navigation (#1660) stays in scroller.
    let scroller = find_by_name::<ScrollViewer>(window, "GamepadVerticalScroller");
    scroller.set_offset(Vector::new(0.0, 120.0));
    host.settle();
    let row4 = find_by_name::<Button>(window, "ScrollRow4");
    assert!(row4.focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
    host.settle();
    send_key(&host, Key::Up, PhysicalKey::ArrowUp, KeyDeviceType::Gamepad);
    assert_eq!(Some("ScrollRow3".to_owned()), focused_name(window));

    host.close();
    assert_eq!(FocusVisualKind::HighVisibility, RevealFocus::focus_visual_kind());
}

#[test]
fn keyboard_input_page_tracks_keys_text_and_ime_options() {
    let host = TestHost::start(crate::pages::keyboard_input_page::page());
    let window = &host.window;

    let email = find_by_name::<TextBox>(window, "ImeFieldEmail");
    assert!(email.focus());
    host.settle();

    let ime_lbl = find_by_name::<TextBlock>(window, "KeyboardDiagImeOptions");
    let ime_text = ime_lbl.text().unwrap_or_default();
    assert!(ime_text.contains("Email"), "expected Email content type in {ime_text}");
    assert!(ime_text.contains("Send"), "expected Send return key type in {ime_text}");

    send_key(&host, Key::MediaPlayPause, PhysicalKey::MediaPlayPause, KeyDeviceType::Remote);
    assert_eq!(Some("MediaPlayPause"), find_by_name::<TextBlock>(window, "KeyboardDiagVirtualKey").text().as_deref());
    assert_eq!(Some("Remote"), find_by_name::<TextBlock>(window, "KeyboardDiagDeviceType").text().as_deref());

    let keyboard = FerroLocator::current().get_required_service::<dyn IKeyboardDevice>();
    let input = window.platform_impl().and_then(|p| p.input()).expect("window input callback");
    let text_args: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> =
        Rc::new(RawTextInputEventArgs::new(keyboard, 10, window.input_root(), "hello"));
    ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*input, Default::default(), &text_args);
    host.settle();
    assert_eq!(Some("\"hello\""), find_by_name::<TextBlock>(window, "KeyboardDiagTextInput").text().as_deref());

    host.close();
}

#[test]
fn mouse_input_page_tracks_buttons_and_wheel_deltas() {
    let host = TestHost::start(crate::pages::mouse_input_page::page());
    let window = &host.window;

    let arena = find_by_name::<ferroui_controls::Border>(window, "MouseTestArena");
    let to_window = arena.transform_to_visual(window).expect("arena transform");
    let center = Point::new(arena.bounds().width * 0.5, arena.bounds().height * 0.5).transform(to_window);

    let mouse: Rc<dyn IInputDevice> = MouseDevice::with_pointer(Pointer::new(0, PointerType::Mouse, true));
    let input = window.platform_impl().and_then(|p| p.input()).expect("window input callback");
    let root = window.input_root();

    let down: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(RawPointerEventArgs::new(
        mouse.clone(),
        1,
        root.clone(),
        RawPointerEventType::LeftButtonDown,
        center,
        RawInputModifiers::LEFT_MOUSE_BUTTON,
    ));
    ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*input, Default::default(), &down);
    let up: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(RawPointerEventArgs::new(
        mouse.clone(),
        2,
        root.clone(),
        RawPointerEventType::LeftButtonUp,
        center,
        RawInputModifiers::NONE,
    ));
    ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*input, Default::default(), &up);
    let wheel: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(RawMouseWheelEventArgs::new(
        mouse,
        3,
        root,
        center,
        Vector::new(1.5, -2.0),
        RawInputModifiers::NONE,
    ));
    ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*input, Default::default(), &wheel);
    host.settle();

    assert_eq!(Some("1"), find_by_name::<TextBlock>(window, "MouseDiagClickCount").text().as_deref());
    assert_eq!(Some("1.50, -2.00"), find_by_name::<TextBlock>(window, "MouseDiagWheel").text().as_deref());

    host.close();
}

#[test]
fn pen_input_page_simulator_drives_pen_device_diagnostics() {
    let host = TestHost::start(crate::pages::pen_input_page::page());
    let window = &host.window;

    let eraser = find_by_name::<CheckBox>(window, "PenSimEraserCheck");
    eraser.set_is_checked(Some(true));
    let sim = find_by_name::<Button>(window, "PenSimulateStrokeBtn");
    sim.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    host.settle();

    assert_eq!(Some("Pen"), find_by_name::<TextBlock>(window, "PenDiagPointerType").text().as_deref());
    let tilt = find_by_name::<TextBlock>(window, "PenDiagTilt").text().unwrap_or_default();
    assert!(tilt.contains("25.0°"), "expected tilt X 25.0° in {tilt}");
    let twist = find_by_name::<TextBlock>(window, "PenDiagTwist").text().unwrap_or_default();
    assert!(twist.contains("45.0°"), "expected twist 45.0° in {twist}");

    host.close();
}

#[test]
fn touch_input_page_simulator_tracks_simultaneous_multi_touch_contacts() {
    let host = TestHost::start(crate::pages::touch_input_page::page());
    let window = &host.window;

    let sim3 = find_by_name::<Button>(window, "TouchSimThreeFingerBtn");
    sim3.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    host.settle();

    assert_eq!(Some("3"), find_by_name::<TextBlock>(window, "TouchDiagPeakContacts").text().as_deref());
    assert_eq!(Some("0"), find_by_name::<TextBlock>(window, "TouchDiagActiveContacts").text().as_deref());

    host.close();
}
