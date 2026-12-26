//! The share UI of macOS (#1848, docs/porting/native-os-integration.md, section 3.6): the sharing
//! service picker (`NSSharingServicePicker`) at the element of the share, through the native top
//! level (`IFrnSharePicker`, FrnSharePicker.mm). The picker lists the services of the system;
//! FerroUI never lists them itself.
//!
//! The items of the `DataPackage` go to the picker as AppKit takes them: the text as a string, the
//! web and application links as URLs, the storage items of the local file system as file URLs and
//! the bitmap as an image (encoded once, PNG). The title of the package is the subject of the
//! services that take one (mail). The picker follows the appearance of the window, so the theme of
//! the options is not used.

use crate::frn_string::to_c_string;
use crate::helpers::to_frn_rect;
use crate::interop::*;
use ferroui_windowing_contracts::input::{DataPackage, LocalBoxFuture};
use ferroui_windowing_contracts::platform::{IShareImpl, ShareError, ShareRequest, ShareResult};
use ferroui_geometry::Rect;
use ferroui_microcom::ComPtr;
use std::cell::{Cell, RefCell};
use std::ffi::{c_void, CStr};
use std::future::Future;
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::task::{Context, Poll, Waker};

/// An item of the sharing service picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ShareItem {
    Text(String),
    /// A web or application link.
    Url(String),
    /// A file of the local file system, by its path.
    File(String),
    /// An encoded image (PNG).
    Image(Rc<[u8]>),
}

/// The items of the picker for `data`: the text, the web link, the application link, the files
/// and the bitmap, in that order. Storage items that are not local files are left out.
pub(crate) fn share_items(data: &DataPackage) -> Result<Vec<ShareItem>, ShareError> {
    let mut items = Vec::new();
    if let Some(text) = data.text().filter(|text| !text.is_empty()) {
        items.push(ShareItem::Text(text));
    }
    if let Some(link) = data.web_link() {
        items.push(ShareItem::Url(link.to_string()));
    }
    if let Some(link) = data.application_link() {
        items.push(ShareItem::Url(link.to_string()));
    }
    for item in data.storage_items().iter() {
        if let Some(path) = item.try_get_local_path() {
            items.push(ShareItem::File(path));
        }
    }
    match data.encoded_bitmap() {
        Some(Ok(bytes)) => items.push(ShareItem::Image(bytes)),
        Some(Err(error)) => return Err(ShareError::Platform(error.to_string())),
        None => {}
    }
    Ok(items)
}

/// What the share asks of the native top level.
pub(crate) trait INativeShare {
    /// Shows the picker of `generation` with `items` at `anchor` (the top of the view without
    /// one); the message of the failure otherwise.
    fn show(&self, subject: &str, items: &[ShareItem], anchor: Option<Rect>, generation: u64) -> Result<(), String>;
}

/// The result of a share, as a future.
#[derive(Default)]
struct ShareState {
    result: RefCell<Option<Result<ShareResult, ShareError>>>,
    waker: RefCell<Option<Waker>>,
}

