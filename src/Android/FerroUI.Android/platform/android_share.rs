//! The Sharesheet of Android for `DataTransferManager` (#1847, docs/porting/
//! native-os-integration.md, section 3.6): `ACTION_SEND` or `ACTION_SEND_MULTIPLE` through
//! `Intent.createChooser` (`org.ferroui.android.FerroShare`), the text and the links as
//! `EXTRA_TEXT`, the title as `EXTRA_SUBJECT` and `EXTRA_TITLE`, the bitmap as a PNG file and local
//! files copied to the share folder of the cache and handed over as content URIs of
//! `FerroShareProvider` with a read permission (the preview reads them through `ClipData`), content
//! URIs of the storage API as they are. The chosen target comes back through the chooser. Created
//! on first use; an activity is needed to show the Sharesheet.

use ferroui_windowing_contracts::input::{DataPackage, LocalBoxFuture};
use ferroui_windowing_contracts::platform::{IShareImpl, ShareError, ShareRequest, ShareResult};
use ferroui_system::task::oneshot;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What the Sharesheet is given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ShareSpec {
    pub title: Option<String>,
    /// The text, then the web link and the application link that the text does not hold, one per
    /// line.
    pub text: Option<String>,
    /// The bitmap of the package, encoded as PNG.
    pub image_png: Option<Rc<[u8]>>,
    /// The URLs of the storage items (`file:` or `content:`).
    pub files: Vec<String>,
}

/// What the Sharesheet is given for a package.
pub(crate) fn share_spec(package: &DataPackage) -> Result<ShareSpec, ShareError> {
    let title = Some(package.properties().title()).filter(|title| !title.trim().is_empty());
    let mut lines: Vec<String> = Vec::new();
    if let Some(text) = package.text().filter(|text| !text.is_empty()) {
        lines.push(text);
    }
    for link in [package.web_link(), package.application_link()].into_iter().flatten() {
        let link = link.to_string();
        if !lines.iter().any(|line| line.contains(&link)) {
            lines.push(link);
        }
    }
    let text = (!lines.is_empty()).then(|| lines.join("\n"));
    let image_png = match package.encoded_bitmap() {
        None => None,
        Some(Ok(bytes)) => Some(bytes),
        Some(Err(error)) => return Err(ShareError::Platform(error.to_string())),
    };
    let files: Vec<String> = package
        .storage_items()
        .iter()
        .filter_map(|item| item.path().as_url().map(|url| url.to_string()))
        .filter(|url| url.starts_with("file:") || url.starts_with("content:"))
        .collect();
    if text.is_none() && image_png.is_none() && files.is_empty() {
        return Err(ShareError::NoData);
    }
    Ok(ShareSpec { title, text, image_png, files })
}

/// What `FerroShare` reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ShareOutcome {
    /// The target, as `ComponentName.flattenToString` (`package/activity`).
    Shared(Option<String>),
    Cancelled,
}

impl ShareOutcome {
    /// Reads the kind and the text of a `NativeCallback.invoke` of `FerroShare`.
    pub(crate) fn from_callback(kind: i32, text: Option<String>) -> Option<ShareOutcome> {
        match kind {
            1 => Some(Self::Shared(text.filter(|text| !text.is_empty()))),
            2 => Some(Self::Cancelled),
            _ => None,
        }
    }

    fn result(self) -> ShareResult {
        match self {
            Self::Shared(target_id) => ShareResult::Shared { target_id },
            Self::Cancelled => ShareResult::Cancelled,
        }
    }
}

/// The receiver of the outcome of a shown Sharesheet.
pub(crate) type ShareOutcomeHandler = Rc<dyn Fn(ShareOutcome)>;

/// What the share asks of the Java side.
pub(crate) trait IShareHost {
    /// Whether there is an activity to show the Sharesheet from.
    fn has_activity(&self) -> bool;
    /// Shows the Sharesheet; the message of the failure when it cannot.
    fn share(&self, spec: &ShareSpec, on_outcome: ShareOutcomeHandler) -> Result<(), String>;
}

type Completion = oneshot::Sender<Result<ShareResult, ShareError>>;

/// The share UI of an Android top level.
pub(crate) struct AndroidShare {
    host: Box<dyn IShareHost>,
    pending: RefCell<Option<Completion>>,
    /// The number of the running share: an outcome of an earlier one is not read.
    generation: Cell<u64>,
    this: Weak<AndroidShare>,
}

impl AndroidShare {
    pub(crate) fn new(host: Box<dyn IShareHost>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            host,
            pending: RefCell::new(None),
            generation: Cell::new(0),
            this: this.clone(),
        })
    }

    /// The outcome of the share numbered `generation`.
    pub(crate) fn finish(&self, generation: u64, outcome: ShareOutcome) {
        if generation != self.generation.get() {
            return;
        }
        self.generation.set(generation + 1);
        let pending = self.pending.borrow_mut().take();
        if let Some(pending) = pending {
            let _ = pending.send(Ok(outcome.result()));
        }
    }
}

