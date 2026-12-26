//! Gamepad focus in the open overflow of a `CommandBar` (#1661).
//!
//! A button sits to the left (and right) of a command bar with a secondary command. Gamepad A
//! (`Enter`) on the overflow button opens the overflow and focuses the command; gamepad B
//! (`Escape`) closes it and restores focus to the overflow button with `:focus-visible` set.
//! Both `Left` and `Right` keep focus inside the open overflow for both overlay popups and popup
//! windows.

use ferroui_base::input::raw::{RawKeyEventArgs, RawKeyEventType};
use ferroui_base::input::{
    IInputDevice, IKeyboardDevice, Key, KeyDeviceType, KeyModifiers, NavigationMethod, PhysicalKey, RawInputModifiers,
};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroLocator, FerroObjectImpl, LocatorExtensions, Ref, StyledElement,
};
use ferroui_controls::{
    AppBuilder, Application, ApplicationImpl, Button, CommandBar, CommandBarButton, Control, Dock, DockPanel,
    NewApplication, Window,
};
use ferroui_platform_integration::headless::{FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession};
use ferroui_system::threading::CancellationToken;
use ferroui_themes_simple::SimpleTheme;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

#[repr(C)]
struct ThemedApplication {
    base: Application,
}

ferro_class!(ThemedApplication: Application);
ferro_impl_classes!(ThemedApplication: FerroObjectImpl);

impl NewApplication for ThemedApplication {
    fn new_application() -> Ref<Self> {
        let this = instantiate(Self { base: Application::construct() });
        this.styles().add(SimpleTheme::new().as_style());
        this
    }
}

impl ApplicationImpl for ThemedApplication {}

fn with_overlay_popups() -> AppBuilder {
    AppBuilder::configure::<ThemedApplication>().use_headless(FerroHeadlessPlatformOptions::default())
}

fn with_popup_windows() -> AppBuilder {
    AppBuilder::configure::<ThemedApplication>()
        .use_headless(FerroHeadlessPlatformOptions { overlay_popups: false, ..Default::default() })
}

fn run(overlay_popups: bool, test: impl FnOnce() + Send + 'static) {
    static OVERLAY: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    static WINDOWS: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    let session = if overlay_popups {
        OVERLAY.get_or_init(|| HeadlessUnitTestSession::start_new(with_overlay_popups))
    } else {
        WINDOWS.get_or_init(|| HeadlessUnitTestSession::start_new(with_popup_windows))
    };
    let outcome = catch_unwind(AssertUnwindSafe(|| session.dispatch(test, CancellationToken::none()).wait()));
    if let Err(payload) = outcome {
        let message = payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
            .unwrap_or_default();
        panic!("{message}");
    }
}

fn show(content: &Ref<Control>) -> Ref<Window> {
    let window = Window::new();
    window.set_width(640.0);
    window.set_height(240.0);
    window.set_content(Some(Control::boxed(content.clone())));
    window.show();
    settle();
    window
}

fn settle() {
    Dispatcher::ui_thread().run_jobs(None);
}

fn press_with_device(window: &Window, key: Key, device_type: KeyDeviceType) -> bool {
    let send = |type_| {
        let keyboard = FerroLocator::current().get_required_service::<dyn IKeyboardDevice>();
        let device: Rc<dyn IInputDevice> = keyboard;
        let args = Rc::new(RawKeyEventArgs::new(
            device,
            0,
            window.input_root(),
            type_,
            key,
            RawInputModifiers::NONE,
            PhysicalKey::None,
            None,
            device_type,
        ));
        let platform = window.platform_impl().expect("a platform impl");
        let input = platform.input().expect("an input callback");
        let raw: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = args.clone();
        ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*input, platform.window_id(), &raw);
        settle();
        args.handled()
    };
    let handled = send(RawKeyEventType::KeyDown);
    send(RawKeyEventType::KeyUp);
    handled
}

fn press(window: &Window, key: Key) -> bool {
    press_with_device(window, key, KeyDeviceType::Gamepad)
}

fn focused_name(window: &Window) -> Option<String> {
    window
        .focus_manager()
        .get_focused_element()
        .map(|element| element.name().unwrap_or_else(|| element.get_type().name().to_owned()))
}

struct Page {
    window: Ref<Window>,
    bar: Ref<CommandBar>,
    command: Ref<CommandBarButton>,
    opener: Ref<Button>,
}

