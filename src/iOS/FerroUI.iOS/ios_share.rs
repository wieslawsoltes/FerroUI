//! The share sheet of iOS (#1847): `UIActivityViewController` with the
//! items of the `DataPackage`, presented from the view's window, in a
//! popover at the selection rectangle on the iPad.
//!
//! The items are the text, the web link, the application link, the image of
//! the bitmap (a `UIImage` of its PNG encoding, so the targets get a picture
//! and not a file) and the files and folders of the storage items (their
//! URLs). Other formats of the package are not shared: the activity view has
//! no item for them. The completion handler of the activity view resolves
//! the share: shared to the activity type the user chose, cancelled, or the
//! error of the activity.

use ferroui_windowing_contracts::input::DataPackage;
use ferroui_windowing_contracts::platform::{ShareError, ShareResult};

/// An item of the activity view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShareItem {
    Text(String),
    /// A web or application link.
    Url(String),
    /// The PNG encoding of the bitmap.
    Image,
    /// The storage item at this index of the package.
    StorageItem(usize),
}

/// The items of the activity view for a package, in the order of the share
/// sheet: the text, the links, the image, the files.
pub fn share_items(package: &DataPackage) -> Vec<ShareItem> {
    let mut items = Vec::new();
    if let Some(text) = package.text().filter(|text| !text.is_empty()) {
        items.push(ShareItem::Text(text));
    }
    if let Some(link) = package.web_link() {
        items.push(ShareItem::Url(link.to_string()));
    }
    if let Some(link) = package.application_link() {
        items.push(ShareItem::Url(link.to_string()));
    }
    if package.bitmap().is_some() {
        items.push(ShareItem::Image);
    }
    items.extend((0..package.storage_items().len()).map(ShareItem::StorageItem));
    items
}

/// The result of a share from the completion handler of the activity view:
/// the activity type the user chose, whether the activity completed, and the
/// description of its error.
pub fn share_result(
    activity_type: Option<String>,
    completed: bool,
    error: Option<String>,
) -> Result<ShareResult, ShareError> {
    if let Some(error) = error {
        return Err(ShareError::Platform(error));
    }
    if completed {
        Ok(ShareResult::Shared { target_id: activity_type })
    } else {
        Ok(ShareResult::Cancelled)
    }
}

#[cfg(target_os = "ios")]
pub use uikit::IosShare;

#[cfg(target_os = "ios")]
mod uikit {
    use super::*;
    use crate::extensions::to_cg_rect;
    use crate::ferro_view::FerroView;
    use crate::storage::ios_storage_item::url_of;
    use block2::RcBlock;
    use ferroui_windowing_contracts::input::LocalBoxFuture;
    use ferroui_windowing_contracts::platform::{IShareImpl, ShareRequest, ShareUITheme};
    use ferroui_geometry::Rect;
    use ferroui_system::task::oneshot;
    use objc2::rc::{Retained, Weak};
    use objc2::runtime::{AnyObject, Bool};
    use objc2::MainThreadMarker;
    use objc2_foundation::{NSArray, NSData, NSError, NSString, NSURL};
    use objc2_ui_kit::{UIActivityViewController, UIImage, UIUserInterfaceStyle, UIViewController};
    use std::cell::RefCell;
    use std::rc::Rc;

    type Outcome = Result<ShareResult, ShareError>;

