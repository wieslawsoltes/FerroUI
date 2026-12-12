//! `DataTransferManager`: sharing through the share UI of the platform (WinUI's
//! `DataTransferManager`, docs/porting/native-os-integration.md, #1846).
//!
//! The application asks for the share UI with [`DataTransferManager::show_share_ui`]; the manager
//! raises `DataRequested`, whose handlers fill the [`DataPackage`] of the request, and hands the
//! package to the share UI of the platform ([`IShareImpl`], an optional feature of the platform
//! implementation of the top level). The platform lists the targets; the result is a future.

use crate::TopLevel;
use ferroui_base::input::{DataPackage, LocalBoxFuture};
use ferroui_base::platform::{IOptionalFeatureProvider, IShareImpl, ShareError, ShareRequest, ShareResult, ShareUIOptions};
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{ferro_properties, ferro_property, ferro_static_type, AttachedProperty, FerroProperty, Rect, Visual, WeakRef};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::task::{Context, Poll, Waker};

/// The handler of `DataRequested`.
type DataRequestedHandler = dyn Fn(&DataTransferManager, &DataRequestedEventArgs);

/// Shares data through the share UI of the platform: the Sharesheet of Android, the activity
/// view of iOS, the sharing service picker of macOS, the share UI of Windows and `navigator.share`
/// in the browser (WinUI's `DataTransferManager`).
///
/// There is one manager for each top level ([`for_top_level`](Self::for_top_level)), created on
/// first use. Where the platform has no share UI, [`is_supported`](Self::is_supported) is `false`
/// and an application that wants to share shows its own list of targets.
pub struct DataTransferManager {
    top_level: WeakRef<TopLevel>,
    data_requested: HandlerList<DataRequestedHandler>,
}

ferro_static_type!(DataTransferManager);

ferro_properties! { impl DataTransferManager {
    ferro_property!(
        /// Holds the manager of a top level, created by `for_top_level`.
        pub(crate) fn private_manager_property() -> AttachedProperty<Option<Rc<DataTransferManager>>> {
            FerroProperty::register_attached::<DataTransferManager, TopLevel, _>("PrivateManager", None)
        }
    );
}}

impl DataTransferManager {
    /// The manager of `top_level` (WinUI's `GetForWindow`): the same manager on every call.
    pub fn for_top_level(top_level: &TopLevel) -> Rc<DataTransferManager> {
        if let Some(manager) = top_level.get_value(Self::private_manager_property()) {
            return manager;
        }
        let manager = Rc::new(DataTransferManager {
            top_level: top_level.to_ref().downgrade(),
            data_requested: HandlerList::new(),
        });
        top_level.set_value(Self::private_manager_property(), Some(manager.clone()));
        manager
    }

    /// Whether the top level has the share UI of the platform (WinUI's `IsSupported`).
    pub fn is_supported(&self) -> bool {
        self.share_impl().is_some()
    }

    /// Occurs when the share UI asks for the data to share (WinUI's `DataRequested`): the handler
    /// fills [`DataRequest::data`], or fails the request. A handler that needs time takes a
    /// [`DataRequestDeferral`]. Dropping the returned guard removes the handler.
    pub fn data_requested(
        self: &Rc<Self>,
        handler: impl Fn(&DataTransferManager, &DataRequestedEventArgs) + 'static,
    ) -> Subscription {
        let token = self.data_requested.add(Rc::new(handler));
        let weak: Weak<DataTransferManager> = Rc::downgrade(self);
        Subscription::new(Disposable::create(move || {
            if let Some(manager) = weak.upgrade() {
                manager.data_requested.remove(token);
            }
        }))
    }

    /// Shows the share UI of the platform (WinUI's `ShowShareUI`): raises `DataRequested` now
    /// and shows the share UI with the data of its request. Resolves to how the share ended:
    /// shared (with the target where the platform tells) or cancelled.
    ///
    /// Fails without raising `DataRequested` when the platform has no share UI, and with the
    /// text of the handler when a handler fails the request, or when the handlers put no data in
    /// the package. Without a deferral the share UI is asked for within this call, inside the
    /// user's gesture, which the browser needs; with one, once the last deferral completes.
    pub fn show_share_ui(&self, options: ShareUIOptions) -> LocalBoxFuture<Result<ShareResult, ShareError>> {
        let Some(share) = self.share_impl() else {
            return Box::pin(std::future::ready(Err(ShareError::NotSupported)));
        };

        let request = Rc::new(DataRequest::new());
        let e = DataRequestedEventArgs { request: request.clone() };
        for (_, handler) in self.data_requested.snapshot().iter() {
            handler(self, &e);
        }
        drop(e);

        if request.deferrals.pending.get() == 0 {
            return match request.share_request(options) {
                Ok(share_request) => share.show_share_ui(share_request),
                Err(error) => Box::pin(std::future::ready(Err(error))),
            };
        }
        Box::pin(async move {
            DeferralsCompleted(request.deferrals.clone()).await;
            let share_request = request.share_request(options)?;
            share.show_share_ui(share_request).await
        })
    }