fn page_with_the_open_overflow() -> Page {
    let pane = Button::new();
    pane.set_name(Some("Pane".into()));
    pane.set_width(120.0);
    DockPanel::set_dock(&pane, Dock::Left);

    let right_pane = Button::new();
    right_pane.set_name(Some("RightPane".into()));
    right_pane.set_width(120.0);
    DockPanel::set_dock(&right_pane, Dock::Right);

    let command = CommandBarButton::new();
    command.set_name(Some("OverflowCommand".into()));
    command.set_label(Some("Action"));
    let bar = CommandBar::new();
    bar.secondary_commands().add(command.as_command_bar_element());

    let page = DockPanel::new();
    page.children().add(pane.clone());
    page.children().add(right_pane.clone());
    page.children().add(bar.clone());
    let window = show(&page.upcast());

    let opener = bar
        .get_visual_descendants()
        .filter_map(|visual| visual.cast::<Button>())
        .find(|button| button.name().as_deref() == Some("PART_OverflowButton"))
        .expect("the overflow button of the template");
    assert!(opener.focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
    press(&window, Key::Enter);
    assert!(bar.is_open(), "A opens the overflow");
    assert!(command.is_focused(), "focus after A: {:?}", focused_name(&window));
    Page { window, bar, command, opener }
}

fn focus_visible(element: &StyledElement) -> bool {
    element.classes().contains(":focus-visible")
}

#[test]
fn gamepad_left_keeps_focus_inside_the_open_overflow_with_overlay_popups() {
    run(true, || {
        let page = page_with_the_open_overflow();

        press(&page.window, Key::Left);

        assert!(
            page.command.is_focused(),
            "gamepad Left in the open overflow: expected focus on OverflowCommand, actual focus on {:?}",
            focused_name(&page.window)
        );
    });
}

#[test]
fn gamepad_right_keeps_focus_inside_the_open_overflow_with_overlay_popups() {
    run(true, || {
        let page = page_with_the_open_overflow();

        press(&page.window, Key::Right);

        assert!(
            page.command.is_focused(),
            "gamepad Right in the open overflow: expected focus on OverflowCommand, actual focus on {:?}",
            focused_name(&page.window)
        );
    });
}

#[test]
fn gamepad_back_after_left_closes_the_overflow_and_focuses_its_button_with_overlay_popups() {
    run(true, || {
        let page = page_with_the_open_overflow();
        press(&page.window, Key::Left);
        let after_left = focused_name(&page.window);

        press(&page.window, Key::Escape);

        assert!(
            !page.bar.is_open() && page.opener.is_focused(),
            "gamepad B after Left (focus after Left: {after_left:?}): expected the overflow closed and focus on \
             PART_OverflowButton, actual overflow open: {}, focus on {:?}",
            page.bar.is_open(),
            focused_name(&page.window)
        );
        assert!(focus_visible(&page.opener), "PART_OverflowButton should have :focus-visible after B");
    });
}

#[test]
fn gamepad_back_shows_the_focus_visual_of_the_overflow_button() {
    run(true, || {
        let page = page_with_the_open_overflow();

        press(&page.window, Key::Escape);

        assert!(!page.bar.is_open(), "B closes the overflow");
        assert!(page.opener.is_focused(), "focus after B: {:?}", focused_name(&page.window));
        assert!(
            focus_visible(&page.opener),
            "gamepad B: expected focus on PART_OverflowButton with :focus-visible, actual focus on it without \
             :focus-visible"
        );
    });
}

#[test]
fn gamepad_left_and_back_keep_focus_in_the_command_bar_with_popup_windows() {
    run(false, || {
        let page = page_with_the_open_overflow();

        press(&page.window, Key::Left);
        assert!(page.command.is_focused(), "focus after Left: {:?}", focused_name(&page.window));

        press(&page.window, Key::Right);
        assert!(page.command.is_focused(), "focus after Right: {:?}", focused_name(&page.window));

        press(&page.window, Key::Escape);
        assert!(!page.bar.is_open(), "B closes the overflow");
        assert!(page.opener.is_focused(), "focus after B: {:?}", focused_name(&page.window));
        assert!(
            focus_visible(&page.opener),
            "gamepad B with popup windows: expected :focus-visible on PART_OverflowButton"
        );
    });
}
