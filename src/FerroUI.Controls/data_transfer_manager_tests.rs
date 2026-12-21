//! Tests of `DataTransferManager` with a fake share UI of the platform (#1846).

use crate::testing::{MockWindowingPlatform, TestServices, UnitTestApplication};
use crate::{Border, Control, DataRequestDeferral, DataTransferManager, Window};
use ferroui_base::input::{DataPackage, LocalBoxFuture};
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::platform::{IShareImpl, ShareError, ShareRequest, ShareResult, ShareUIOptions, ShareUITheme};
use ferroui_base::layout::ILayoutManager;
use ferroui_base::{Rect, Ref, Thickness};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use url::Url;

/// A share UI that records its requests and ends each share with the result it is given.
struct TestShare {
    supported: bool,
    result: Result<ShareResult, ShareError>,
    requests: RefCell<Vec<ShareRequest>>,
}

impl TestShare {
    fn new(result: Result<ShareResult, ShareError>) -> Rc<TestShare> {
        Rc::new(TestShare { supported: true, result, requests: RefCell::new(Vec::new()) })
    }

    fn shared(target_id: &str) -> Rc<TestShare> {
        Self::new(Ok(ShareResult::Shared { target_id: Some(target_id.to_owned()) }))
    }
}

impl IShareImpl for TestShare {
    fn is_supported(&self) -> bool {
        self.supported
    }

    fn show_share_ui(&self, request: ShareRequest) -> LocalBoxFuture<Result<ShareResult, ShareError>> {
        self.requests.borrow_mut().push(request);
        Box::pin(std::future::ready(self.result.clone()))
    }
}

fn window_with(share: Option<Rc<TestShare>>) -> Ref<Window> {
    let window_impl = MockWindowingPlatform::create_window_mock();
    if let Some(share) = share {
        window_impl.setup_feature::<dyn IShareImpl>(share);
    }
    Window::with_impl(window_impl)
}

fn poll<T>(future: &mut LocalBoxFuture<T>) -> Poll<T> {
    future.as_mut().poll(&mut Context::from_waker(Waker::noop()))
}

fn ready<T>(mut future: LocalBoxFuture<T>) -> T {
    match poll(&mut future) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the share has not ended"),
    }
}

#[test]
fn a_top_level_has_one_manager() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let first = window_with(None);
    let second = window_with(None);

    let manager = DataTransferManager::for_top_level(&first);
    assert!(Rc::ptr_eq(&manager, &DataTransferManager::for_top_level(&first)));
    assert!(!Rc::ptr_eq(&manager, &DataTransferManager::for_top_level(&second)));
}

#[test]
fn without_a_share_ui_nothing_is_requested() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let window = window_with(None);
    let manager = DataTransferManager::for_top_level(&window);
    let raised = Rc::new(Cell::new(0));
    let _subscription = manager.data_requested({
        let raised = raised.clone();
        move |_, _| raised.set(raised.get() + 1)
    });

    assert!(!manager.is_supported());
    assert_eq!(Err(ShareError::NotSupported), ready(manager.show_share_ui(ShareUIOptions::default())));
    assert_eq!(0, raised.get());
}

#[test]
fn a_share_ui_the_system_cannot_show_is_not_supported() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let share = Rc::new(TestShare {
        supported: false,
        result: Ok(ShareResult::Cancelled),
        requests: RefCell::new(Vec::new()),
    });
    let window = window_with(Some(share.clone()));
    let manager = DataTransferManager::for_top_level(&window);

    assert!(!manager.is_supported());
    assert_eq!(Err(ShareError::NotSupported), ready(manager.show_share_ui(ShareUIOptions::default())));
    assert!(share.requests.borrow().is_empty());
}

#[test]
fn the_data_of_the_request_goes_to_the_share_ui_within_the_call() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let share = TestShare::shared("com.example.mail");
    let window = window_with(Some(share.clone()));
    let manager = DataTransferManager::for_top_level(&window);
    let _subscription = manager.data_requested(|sender, e| {
        assert!(sender.is_supported());
        let data = e.request().data();
        data.properties().set_title("A page");
        data.set_text("Look at this");
        data.set_web_link(Url::parse("https://example.com/page").unwrap());
    });
    assert!(manager.is_supported());

    let options = ShareUIOptions::default()
        .with_selection_rect(Rect::new(10.0, 20.0, 30.0, 40.0))
        .with_theme(ShareUITheme::Dark);
    let mut share_ui = manager.show_share_ui(options);

    // Asked for before the future is polled: inside the user's gesture.
    {
        let requests = share.requests.borrow();
        assert_eq!(1, requests.len());
        let request = &requests[0];
        assert_eq!(options, request.options);
        assert_eq!("A page", request.data.properties().title());
        assert_eq!(Some("Look at this".to_owned()), request.data.text());
        assert_eq!("https://example.com/page", request.data.web_link().unwrap().as_str());
    }
    assert_eq!(
        Poll::Ready(Ok(ShareResult::Shared { target_id: Some("com.example.mail".to_owned()) })),
        poll(&mut share_ui)
    );
}