impl ShareState {
    fn complete(&self, result: Result<ShareResult, ShareError>) {
        *self.result.borrow_mut() = Some(result);
        let waker = self.waker.borrow_mut().take();
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

struct ShareFuture(Rc<ShareState>);

impl Future for ShareFuture {
    type Output = Result<ShareResult, ShareError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match self.0.result.borrow_mut().take() {
            Some(result) => Poll::Ready(result),
            None => {
                *self.0.waker.borrow_mut() = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// The share UI of a macOS top level.
pub(crate) struct MacShare {
    native: Box<dyn INativeShare>,
    /// The share whose picker is open.
    pending: RefCell<Option<Rc<ShareState>>>,
    /// The number of the last share: the events of an older picker are dropped.
    generation: Cell<u64>,
}

impl MacShare {
    pub(crate) fn new(native: impl FnOnce(Weak<MacShare>) -> Box<dyn INativeShare>) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self { native: native(weak.clone()), pending: RefCell::new(None), generation: Cell::new(0) })
    }

    /// The share UI over the native picker of a top level.
    pub(crate) fn for_native(native: ComPtr<IFrnSharePicker>) -> Rc<Self> {
        Self::new(|share| Box::new(NativeShare { native, share }))
    }

    /// The picker of `generation` closed, with the title of the chosen service when shared.
    pub(crate) fn completed(&self, generation: u64, shared: bool, service_title: Option<String>) {
        if generation != self.generation.get() {
            return;
        }
        let pending = self.pending.borrow_mut().take();
        if let Some(pending) = pending {
            pending.complete(Ok(if shared { ShareResult::Shared { target_id: service_title } } else { ShareResult::Cancelled }));
        }
    }

    /// Whether a picker is open.
    #[cfg(test)]
    fn is_open(&self) -> bool {
        self.pending.borrow().is_some()
    }
}

fn ready(result: Result<ShareResult, ShareError>) -> LocalBoxFuture<Result<ShareResult, ShareError>> {
    Box::pin(std::future::ready(result))
}

impl IShareImpl for MacShare {
    fn show_share_ui(&self, request: ShareRequest) -> LocalBoxFuture<Result<ShareResult, ShareError>> {
        let items = match share_items(&request.data) {
            Ok(items) if items.is_empty() => return ready(Err(ShareError::NoData)),
            Ok(items) => items,
            Err(error) => return ready(Err(error)),
        };
        // One picker at a time: an open one was not shared.
        let previous = self.pending.borrow_mut().take();
        if let Some(previous) = previous {
            previous.complete(Ok(ShareResult::Cancelled));
        }
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let subject = request.data.properties().title();
        if let Err(message) = self.native.show(&subject, &items, request.options.selection_rect, generation) {
            return ready(Err(ShareError::Platform(message)));
        }
        let state = Rc::new(ShareState::default());
        *self.pending.borrow_mut() = Some(state.clone());
        Box::pin(ShareFuture(state))
    }
}

/// The native picker of a top level (`IFrnSharePicker`).
struct NativeShare {
    native: ComPtr<IFrnSharePicker>,
    share: Weak<MacShare>,
}

impl INativeShare for NativeShare {
    fn show(&self, subject: &str, items: &[ShareItem], anchor: Option<Rect>, generation: u64) -> Result<(), String> {
        let subject = to_c_string(subject);
        self.native.begin_share(Some(subject.as_c_str())).map_err(|_| "the view has no picker".to_owned())?;
        for item in items {
            let added = match item {
                ShareItem::Text(text) => self.native.add_share_text(Some(to_c_string(text).as_c_str())),
                ShareItem::Url(url) => self.native.add_share_url(Some(to_c_string(url).as_c_str())),
                ShareItem::File(path) => self.native.add_share_file(Some(to_c_string(path).as_c_str())),
                ShareItem::Image(bytes) => {
                    let Ok(length) = i32::try_from(bytes.len()) else { continue };
                    // SAFETY: the native side copies the bytes during the call and only reads them.
                    unsafe { self.native.add_share_image(bytes.as_ptr() as *mut c_void, length) }
                }
            };
            // An item the picker cannot take (a URL it cannot parse) is left out.
            let _ = added;
        }
        let events = IFrnShareEvents::from_impl(ShareEvents { share: self.share.clone(), generation });
        self.native
            .show_share_picker(to_frn_rect(anchor.unwrap_or_default()), anchor.is_some(), Some(&events))
            .map_err(|_| "the picker could not be shown (no window, or nothing it can share)".to_owned())
    }
}

/// Receives the close of one picker.
struct ShareEvents {
    share: Weak<MacShare>,
    generation: u64,
}

impl IFrnShareEventsImpl for ShareEvents {
    fn completed(&self, shared: bool, service_title: Option<&CStr>) {
        crate::callback_base::guard((), || {
            if let Some(share) = self.share.upgrade() {
                let title = service_title.map(|title| title.to_string_lossy().into_owned());
                share.completed(self.generation, shared, title);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_windowing_contracts::platform::ShareUIOptions;
    use std::sync::Arc;
    use std::task::Wake;

    struct NoWake;

    impl Wake for NoWake {
        fn wake(self: Arc<Self>) {}
    }

    fn poll(future: &mut LocalBoxFuture<Result<ShareResult, ShareError>>) -> Option<Result<ShareResult, ShareError>> {
        let waker = Waker::from(Arc::new(NoWake));
        match future.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(result) => Some(result),
            Poll::Pending => None,
        }
    }

    type Log = Rc<RefCell<Vec<String>>>;

    struct Native(Log, bool);

    impl INativeShare for Native {
        fn show(&self, subject: &str, items: &[ShareItem], anchor: Option<Rect>, generation: u64) -> Result<(), String> {
            self.0.borrow_mut().push(format!("show {subject:?} {} at {anchor:?} #{generation}", items.len()));
            if self.1 {
                Ok(())
            } else {
                Err("no window".into())
            }
        }
    }

    fn share(log: &Log, shows: bool) -> Rc<MacShare> {
        let log = log.clone();
        MacShare::new(move |_| Box::new(Native(log, shows)))
    }

    fn text_package(text: &str) -> Rc<DataPackage> {
        let data = DataPackage::new();
        data.properties().set_title("A note");
        data.set_text(text);
        data
    }

    fn request(data: Rc<DataPackage>) -> ShareRequest {
        ShareRequest { data, options: ShareUIOptions::default().with_selection_rect(Rect::new(1.0, 2.0, 3.0, 4.0)) }
    }

    #[test]
    fn the_items_are_the_text_the_links_and_the_files() {
        let data = DataPackage::new();
        data.set_text("Hello");
        data.set_web_link("https://example.com/a".parse().expect("a url"));
        data.set_application_link("ferroui-app://open".parse().expect("a url"));
        assert_eq!(
            share_items(&data),
            Ok(vec![
                ShareItem::Text("Hello".into()),
                ShareItem::Url("https://example.com/a".into()),
                ShareItem::Url("ferroui-app://open".into()),
            ])
        );
        // An empty text is nothing to share.
        assert_eq!(share_items(&text_package("")), Ok(Vec::new()));
    }

    #[test]
    fn the_chosen_service_is_the_target_and_a_closed_picker_cancels() {
        let log = Log::default();
        let target = share(&log, true);
        let mut shared = target.show_share_ui(request(text_package("Hello")));
        assert_eq!(poll(&mut shared), None);
        assert!(target.is_open());
        target.completed(1, true, Some("Messages".into()));
        assert_eq!(poll(&mut shared), Some(Ok(ShareResult::Shared { target_id: Some("Messages".into()) })));

        let mut cancelled = target.show_share_ui(request(text_package("Hello")));
        target.completed(2, false, None);
        assert_eq!(poll(&mut cancelled), Some(Ok(ShareResult::Cancelled)));
        assert_eq!(
            *log.borrow(),
            [
                "show \"A note\" 1 at Some(Rect { x: 1.0, y: 2.0, width: 3.0, height: 4.0 }) #1",
                "show \"A note\" 1 at Some(Rect { x: 1.0, y: 2.0, width: 3.0, height: 4.0 }) #2",
            ]
        );
    }

    #[test]
    fn a_new_share_cancels_the_open_one_and_late_events_change_nothing() {
        let log = Log::default();
        let target = share(&log, true);
        let mut first = target.show_share_ui(request(text_package("A")));
        let mut second = target.show_share_ui(request(text_package("B")));
        assert_eq!(poll(&mut first), Some(Ok(ShareResult::Cancelled)));
        target.completed(1, true, Some("Mail".into()));
        assert_eq!(poll(&mut second), None);
        target.completed(2, true, None);
        assert_eq!(poll(&mut second), Some(Ok(ShareResult::Shared { target_id: None })));
        assert!(!target.is_open());
    }

    #[test]
    fn nothing_to_share_and_a_picker_that_cannot_show_fail() {
        let log = Log::default();
        let target = share(&log, true);
        let mut empty = target.show_share_ui(request(DataPackage::new()));
        assert_eq!(poll(&mut empty), Some(Err(ShareError::NoData)));
        let refused = share(&log, false);
        let mut failed = refused.show_share_ui(request(text_package("Hello")));
        assert_eq!(poll(&mut failed), Some(Err(ShareError::Platform("no window".into()))));
        assert!(!refused.is_open());
    }
}
