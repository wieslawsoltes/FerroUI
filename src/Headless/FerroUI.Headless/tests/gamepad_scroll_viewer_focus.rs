//! Gamepad directional focus in a scrolled `ScrollViewer` (#1660).
//!
//! Along the scroll axis, gamepad and remote navigation keeps focus inside the active scroller
//! while it still has focusable candidates in that direction (scrolling clipped candidates into
//! view), and leaves the scroller once no in-scroller candidate exists in that direction.

use ferroui_base::input::raw::{RawKeyEventArgs, RawKeyEventType};
use ferroui_base::input::{
    IInputDevice, IKeyboardDevice, Key, KeyDeviceType, KeyModifiers, NavigationMethod, PhysicalKey, RawInputModifiers,
};
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroLocator, FerroObjectImpl, LocatorExtensions, Ref, Vector,
};
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{
    AppBuilder, Application, ApplicationImpl, Button, Control, Dock, DockPanel, NewApplication, ScrollViewer,
    StackPanel, Window,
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

fn run(test: impl FnOnce() + Send + 'static) {
    static SESSION: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    let session = SESSION.get_or_init(|| HeadlessUnitTestSession::start_new(with_overlay_popups));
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
    header: Ref<Button>,
    footer: Option<Ref<Button>>,
    rows: Vec<Ref<Button>>,
    scroll: Ref<ScrollViewer>,
}

fn named_button(name: String) -> Ref<Button> {
    let button = Button::new();
    button.set_name(Some(name));
    button.set_width(180.0);
    button.set_height(40.0);
    button.set_horizontal_alignment(HorizontalAlignment::Left);
    button
}

fn page_with_rows(header_is_focusable: bool, with_footer: bool, focused_row: usize, offset_y: f64) -> Page {
    let header = named_button("Header".into());
    header.set_focusable(header_is_focusable);
    DockPanel::set_dock(&header, Dock::Top);

    let footer = if with_footer {
        let btn = named_button("Footer".into());
        DockPanel::set_dock(&btn, Dock::Bottom);
        Some(btn)
    } else {
        None
    };

    let column = StackPanel::new();
    column.set_spacing(10.0);
    let rows: Vec<_> = (0..12).map(|index| named_button(format!("Row{index}"))).collect();
    for row in &rows {
        column.children().add(row.clone());
    }
    let scroll = ScrollViewer::new();
    scroll.set_content(Some(Control::boxed(&column)));

    let page = DockPanel::new();
    page.children().add(header.clone());
    if let Some(ref footer_btn) = footer {
        page.children().add(footer_btn.clone());
    }
    page.children().add(scroll.clone());
    let window = show(&page.upcast());

    assert!(rows[focused_row].focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
    scroll.set_offset(Vector::new(0.0, offset_y));
    settle();
    assert_eq!(scroll.offset().y, offset_y);
    Page { window, header, footer, rows, scroll }
}

#[test]
fn gamepad_up_moves_to_the_clipped_row_above_before_leaving_the_scroll_viewer() {
    run(|| {
        let page = page_with_rows(true, false, 4, 200.0);

        press(&page.window, Key::Up);

        assert!(
            page.rows[3].is_focused(),
            "gamepad Up from Row4: expected focus on Row3 (clipped, inside the scroll viewer), actual focus on {:?}",
            focused_name(&page.window)
        );
        assert!(page.scroll.offset().y < 200.0, "Row3 is scrolled into view");
    });
}

#[test]
fn remote_up_moves_to_the_clipped_row_above_before_leaving_the_scroll_viewer() {
    run(|| {
        let page = page_with_rows(true, false, 4, 200.0);

        press_with_device(&page.window, Key::Up, KeyDeviceType::Remote);

        assert!(
            page.rows[3].is_focused(),
            "remote Up from Row4: expected focus on Row3, actual focus on {:?}",
            focused_name(&page.window)
        );
        assert!(page.scroll.offset().y < 200.0, "Row3 is scrolled into view");
    });
}

#[test]
fn gamepad_up_reaches_the_clipped_row_when_the_header_is_not_focusable() {
    run(|| {
        let page = page_with_rows(false, false, 4, 200.0);

        press(&page.window, Key::Up);

        assert!(page.rows[3].is_focused(), "focus after Up: {:?}", focused_name(&page.window));
        assert!(page.scroll.offset().y < 200.0, "Row3 is scrolled into view");
        assert!(!page.header.is_focused());
    });
}

#[test]
fn gamepad_up_leaves_the_scroll_viewer_from_its_first_row() {
    run(|| {
        let page = page_with_rows(true, false, 0, 0.0);

        press(&page.window, Key::Up);

        assert!(
            page.header.is_focused(),
            "gamepad Up from Row0: expected focus on Header, actual focus on {:?}",
            focused_name(&page.window)
        );
    });
}

#[test]
fn gamepad_down_moves_to_the_clipped_row_below_before_leaving_the_scroll_viewer() {
    run(|| {
        // Window height 240, header 40, footer 40 -> viewport height 160.
        // Rows are 40 tall + 10 spacing = 50 pitch. At offset_y = 30:
        // Row3 spans viewport y=[120,160] (touching Footer at y=160),
        // while Row4 spans viewport y=[170,210] (clipped below viewport, 10px below Row3).
        let page = page_with_rows(true, true, 3, 30.0);

        press(&page.window, Key::Down);

        assert!(
            page.rows[4].is_focused(),
            "gamepad Down from Row3: expected focus on Row4 (clipped, inside the scroll viewer), actual focus on {:?}",
            focused_name(&page.window)
        );
        assert!(page.scroll.offset().y > 30.0, "Row4 is scrolled into view");
        assert!(!page.footer.as_ref().unwrap().is_focused());
    });
}

#[test]
fn gamepad_left_moves_to_clipped_column_in_horizontal_scroll_viewer_and_leaves_at_start() {
    run(|| {
        let sidebar = named_button("Sidebar".into());
        sidebar.set_width(100.0);
        sidebar.set_vertical_alignment(VerticalAlignment::Top);
        DockPanel::set_dock(&sidebar, Dock::Left);

        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.set_spacing(10.0);
        row.set_vertical_alignment(VerticalAlignment::Top);
        let cols: Vec<_> = (0..10)
            .map(|index| {
                let button = named_button(format!("Col{index}"));
                button.set_vertical_alignment(VerticalAlignment::Top);
                button
            })
            .collect();
        for col in &cols {
            row.children().add(col.clone());
        }

        let scroll = ScrollViewer::new();
        scroll.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Auto);
        scroll.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Disabled);
        scroll.set_content(Some(Control::boxed(&row)));

        let page = DockPanel::new();
        page.children().add(sidebar.clone());
        page.children().add(scroll.clone());
        let window = show(&page.upcast());

        // Col2 starts at x = 2 * 190 = 380. Scroll offset 380 puts Col2 at left edge of viewport,
        // so Col1 is clipped to its left (10px gap) while Sidebar touches the viewport edge.
        assert!(cols[2].focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
        scroll.set_offset(Vector::new(380.0, 0.0));
        settle();
        assert_eq!(scroll.offset().x, 380.0);

        press(&window, Key::Left);
        assert!(
            cols[1].is_focused(),
            "gamepad Left from Col2: expected Col1, actual {:?}",
            focused_name(&window)
        );
        assert!(scroll.offset().x < 380.0, "Col1 is scrolled into view");

        // At Col0 (offset 0), Left leaves the horizontal scroll viewer to Sidebar.
        assert!(cols[0].focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
        scroll.set_offset(Vector::new(0.0, 0.0));
        settle();

        press(&window, Key::Left);
        assert!(
            sidebar.is_focused(),
            "gamepad Left from Col0: expected Sidebar, actual {:?}",
            focused_name(&window)
        );
    });
}

#[test]
fn gamepad_left_leaves_vertical_scroll_viewer_to_side_pane() {
    run(|| {
        let pane = named_button("Pane".into());
        pane.set_width(100.0);
        DockPanel::set_dock(&pane, Dock::Left);

        let column = StackPanel::new();
        column.set_spacing(10.0);
        let rows: Vec<_> = (0..12).map(|index| named_button(format!("Row{index}"))).collect();
        for row in &rows {
            column.children().add(row.clone());
        }
        let scroll = ScrollViewer::new();
        scroll.set_content(Some(Control::boxed(&column)));

        let page = DockPanel::new();
        page.children().add(pane.clone());
        page.children().add(scroll.clone());
        let window = show(&page.upcast());

        assert!(rows[4].focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
        scroll.set_offset(Vector::new(0.0, 200.0));
        settle();

        press(&window, Key::Left);
        assert!(
            pane.is_focused(),
            "gamepad Left from vertical ScrollViewer: expected Pane, actual {:?}",
            focused_name(&window)
        );
    });
}

#[test]
fn keyboard_up_does_not_move_xy_focus_by_default() {
    run(|| {
        let page = page_with_rows(true, false, 4, 200.0);

        press_with_device(&page.window, Key::Up, KeyDeviceType::Keyboard);

        assert!(
            page.rows[4].is_focused(),
            "keyboard Up without Keyboard XY mode should leave focus on Row4, actual focus on {:?}",
            focused_name(&page.window)
        );
    });
}
