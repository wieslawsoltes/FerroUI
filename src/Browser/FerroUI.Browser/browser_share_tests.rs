//! What a package gives `navigator.share`, how its promise ends a share, and when the browser is
//! not asked at all.

use super::*;
use ferroui_windowing_contracts::platform::ShareUIOptions;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::task::{Context, Poll, Waker};
use url::Url;

/// Runs a future that completes without waiting.
fn run<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut context) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the future waits"),
    }
}

#[test]
fn a_package_gives_its_title_text_and_link() {
    let data = DataPackage::new();
    data.properties().set_title("Report");
    data.properties().set_description("The report of December");
    data.set_text("Read this");
    data.set_web_link(Url::parse("https://example.com/report").unwrap());
    let content = ShareContent::of(&data);
    assert_eq!(content.title.as_deref(), Some("Report"));
    assert_eq!(content.text.as_deref(), Some("Read this"));
    assert_eq!(content.url.as_deref(), Some("https://example.com/report"));
    assert!(content.image.is_none() && content.files.is_empty());
    assert!(!content.is_empty());
}

#[test]
fn the_description_stands_for_a_missing_text_and_other_links_for_a_missing_web_link() {
    let data = DataPackage::new();
    data.properties().set_description("A description");
    data.set_application_link(Url::parse("myapp://item/7").unwrap());
    let content = ShareContent::of(&data);
    assert_eq!(content.title, None);
    assert_eq!(content.text.as_deref(), Some("A description"));
    assert_eq!(content.url.as_deref(), Some("myapp://item/7"));

    let data = DataPackage::new();
    data.properties().set_content_source_web_link(Some(Url::parse("https://example.com/").unwrap()));
    assert_eq!(ShareContent::of(&data).url.as_deref(), Some("https://example.com/"));

    assert!(ShareContent::of(&DataPackage::new()).is_empty());
}

#[test]
fn the_promise_of_the_browser_ends_the_share() {
    assert_eq!(share_result(Ok(())), Ok(ShareResult::Shared { target_id: None }));
    assert_eq!(share_result(Err(PromiseError::new("AbortError", "Share canceled"))), Ok(ShareResult::Cancelled));
    let not_allowed = share_result(Err(PromiseError::new("NotAllowedError", "no activation")));
    assert!(matches!(&not_allowed, Err(ShareError::Platform(message)) if message.contains("user gesture")));
    let failed = share_result(Err(PromiseError::new("DataError", "bad data")));
    assert!(matches!(&failed, Err(ShareError::Platform(message)) if message.contains("bad data")));
}

/// Answers as told; records the shares.
struct FakePage {
    supported: bool,
    activation: bool,
    outcome: RefCell<Option<Result<(), PromiseError>>>,
    shares: Rc<Cell<u32>>,
}

impl ISharePage for FakePage {
    fn is_supported(&self) -> bool {
        self.supported
    }

    fn has_user_activation(&self) -> bool {
        self.activation
    }

    fn share(&self, _content: &ShareContent) -> LocalBoxFuture<Result<(), PromiseError>> {
        self.shares.set(self.shares.get() + 1);
        let outcome = self.outcome.borrow_mut().take().unwrap_or(Ok(()));
        Box::pin(std::future::ready(outcome))
    }
}

fn share(
    supported: bool,
    activation: bool,
    outcome: Result<(), PromiseError>,
    data: Rc<DataPackage>,
) -> (LocalBoxFuture<Result<ShareResult, ShareError>>, Rc<Cell<u32>>) {
    let shares = Rc::new(Cell::new(0));
    let share = BrowserShare::with_page(Box::new(FakePage {
        supported,
        activation,
        outcome: RefCell::new(Some(outcome)),
        shares: shares.clone(),
    }));
    let future = share.show_share_ui(ShareRequest { data, options: ShareUIOptions::default() });
    (future, shares)
}

fn text(value: &str) -> Rc<DataPackage> {
    let data = DataPackage::new();
    data.set_text(value);
    data
}

#[test]
fn the_browser_is_asked_within_the_call_and_the_future_waits_for_the_sheet() {
    let (future, shares) = share(true, true, Ok(()), text("hello"));
    // Asked before the future is polled: within the gesture.
    assert_eq!(shares.get(), 1);
    assert_eq!(run(future), Ok(ShareResult::Shared { target_id: None }));

    let (future, _) = share(true, true, Err(PromiseError::new("AbortError", "")), text("hello"));
    assert_eq!(run(future), Ok(ShareResult::Cancelled));
}

#[test]
fn without_support_data_or_a_gesture_the_browser_is_not_asked() {
    let (future, shares) = share(false, true, Ok(()), text("hello"));
    assert_eq!(run(future), Err(ShareError::NotSupported));
    assert_eq!(shares.get(), 0);

    let (future, shares) = share(true, true, Ok(()), DataPackage::new());
    assert_eq!(run(future), Err(ShareError::NoData));
    assert_eq!(shares.get(), 0);

    let (future, shares) = share(true, false, Ok(()), text("hello"));
    assert!(matches!(run(future), Err(ShareError::Platform(message)) if message.contains("user gesture")));
    assert_eq!(shares.get(), 0);
}
