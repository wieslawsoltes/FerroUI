//! End-to-end tests of `DialogsPage` across windowed hosts, single-view hosts
//! that support secondary windows (such as `FerroUI.Browser`), and platforms
//! without top-level windows (such as Android/iOS).
//!
//! Not a port: the upstream sample has no tests.

use super::support::*;
use crate::pages::DialogsPage;
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{FerroLocator, Ref, Visual};
use ferroui_controls::embedding::EmbeddableControlRoot;
use ferroui_controls::platform::{ITopLevelImpl, ITrayIconImpl, IWindowImpl, IWindowingPlatform};
use ferroui_controls::testing::MockWindowingPlatform;
use ferroui_controls::{Button, Control, Window};
use std::cell::RefCell;
use std::rc::Rc;

const WINDOW_DIALOG_BUTTONS: [&str; 6] = [
    "DecoratedWindow",
    "DecoratedWindowDialog",
    "Dialog",
    "DialogNoTaskbar",
    "OwnedWindow",
    "OwnedWindowNoTaskbar",
];

fn click(button: &Button) {
    button.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    Dispatcher::ui_thread().run_jobs(None);
}

fn find_button_by_text(root: &Visual, text: &str) -> Ref<Button> {
    root.get_visual_descendants()
        .filter_map(|v| v.cast::<Button>())
        .find(|btn| {
            btn.content()
                .and_then(|c| c.downcast_ref::<String>().cloned())
                .as_deref()
                == Some(text)
        })
        .unwrap_or_else(|| panic!("expected button with content {text:?}"))
}

#[test]
fn dialogs_page_opens_closes_and_reopens_all_window_dialogs_in_window_host() {
    let _app = start_catalog_app();

    let opened: Rc<RefCell<Vec<Ref<Window>>>> = Rc::new(RefCell::new(Vec::new()));
    let opened_for_handler = opened.clone();
    let _sub = Window::window_opened_event().add_class_handler::<Window>(move |window, _| {
        opened_for_handler.borrow_mut().push(window.to_ref());
    });

    let page = DialogsPage::new();
    let host = Window::new();
    host.set_width(900.0);
    host.set_height(700.0);
    host.set_content(Some(Control::boxed(page.clone().upcast::<Control>())));
    host.show();
    Dispatcher::ui_thread().run_jobs(None);
    opened.borrow_mut().clear();

    for name in WINDOW_DIALOG_BUTTONS {
        let btn = page.get_control::<Button>(name);
        assert!(btn.is_enabled(), "{name} should be enabled on windowed platform");
        click(&btn);
        assert_eq!(opened.borrow().len(), 1, "{name} should open one window");
        let child = opened.borrow_mut().pop().unwrap();
        assert!(child.is_visible(), "{name} window should be visible");

        let expect_dialog = matches!(name, "DecoratedWindowDialog" | "Dialog" | "DialogNoTaskbar");
        assert_eq!(child.is_dialog(), expect_dialog, "{name} dialog flag mismatch");
        if matches!(name, "DecoratedWindowDialog" | "Dialog" | "DialogNoTaskbar" | "OwnedWindow" | "OwnedWindowNoTaskbar") {
            let owner = child.owner().expect("owned/dialog window should have owner in Window host");
            assert!(owner.ptr_eq(&host));
        }

        child.close();
        Dispatcher::ui_thread().run_jobs(None);
    }

    // Reopen Dialog after closing previous dialogs, open a nested dialog from inside it,
    // close nested via "Click to close", then close parent and reopen Dialog once more.
    let dialog_btn = page.get_control::<Button>("Dialog");
    click(&dialog_btn);
    let first = opened.borrow_mut().pop().expect("first dialog opened");
    let nested_btn = find_button_by_text(&first, "Dialog");
    click(&nested_btn);
    let nested = opened.borrow_mut().pop().expect("nested dialog opened");
    assert!(nested.is_dialog());
    assert!(nested.owner().is_some_and(|o| o.ptr_eq(&first)));

    let close_nested = find_button_by_text(&nested, "Click to close");
    click(&close_nested);
    let close_first = find_button_by_text(&first, "Click to close");
    click(&close_first);

    click(&dialog_btn);
    let reopened = opened.borrow_mut().pop().expect("reopened dialog after closing previous");
    assert!(reopened.is_visible());
    reopened.close();
    host.close();
    Dispatcher::ui_thread().run_jobs(None);
}