    fn error<T: 'static>(message: String) -> LocalBoxFuture<Result<T, ShareError>> {
        Box::pin(std::future::ready(Err(ShareError::Platform(message))))
    }

    /// The share sheet of a view.
    pub struct IosShare {
        view: Weak<FerroView>,
    }

    impl IosShare {
        /// The share sheet of `view`; nothing is created before it is shown.
        pub fn new(view: Weak<FerroView>) -> Rc<Self> {
            Rc::new(Self { view })
        }

        /// The controller to present from: the one on top of the root
        /// controller of the view's window.
        fn presenter(view: &FerroView) -> Option<Retained<UIViewController>> {
            let mut controller = view.window()?.rootViewController()?;
            while let Some(presented) = controller.presentedViewController() {
                if presented.isBeingDismissed() {
                    break;
                }
                controller = presented;
            }
            Some(controller)
        }

        /// The objects of the activity view for the items of `package`.
        fn activity_items(package: &DataPackage) -> Vec<Retained<AnyObject>> {
            let storage_items = package.storage_items();
            share_items(package)
                .into_iter()
                .filter_map(|item| -> Option<Retained<AnyObject>> {
                    match item {
                        ShareItem::Text(text) => Some(Retained::into_super(Retained::into_super(NSString::from_str(&text)))),
                        ShareItem::Url(url) => {
                            let url = NSURL::URLWithString(&NSString::from_str(&url))?;
                            Some(Retained::into_super(Retained::into_super(url)))
                        }
                        ShareItem::Image => {
                            let bytes = package.encoded_bitmap()?.ok()?;
                            let image = UIImage::imageWithData(&NSData::with_bytes(&bytes))?;
                            Some(Retained::into_super(Retained::into_super(image)))
                        }
                        ShareItem::StorageItem(index) => {
                            let item = storage_items.get(index)?;
                            let url = url_of(&**item).or_else(|| {
                                let path = item.path();
                                let url = path.as_url()?;
                                NSURL::URLWithString(&NSString::from_str(url.as_str()))
                            })?;
                            Some(Retained::into_super(Retained::into_super(url)))
                        }
                    }
                })
                .collect()
        }
    }

    impl IShareImpl for IosShare {
        fn show_share_ui(&self, request: ShareRequest) -> LocalBoxFuture<Outcome> {
            let Some(mtm) = MainThreadMarker::new() else {
                return error("The share sheet is shown from the main thread.".to_string());
            };
            let Some(view) = self.view.load() else {
                return error("The view is gone.".to_string());
            };
            let Some(presenter) = Self::presenter(&view) else {
                return error("The view is in no window with a root view controller.".to_string());
            };
            let items = Self::activity_items(&request.data);
            if items.is_empty() {
                return Box::pin(std::future::ready(Err(ShareError::NoData)));
            }

            let items = NSArray::from_retained_slice(&items);
            // SAFETY: the items are the objects the activity view takes (strings,
            // URLs, images), and there are no activities of the application.
            let controller = unsafe {
                UIActivityViewController::initWithActivityItems_applicationActivities(mtm.alloc(), &items, None)
            };

            let (sender, receiver) = oneshot::channel::<Outcome>();
            let sender = Rc::new(RefCell::new(Some(sender)));
            let handler = RcBlock::new(
                move |activity_type: *mut NSString, completed: Bool, _returned: *mut NSArray, error: *mut NSError| {
                    // SAFETY: UIKit passes the activity type and the error
                    // it has, or null, valid for the call.
                    let (activity_type, error) = unsafe {
                        (
                            activity_type.as_ref().map(|activity_type| activity_type.to_string()),
                            error.as_ref().map(|error| error.localizedDescription().to_string()),
                        )
                    };
                    let sender = sender.borrow_mut().take();
                    if let Some(sender) = sender {
                        let _ = sender.send(share_result(activity_type, completed.as_bool(), error));
                    }
                },
            );
            // SAFETY: the handler takes the four arguments of the completion
            // handler of the activity view, which copies it.
            unsafe { controller.setCompletionWithItemsHandler(RcBlock::as_ptr(&handler)) };

            match request.options.theme {
                ShareUITheme::Light => controller.setOverrideUserInterfaceStyle(UIUserInterfaceStyle::Light),
                ShareUITheme::Dark => controller.setOverrideUserInterfaceStyle(UIUserInterfaceStyle::Dark),
                ShareUITheme::Default => {}
            }

            // A popover on the iPad, at the selection or at the middle of the view.
            if let Some(popover) = controller.popoverPresentationController() {
                let bounds = view.bounds();
                let anchor = request.options.selection_rect.unwrap_or(Rect::new(
                    bounds.size.width / 2.0,
                    bounds.size.height / 2.0,
                    0.0,
                    0.0,
                ));
                popover.setSourceView(Some(&view));
                popover.setSourceRect(to_cg_rect(Rect::new(anchor.x, anchor.y, anchor.width.max(1.0), anchor.height.max(1.0))));
            }

            let controller: Retained<UIViewController> = Retained::into_super(controller);
            presenter.presentViewController_animated_completion(&controller, true, None);

            Box::pin(async move {
                // A sheet UIKit releases without calling its handler drops
                // the sender: that is a cancellation.
                receiver.await.unwrap_or(Ok(ShareResult::Cancelled))
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    #[test]
    fn the_items_are_the_text_the_links_and_the_image() {
        let package = DataPackage::new();
        assert!(share_items(&package).is_empty());
        package.set_text("Hello");
        package.set_web_link(Url::parse("https://example.com/").unwrap());
        assert_eq!(
            vec![ShareItem::Text("Hello".to_string()), ShareItem::Url("https://example.com/".to_string())],
            share_items(&package)
        );
    }

    #[test]
    fn empty_text_is_not_shared() {
        let package = DataPackage::new();
        package.set_text("");
        assert!(share_items(&package).is_empty());
    }

    #[test]
    fn the_completion_is_the_result() {
        assert_eq!(
            Ok(ShareResult::Shared { target_id: Some("com.apple.UIKit.activity.Mail".to_string()) }),
            share_result(Some("com.apple.UIKit.activity.Mail".to_string()), true, None)
        );
        assert_eq!(Ok(ShareResult::Cancelled), share_result(None, false, None));
        assert_eq!(Ok(ShareResult::Cancelled), share_result(Some("com.apple.UIKit.activity.Mail".to_string()), false, None));
        assert_eq!(Err(ShareError::Platform("failed".to_string())), share_result(None, false, Some("failed".to_string())));
    }
}