impl IShareImpl for AndroidShare {
    fn is_supported(&self) -> bool {
        self.host.has_activity()
    }

    fn show_share_ui(&self, request: ShareRequest) -> LocalBoxFuture<Result<ShareResult, ShareError>> {
        if !self.host.has_activity() {
            return Box::pin(std::future::ready(Err(ShareError::NotSupported)));
        }
        let spec = match share_spec(&request.data) {
            Ok(spec) => spec,
            Err(error) => return Box::pin(std::future::ready(Err(error))),
        };
        // A share that still runs ends as cancelled (the Java side reports it too, too late).
        let previous = self.pending.borrow_mut().take();
        if let Some(previous) = previous {
            let _ = previous.send(Ok(ShareResult::Cancelled));
        }
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let (sender, receiver) = oneshot::channel();
        *self.pending.borrow_mut() = Some(sender);
        let this = self.this.clone();
        let handler: ShareOutcomeHandler = Rc::new(move |outcome| {
            if let Some(this) = this.upgrade() {
                this.finish(generation, outcome);
            }
        });
        if let Err(message) = self.host.share(&spec, handler) {
            self.generation.set(generation + 1);
            drop(self.pending.borrow_mut().take());
            return Box::pin(std::future::ready(Err(ShareError::Platform(message))));
        }
        // A share the platform loses (the top level goes away) ends as cancelled.
        Box::pin(async move { receiver.await.unwrap_or(Ok(ShareResult::Cancelled)) })
    }
}

#[cfg(target_os = "android")]
pub(crate) use imp::ActivityShareHost;

#[cfg(target_os = "android")]
mod imp {
    use super::{IShareHost, ShareOutcome, ShareOutcomeHandler, ShareSpec};
    use crate::interop::java::{
        call_static_object, is_instance_of, new_byte_array, new_string_array, string_of, JavaClass, JavaObject,
        JavaRef, JavaValue,
    };
    use crate::interop::java_callback::JavaCallback;
    use std::cell::RefCell;

    const FERRO_SHARE: &str = "org/ferroui/android/FerroShare";

    /// The Sharesheet of the activity of a top level.
    pub(crate) struct ActivityShareHost {
        context: JavaObject,
        /// The callback of the running share, kept until the next one.
        callback: RefCell<Option<JavaCallback>>,
    }

    impl ActivityShareHost {
        pub(crate) fn new(context: JavaObject) -> Self {
            Self { context, callback: RefCell::new(None) }
        }
    }

    impl IShareHost for ActivityShareHost {
        fn has_activity(&self) -> bool {
            is_instance_of(&self.context, "android/app/Activity")
        }