    /// The bounds of `element` in device-independent pixels of its top level, for
    /// [`ShareUIOptions::selection_rect`]: the share UI then points at the element.
    pub fn selection_rect_of(element: &Visual) -> Option<Rect> {
        let top_level = TopLevel::get_top_level(Some(element))?;
        let transform = element.transform_to_visual(&top_level)?;
        Some(Rect::from_size(element.bounds().size()).transform_to_aabb(transform))
    }

    /// The share UI of the platform of the top level, when it has one that can be shown.
    fn share_impl(&self) -> Option<Rc<dyn IShareImpl>> {
        let top_level = self.top_level.upgrade()?;
        let platform = top_level.platform_impl()?;
        let provider: &dyn IOptionalFeatureProvider = &*platform;
        provider.try_get::<dyn IShareImpl>().filter(|share| share.is_supported())
    }
}

/// A manager is equal to itself only: the value of the property that holds it.
impl PartialEq for DataTransferManager {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl std::fmt::Debug for DataTransferManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataTransferManager").field("data_requested", &self.data_requested.len()).finish()
    }
}

/// The arguments of `DataRequested` (WinUI's `DataRequestedEventArgs`).
pub struct DataRequestedEventArgs {
    request: Rc<DataRequest>,
}

impl DataRequestedEventArgs {
    /// The request to fill.
    pub fn request(&self) -> &DataRequest {
        &self.request
    }
}

/// The deferrals of a request that are not completed yet.
#[derive(Default)]
struct Deferrals {
    pending: Cell<usize>,
    waker: RefCell<Option<Waker>>,
}

/// A request for the data to share (WinUI's `DataRequest`).
pub struct DataRequest {
    data: RefCell<Rc<DataPackage>>,
    failure: RefCell<Option<String>>,
    deferrals: Rc<Deferrals>,
}

impl DataRequest {
    fn new() -> DataRequest {
        DataRequest { data: RefCell::new(DataPackage::new()), failure: RefCell::new(None), deferrals: Rc::default() }
    }

    /// The package to fill; an empty one at first.
    pub fn data(&self) -> Rc<DataPackage> {
        self.data.borrow().clone()
    }

    /// Replaces the package with one the application made.
    pub fn set_data(&self, value: Rc<DataPackage>) {
        drop(self.data.replace(value));
    }

    /// Fails the request: nothing is shared, and the share ends with [`ShareError::Failed`] and
    /// this text for the user (WinUI's `FailWithDisplayText`).
    pub fn fail_with_display_text(&self, value: &str) {
        *self.failure.borrow_mut() = Some(value.to_owned());
    }

    /// Defers the share until the returned deferral completes, for a handler that fills the
    /// package asynchronously (WinUI's `GetDeferral`).
    pub fn get_deferral(&self) -> DataRequestDeferral {
        self.deferrals.pending.set(self.deferrals.pending.get() + 1);
        DataRequestDeferral { deferrals: self.deferrals.clone() }
    }

    /// What the share UI is asked to show, or why the request fails.
    fn share_request(&self, options: ShareUIOptions) -> Result<ShareRequest, ShareError> {
        if let Some(text) = self.failure.borrow().clone() {
            return Err(ShareError::Failed(text));
        }
        let data = self.data();
        if data.is_empty() {
            return Err(ShareError::NoData);
        }
        Ok(ShareRequest { data, options })
    }
}

impl std::fmt::Debug for DataRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataRequest")
            .field("data", &self.data.borrow())
            .field("failure", &self.failure.borrow())
            .field("pending_deferrals", &self.deferrals.pending.get())
            .finish()
    }
}

/// Holds back the share of a request until it completes (WinUI's `DataRequestDeferral`). Dropping
/// the deferral completes it too.
pub struct DataRequestDeferral {
    deferrals: Rc<Deferrals>,
}

impl DataRequestDeferral {
    /// Tells that the handler filled the package (WinUI's `Complete`).
    pub fn complete(self) {
        drop(self);
    }
}

impl Drop for DataRequestDeferral {
    fn drop(&mut self) {
        let pending = self.deferrals.pending.get() - 1;
        self.deferrals.pending.set(pending);
        if pending == 0 {
            let waker = self.deferrals.waker.borrow_mut().take();
            if let Some(waker) = waker {
                waker.wake();
            }
        }
    }
}

/// Resolves once every deferral of a request has completed.
struct DeferralsCompleted(Rc<Deferrals>);

impl Future for DeferralsCompleted {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0.pending.get() == 0 {
            return Poll::Ready(());
        }
        *self.0.waker.borrow_mut() = Some(cx.waker().clone());
        Poll::Pending
    }
}