#[test]
fn dialogs_page_works_in_single_view_host_when_platform_supports_windows() {
    let _app = start_catalog_app();

    let opened: Rc<RefCell<Vec<Ref<Window>>>> = Rc::new(RefCell::new(Vec::new()));
    let opened_for_handler = opened.clone();
    let _sub = Window::window_opened_event().add_class_handler::<Window>(move |window, _| {
        opened_for_handler.borrow_mut().push(window.to_ref());
    });

    // Simulate BrowserSingleViewLifetime: TopLevel is EmbeddableControlRoot (not Window),
    // while IWindowingPlatform::supports_windows() is true.
    let top_level_impl: Rc<dyn ITopLevelImpl> = MockWindowingPlatform::create_window_mock_with_size(1000.0, 700.0);
    let root = EmbeddableControlRoot::with_impl(top_level_impl);
    let page = DialogsPage::new();
    root.set_content(Some(Control::boxed(page.clone().upcast::<Control>())));
    root.prepare();
    Dispatcher::ui_thread().run_jobs(None);

    for name in WINDOW_DIALOG_BUTTONS {
        let btn = page.get_control::<Button>(name);
        assert!(btn.is_enabled(), "{name} should be enabled in single-view browser host");
        click(&btn);
        assert_eq!(opened.borrow().len(), 1, "{name} should open a secondary window instead of panicking");
        let child = opened.borrow_mut().pop().unwrap();
        assert!(child.is_visible(), "{name} window should be visible");
        child.close();
        Dispatcher::ui_thread().run_jobs(None);
    }

    // Reopen Dialog after closing previous dialog, open nested modal dialog inside it, close both.
    let dialog_btn = page.get_control::<Button>("Dialog");
    click(&dialog_btn);
    let first = opened.borrow_mut().pop().expect("dialog opened in single-view host");
    let nested_btn = find_button_by_text(&first, "Dialog");
    click(&nested_btn);
    let nested = opened.borrow_mut().pop().expect("nested modal dialog opened");
    assert!(nested.is_dialog());
    assert!(nested.owner().is_some_and(|o| o.ptr_eq(&first)));

    click(&find_button_by_text(&nested, "Click to close"));
    click(&find_button_by_text(&first, "Click to close"));

    click(&dialog_btn);
    let reopened = opened.borrow_mut().pop().expect("dialog reopened cleanly");
    assert!(reopened.is_visible());
    reopened.close();
    root.dispose();
    Dispatcher::ui_thread().run_jobs(None);
}

struct NoWindowsPlatform;

impl IWindowingPlatform for NoWindowsPlatform {
    fn supports_windows(&self) -> bool {
        false
    }

    fn create_window(&self) -> Rc<dyn IWindowImpl> {
        panic!("Specified method is not supported.");
    }

    fn create_embeddable_top_level(&self) -> Rc<dyn ITopLevelImpl> {
        MockWindowingPlatform::create_window_mock_with_size(800.0, 600.0)
    }

    fn create_embeddable_window(&self) -> Rc<dyn IWindowImpl> {
        panic!("Specified method is not supported.");
    }

    fn create_tray_icon(&self) -> Option<Rc<dyn ITrayIconImpl>> {
        None
    }

    fn get_windows_z_order(&self, _windows: &[Rc<dyn IWindowImpl>], _z_order: &mut [i64]) {}
}

#[test]
fn dialogs_page_disables_window_buttons_when_platform_has_no_windows() {
    let _app = start_catalog_app();
    FerroLocator::current_mutable().bind::<dyn IWindowingPlatform>().to_constant(Rc::new(NoWindowsPlatform));

    let top_level_impl: Rc<dyn ITopLevelImpl> = MockWindowingPlatform::create_window_mock_with_size(800.0, 600.0);
    let root = EmbeddableControlRoot::with_impl(top_level_impl);
    let page = DialogsPage::new();
    root.set_content(Some(Control::boxed(page.clone().upcast::<Control>())));
    root.prepare();
    Dispatcher::ui_thread().run_jobs(None);

    for name in WINDOW_DIALOG_BUTTONS {
        let btn = page.get_control::<Button>(name);
        assert!(!btn.is_enabled(), "{name} should be disabled when platform supports_windows() is false");
        // Even a direct programmatic click event must not panic.
        click(&btn);
    }

    root.dispose();
    Dispatcher::ui_thread().run_jobs(None);
}