        fn share(&self, spec: &ShareSpec, on_outcome: ShareOutcomeHandler) -> Result<(), String> {
            let callback = JavaCallback::new(move |args| {
                if let Some(outcome) = ShareOutcome::from_callback(args.kind, args.first_text) {
                    on_outcome(outcome);
                }
                true
            });
            let handle = callback.handle();
            let previous = self.callback.borrow_mut().replace(callback);
            drop(previous);
            let png = spec.image_png.as_ref().map(|bytes| new_byte_array(bytes));
            let files = new_string_array(&spec.files);
            // A function, not a closure: the value borrows the text it is given.
            fn string(text: &Option<String>) -> JavaValue<'_> {
                match text {
                    Some(text) => JavaValue::String(text),
                    None => JavaValue::Object(None),
                }
            }
            let error = call_static_object(
                &JavaClass::find(FERRO_SHARE),
                "share",
                concat!(
                    "(Landroid/app/Activity;JLjava/lang/String;Ljava/lang/String;[B[Ljava/lang/String;)",
                    "Ljava/lang/String;"
                ),
                &[
                    JavaValue::Object(Some(&self.context)),
                    JavaValue::Long(handle),
                    string(&spec.title),
                    string(&spec.text),
                    JavaValue::Object(png.as_ref().map(|png| png as &dyn JavaRef)),
                    JavaValue::Object(Some(&files)),
                ],
            );
            match error {
                Some(error) => Err(string_of(&error)),
                None => Ok(()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no share UI.
    use super::*;
    use ferroui_windowing_contracts::platform::ShareUIOptions;
    use std::task::{Context, Poll, Waker};
    use url::Url;

    #[derive(Default)]
    struct HostState {
        no_activity: Cell<bool>,
        fail: RefCell<Option<String>>,
        shared: RefCell<Vec<ShareSpec>>,
        handler: RefCell<Option<ShareOutcomeHandler>>,
    }

    struct Host(Rc<HostState>);

    impl IShareHost for Host {
        fn has_activity(&self) -> bool {
            !self.0.no_activity.get()
        }
        fn share(&self, spec: &ShareSpec, on_outcome: ShareOutcomeHandler) -> Result<(), String> {
            self.0.shared.borrow_mut().push(spec.clone());
            *self.0.handler.borrow_mut() = Some(on_outcome);
            match self.0.fail.borrow().clone() {
                Some(message) => Err(message),
                None => Ok(()),
            }
        }
    }

    impl HostState {
        fn report(&self, outcome: ShareOutcome) {
            let handler = self.handler.borrow().clone().expect("a share was shown");
            handler(outcome);
        }
    }

    fn share() -> (Rc<AndroidShare>, Rc<HostState>) {
        let state = Rc::new(HostState::default());
        (AndroidShare::new(Box::new(Host(state.clone()))), state)
    }

    fn poll<T>(future: &mut LocalBoxFuture<T>) -> Option<T> {
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => Some(value),
            Poll::Pending => None,
        }
    }

    fn request(package: Rc<DataPackage>) -> ShareRequest {
        ShareRequest { data: package, options: ShareUIOptions::default() }
    }

    fn text_package() -> Rc<DataPackage> {
        let package = DataPackage::new();
        package.properties().set_title("Release notes");
        package.set_text("Read the release notes");
        package.set_web_link(Url::parse("https://example.com/notes").unwrap());
        package
    }

    #[test]
    fn the_text_and_the_links_are_one_text_and_the_title_is_the_subject() {
        let spec = share_spec(&text_package()).unwrap();
        assert_eq!(spec.title.as_deref(), Some("Release notes"));
        assert_eq!(spec.text.as_deref(), Some("Read the release notes\nhttps://example.com/notes"));
        assert_eq!(spec.image_png, None);
        assert!(spec.files.is_empty());

        // A link the text holds is not repeated.
        let package = DataPackage::new();
        package.set_text("See https://example.com/notes");
        package.set_web_link(Url::parse("https://example.com/notes").unwrap());
        assert_eq!(share_spec(&package).unwrap().text.as_deref(), Some("See https://example.com/notes"));
        assert_eq!(share_spec(&package).unwrap().title, None);
    }

    #[test]
    fn an_empty_package_has_no_data() {
        assert_eq!(share_spec(&DataPackage::new()), Err(ShareError::NoData));
    }

    #[test]
    fn the_chosen_target_is_the_result() {
        let (share, state) = share();
        assert!(share.is_supported());
        let mut future = share.show_share_ui(request(text_package()));
        assert_eq!(poll(&mut future), None);
        assert_eq!(state.shared.borrow().len(), 1);

        state.report(ShareOutcome::Shared(Some("com.example.mail/.Compose".into())));
        assert_eq!(
            poll(&mut future),
            Some(Ok(ShareResult::Shared { target_id: Some("com.example.mail/.Compose".into()) }))
        );
        // The cancellation the Java side may report later is not read.
        state.report(ShareOutcome::Cancelled);
    }

    #[test]
    fn a_closed_sharesheet_is_cancelled_and_a_new_share_cancels_the_running_one() {
        let (share, state) = share();
        let mut first = share.show_share_ui(request(text_package()));
        let first_handler = state.handler.borrow().clone().unwrap();
        let mut second = share.show_share_ui(request(text_package()));
        assert_eq!(poll(&mut first), Some(Ok(ShareResult::Cancelled)));

        first_handler(ShareOutcome::Shared(None));
        assert_eq!(poll(&mut second), None);
        state.report(ShareOutcome::Cancelled);
        assert_eq!(poll(&mut second), Some(Ok(ShareResult::Cancelled)));
    }

    #[test]
    fn failures_and_a_top_level_without_an_activity() {
        let (share, state) = share();
        *state.fail.borrow_mut() = Some("No activity handles the share.".into());
        let mut future = share.show_share_ui(request(text_package()));
        let failed = Some(Err(ShareError::Platform("No activity handles the share.".into())));
        assert_eq!(poll(&mut future), failed);

        let mut empty = share.show_share_ui(request(DataPackage::new()));
        assert_eq!(poll(&mut empty), Some(Err(ShareError::NoData)));

        state.no_activity.set(true);
        assert!(!share.is_supported());
        let mut unsupported = share.show_share_ui(request(text_package()));
        assert_eq!(poll(&mut unsupported), Some(Err(ShareError::NotSupported)));
    }

    #[test]
    fn a_share_the_platform_loses_is_cancelled() {
        let (share, _state) = share();
        let mut future = share.show_share_ui(request(text_package()));
        drop(share);
        assert_eq!(poll(&mut future), Some(Ok(ShareResult::Cancelled)));
    }

    #[test]
    fn the_outcomes_of_the_java_side_are_read() {
        let shared = Some(ShareOutcome::Shared(Some("a/.B".into())));
        assert_eq!(ShareOutcome::from_callback(1, Some("a/.B".into())), shared);
        assert_eq!(ShareOutcome::from_callback(1, Some(String::new())), Some(ShareOutcome::Shared(None)));
        assert_eq!(ShareOutcome::from_callback(2, None), Some(ShareOutcome::Cancelled));
        assert_eq!(ShareOutcome::from_callback(0, None), None);
    }
}