#[test]
fn a_cancelled_share_ends_cancelled() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let share = TestShare::new(Ok(ShareResult::Cancelled));
    let window = window_with(Some(share.clone()));
    let manager = DataTransferManager::for_top_level(&window);
    let _subscription = manager.data_requested(|_, e| e.request().data().set_text("text"));

    assert_eq!(Ok(ShareResult::Cancelled), ready(manager.show_share_ui(ShareUIOptions::default())));
}

#[test]
fn a_package_of_the_application_replaces_the_package_of_the_request() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let share = TestShare::shared("target");
    let window = window_with(Some(share.clone()));
    let manager = DataTransferManager::for_top_level(&window);
    let package = DataPackage::new();
    package.set_text("prepared");
    let _subscription = manager.data_requested({
        let package = package.clone();
        move |_, e| e.request().set_data(package.clone())
    });

    assert!(ready(manager.show_share_ui(ShareUIOptions::default())).is_ok());
    assert!(Rc::ptr_eq(&package, &share.requests.borrow()[0].data));
}

#[test]
fn a_failed_request_shares_nothing() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let share = TestShare::shared("target");
    let window = window_with(Some(share.clone()));
    let manager = DataTransferManager::for_top_level(&window);
    let _subscription = manager.data_requested(|_, e| {
        e.request().data().set_text("text");
        e.request().fail_with_display_text("Select a photo first.");
    });

    assert_eq!(
        Err(ShareError::Failed("Select a photo first.".to_owned())),
        ready(manager.show_share_ui(ShareUIOptions::default()))
    );
    assert!(share.requests.borrow().is_empty());
}

#[test]
fn an_empty_package_shares_nothing() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let share = TestShare::shared("target");
    let window = window_with(Some(share.clone()));
    let manager = DataTransferManager::for_top_level(&window);

    // No handler at all.
    assert_eq!(Err(ShareError::NoData), ready(manager.show_share_ui(ShareUIOptions::default())));

    // A handler that sets only properties.
    let _subscription = manager.data_requested(|_, e| e.request().data().properties().set_title("Nothing"));
    assert_eq!(Err(ShareError::NoData), ready(manager.show_share_ui(ShareUIOptions::default())));
    assert!(share.requests.borrow().is_empty());
}

#[test]
fn a_deferral_holds_the_share_until_it_completes() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let share = TestShare::shared("target");
    let window = window_with(Some(share.clone()));
    let manager = DataTransferManager::for_top_level(&window);
    let deferrals: Rc<RefCell<Vec<(Rc<DataPackage>, DataRequestDeferral)>>> = Rc::default();
    let _subscription = manager.data_requested({
        let deferrals = deferrals.clone();
        move |_, e| deferrals.borrow_mut().push((e.request().data(), e.request().get_deferral()))
    });
    let _second = manager.data_requested({
        let deferrals = deferrals.clone();
        move |_, e| deferrals.borrow_mut().push((e.request().data(), e.request().get_deferral()))
    });

    let mut share_ui = manager.show_share_ui(ShareUIOptions::default());
    assert!(poll(&mut share_ui).is_pending());
    assert!(share.requests.borrow().is_empty());

    let (data, deferral) = deferrals.borrow_mut().remove(0);
    data.set_text("filled later");
    deferral.complete();
    assert!(poll(&mut share_ui).is_pending());

    // Dropping the last deferral completes it.
    deferrals.borrow_mut().clear();
    assert_eq!(Poll::Ready(Ok(ShareResult::Shared { target_id: Some("target".to_owned()) })), poll(&mut share_ui));
    assert_eq!(Some("filled later".to_owned()), share.requests.borrow()[0].data.text());
}

#[test]
fn a_dropped_subscription_removes_the_handler() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let share = TestShare::shared("target");
    let window = window_with(Some(share.clone()));
    let manager = DataTransferManager::for_top_level(&window);
    let raised = Rc::new(Cell::new(0));
    let subscription = manager.data_requested({
        let raised = raised.clone();
        move |_, e| {
            raised.set(raised.get() + 1);
            e.request().data().set_text("text");
        }
    });

    assert!(ready(manager.show_share_ui(ShareUIOptions::default())).is_ok());
    drop(subscription);
    assert_eq!(Err(ShareError::NoData), ready(manager.show_share_ui(ShareUIOptions::default())));
    assert_eq!(1, raised.get());
}

#[test]
fn the_selection_rect_of_an_element_is_in_its_top_level() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let window = window_with(None);
    let content = Border::new();
    content.set_width(50.0);
    content.set_height(20.0);
    content.set_margin(Thickness::new(10.0, 15.0, 0.0, 0.0));
    content.set_horizontal_alignment(HorizontalAlignment::Left);
    content.set_vertical_alignment(VerticalAlignment::Top);
    window.set_content(Some(Control::boxed(content.clone())));
    window.show();
    window.layout_manager().execute_initial_layout_pass();

    assert_eq!(Some(Rect::new(10.0, 15.0, 50.0, 20.0)), DataTransferManager::selection_rect_of(&content));
    assert_eq!(None, DataTransferManager::selection_rect_of(&Border::new()));
}
