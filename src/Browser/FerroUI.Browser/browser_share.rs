//! The share UI of the browser: `navigator.share` (#1848, part of #1845;
//! docs/porting/native-os-integration.md).
//!
//! Not in the original, which has no share UI. The browser shows its own share sheet (the
//! Sharesheet of Android, the share sheet of iOS, iPadOS and macOS, the share UI of Windows) for a
//! title, a text, a URL and files. It does so only in a secure context and within the transient
//! activation of a user gesture: `DataTransferManager::show_share_ui` asks the platform within
//! the call, so a share started from a click handler runs in that click. The activation is read
//! through the element bridge (`BrowserElementBridge::has_user_activation`, which knows the
//! pointer or key event being dispatched where the page cannot tell); without one, nothing is
//! asked of the browser and the share fails with a message that says so. Desktop Firefox has no
//! `navigator.share`: `IShareImpl::is_supported` is `false` there.
//!
//! The package is shared as: its title, its text (or else its description), its web link (or else
//! its application link, or else the web link of its content source), and as files its bitmap
//! (encoded as PNG) and its storage items that are files of the page. Files the browser cannot
//! share (`navigator.canShare({ files })`) are left out.

use crate::browser_top_level_impl::BrowserTopLevelImpl;
use crate::interop::completion_helper::{await_promise, PromiseError};
use crate::interop::{share_helper, JsObject};
use crate::storage::JsStorageFile;
use ferroui_windowing_contracts::input::{DataPackage, LocalBoxFuture};
use ferroui_windowing_contracts::storage::IStorageItem;
use ferroui_windowing_contracts::platform::{IShareImpl, ShareError, ShareRequest, ShareResult};
use std::rc::Rc;

/// What a package gives `navigator.share`.
#[derive(Clone, Default)]
pub(crate) struct ShareContent {
    pub title: Option<String>,
    pub text: Option<String>,
    pub url: Option<String>,
    /// The bitmap of the package, encoded as PNG.
    pub image: Option<Rc<[u8]>>,
    pub files: Vec<Rc<dyn IStorageItem>>,
}

impl ShareContent {
    /// The content of `data`.
    pub(crate) fn of(data: &DataPackage) -> Self {
        let non_empty = |value: String| (!value.is_empty()).then_some(value);
        let properties = data.properties();
        let url = data
            .web_link()
            .or_else(|| data.application_link())
            .or_else(|| properties.content_source_web_link())
            .map(|url| url.to_string());
        Self {
            title: non_empty(properties.title()),
            text: data.text().and_then(non_empty).or_else(|| non_empty(properties.description())),
            url,
            image: data.encoded_bitmap().and_then(Result::ok),
            files: data.storage_items().iter().cloned().collect(),
        }
    }

    /// Whether there is nothing to share.
    pub(crate) fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.text.is_none()
            && self.url.is_none()
            && self.image.is_none()
            && self.files.is_empty()
    }
}

/// The result of a share from the way the promise of `navigator.share` settled: fulfilled is a
/// share, an `AbortError` the user closing the sheet, a `NotAllowedError` a missing activation
/// or permission, anything else an error of the browser.
pub(crate) fn share_result(outcome: Result<(), PromiseError>) -> Result<ShareResult, ShareError> {
    match outcome {
        Ok(()) => Ok(ShareResult::Shared { target_id: None }),
        Err(error) if error.name() == "AbortError" => Ok(ShareResult::Cancelled),
        Err(error) if error.name() == "NotAllowedError" => Err(ShareError::Platform(format!(
            "the browser did not allow the share (it needs the user gesture that started it): {}",
            error.message()
        ))),
        Err(error) => Err(ShareError::Platform(error.to_string())),
    }
}

/// What the share asks of the page; replaced by a recorder in the tests.
pub(crate) trait ISharePage {
    /// `navigator.share` exists and the page is a secure context.
    fn is_supported(&self) -> bool;
    /// Whether the page has the transient activation of a user gesture now.
    fn has_user_activation(&self) -> bool;
    /// Calls `navigator.share` with `content`, now; the future settles with its promise.
    fn share(&self, content: &ShareContent) -> LocalBoxFuture<Result<(), PromiseError>>;
}

/// The page of a view.
struct SharePage {
    top_level_id: i32,
}

impl ISharePage for SharePage {
    fn is_supported(&self) -> bool {
        share_helper::is_supported()
    }

    fn has_user_activation(&self) -> bool {
        BrowserTopLevelImpl::try_get_top_level(self.top_level_id)
            .and_then(|top_level| top_level.element_bridge())
            .is_some_and(|bridge| bridge.has_user_activation())
    }

    fn share(&self, content: &ShareContent) -> LocalBoxFuture<Result<(), PromiseError>> {
        // The script objects of the files of the page; other storage items cannot be shared.
        let files: Vec<JsObject> = content
            .files
            .iter()
            .filter_map(|item| item.as_any()?.downcast_ref::<JsStorageFile>()?.script_item())
            .collect();
        let promise = share_helper::share(
            content.title.as_deref(),
            content.text.as_deref(),
            content.url.as_deref(),
            content.image.as_deref().unwrap_or_default(),
            files,
        );
        let future = await_promise(&promise);
        Box::pin(async move { future.await.map(drop) })
    }
}

/// The share UI of a browser view.
pub(crate) struct BrowserShare {
    page: Box<dyn ISharePage>,
}

impl BrowserShare {
    pub(crate) fn new(top_level_id: i32) -> Self {
        Self::with_page(Box::new(SharePage { top_level_id }))
    }

    pub(crate) fn with_page(page: Box<dyn ISharePage>) -> Self {
        Self { page }
    }
}

impl IShareImpl for BrowserShare {
    fn is_supported(&self) -> bool {
        self.page.is_supported()
    }

    fn show_share_ui(&self, request: ShareRequest) -> LocalBoxFuture<Result<ShareResult, ShareError>> {
        let content = ShareContent::of(&request.data);
        let refused = if !self.page.is_supported() {
            Some(ShareError::NotSupported)
        } else if content.is_empty() {
            Some(ShareError::NoData)
        } else if !self.page.has_user_activation() {
            Some(ShareError::Platform(
                "the browser shares only within a user gesture: start the share from the click or key that \
                 asks for it, without a deferral"
                    .to_string(),
            ))
        } else {
            None
        };
        if let Some(error) = refused {
            return Box::pin(async move { Err(error) });
        }
        // Called now, within the gesture; the future only waits for the sheet to close.
        let shared = self.page.share(&content);
        Box::pin(async move { share_result(shared.await) })
    }
}

#[cfg(test)]
#[path = "browser_share_tests.rs"]
mod tests;
