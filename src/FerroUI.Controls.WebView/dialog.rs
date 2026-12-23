//! A web dialog (a window with a web view, for popups and sign-in flows) and the web
//! authentication broker on it (OAuth and interactive sign-in), as NativeWebView has them.
//!
//! The dialog is a FerroUI window, so it exists wherever the platform has windows (the desktop);
//! on a platform without windows the broker reports that it is not supported. The broker shows
//! the address of the provider and completes when the page goes to the callback address, without
//! loading it.

use crate::engine::CoreWebView2WebErrorStatus;
use crate::event_args::{NavigationCompletedEventArgs, NavigationStartingEventArgs};
use crate::web_view2::WebView2;
use ferroui_base::reactive::Subscription;
use ferroui_base::Ref;
use ferroui_controls::{Control, Window};
use ferroui_system::task::{Shared, SharedSender};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A window with a web view (NativeWebView's web dialog): for the popups of a page and for
/// flows that need their own window.
pub struct WebDialog {
    window: Ref<Window>,
    view: Ref<WebView2>,
}

impl WebDialog {
    /// A dialog of `width` by `height` with `title`, not shown yet.
    pub fn new(title: &str, width: f64, height: f64) -> Rc<Self> {
        let window = Window::new();
        window.set_title(Some(title.to_owned()));
        window.set_width(width);
        window.set_height(height);
        let view = WebView2::new();
        window.set_content(Some(Control::boxed(view.clone())));
        Rc::new(Self { window, view })
    }

    /// The window of the dialog.
    pub fn window(&self) -> &Ref<Window> {
        &self.window
    }

    /// The web view of the dialog.
    pub fn web_view(&self) -> &Ref<WebView2> {
        &self.view
    }

    /// Shows the dialog at `uri`.
    pub fn show(&self, uri: &str) {
        self.view.navigate(uri);
        self.window.show();
    }

    /// Closes the dialog.
    pub fn close(&self) {
        self.window.close();
    }

    /// Runs `handler` when the dialog closes. Dropping the subscription removes it.
    pub fn closed(&self, handler: impl Fn() + 'static) -> Subscription {
        self.window.closed(handler)
    }
}

/// How a web authentication ended (`WebAuthenticationStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebAuthenticationStatus {
    /// The page went to the callback address; the response data is that address.
    Success,
    /// The user closed the dialog first.
    UserCancel,
    /// A navigation failed, or the web engine could not start.
    ErrorHttp,
}

/// The result of a web authentication (`WebAuthenticationResult`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebAuthenticationResult {
    pub response_status: WebAuthenticationStatus,
    /// The callback address with its query and fragment, on success.
    pub response_data: String,
    /// What failed, on `ErrorHttp`.
    pub response_error_detail: Option<String>,
}

impl WebAuthenticationResult {
    fn cancel() -> Self {
        Self {
            response_status: WebAuthenticationStatus::UserCancel,
            response_data: String::new(),
            response_error_detail: None,
        }
    }

    fn error(detail: String) -> Self {
        Self {
            response_status: WebAuthenticationStatus::ErrorHttp,
            response_data: String::new(),
            response_error_detail: Some(detail),
        }
    }
}

/// Signs in through a web page (`WebAuthenticationBroker`): OAuth and the other interactive
/// flows that end at a callback address.
pub struct WebAuthenticationBroker;

/// A flow in progress on a web view: its end, which is sent once, and the handlers it added.
struct Flow {
    view: ferroui_base::WeakRef<WebView2>,
    sender: RefCell<Option<SharedSender<WebAuthenticationResult>>>,
    tokens: Cell<(u64, u64, u64)>,
    close: RefCell<Option<Box<dyn Fn()>>>,
}

impl Flow {
    fn finish(self: &Rc<Self>, result: WebAuthenticationResult) {
        let sender = self.sender.borrow_mut().take();
        let Some(sender) = sender else {
            return;
        };
        FLOWS.with(|flows| flows.borrow_mut().retain(|flow| !Rc::ptr_eq(flow, self)));
        if let Some(view) = self.view.upgrade() {
            let (starting, completed, initialized) = self.tokens.get();
            view.navigation_starting().remove(starting);
            view.navigation_completed().remove(completed);
            view.core_web_view2_initialized().remove(initialized);
        }
        sender.send(result);
        let close = self.close.borrow_mut().take();
        if let Some(close) = close {
            close();
        }
    }
}

ferroui_base::ferro_thread_local! {
    /// The flows in progress, so that closing the window of a web view cancels its flow.
    static FLOWS: RefCell<Vec<Rc<Flow>>> = const { RefCell::new(Vec::new()) };
}

/// Whether `uri` is at the callback address: the same address, or below it, ignoring the case of
/// the scheme and the host.
pub(crate) fn is_callback(uri: &str, callback: &str) -> bool {
    let normalize = |text: &str| -> String {
        match text.split_once("://") {
            Some((scheme, rest)) => {
                let (host, path) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
                let (host, tail) = match host.find(['?', '#']) {
                    Some(at) => (&host[..at], &host[at..]),
                    None => (host, ""),
                };
                format!(
                    "{}://{}{}/{}",
                    scheme.to_ascii_lowercase(),
                    host.to_ascii_lowercase(),
                    tail,
                    path
                )
            }
            None => text.to_owned(),
        }
    };
    let uri = normalize(uri);
    let base = normalize(callback);
    let base = base.trim_end_matches('/');
    let uri_trimmed = uri.trim_end_matches('/');
    uri_trimmed == base
        || uri.starts_with(&format!("{base}/"))
        || uri.starts_with(&format!("{base}?"))
        || uri.starts_with(&format!("{base}#"))
}

impl WebAuthenticationBroker {
    /// Opens a web dialog at `request_uri` and ends when the page goes to an address at
    /// `callback_uri` (that navigation is canceled, so the callback is never loaded), when the
    /// user closes the dialog, or when a navigation fails.
    pub fn authenticate_async(
        request_uri: &str,
        callback_uri: &str,
    ) -> Shared<WebAuthenticationResult> {
        let dialog = WebDialog::new("Sign in", 480.0, 640.0);
        let close = {
            let dialog = dialog.clone();
            Box::new(move || dialog.close())
        };
        let task = Self::authenticate_with(dialog.web_view(), callback_uri, close);
        // Closing the window before the callback is the user's cancel.
        let view = dialog.web_view().downgrade();
        dialog
            .closed(move || {
                if let Some(view) = view.upgrade() {
                    Self::cancel(&view);
                }
            })
            .detach();
        dialog.show(request_uri);
        task
    }

    /// The flow on an existing web view: `close` is called once the flow has ended. Used by
    /// [`authenticate_async`](Self::authenticate_async), and by an application that shows the
    /// web view in a window of its own (it calls [`cancel`](Self::cancel) when that closes).
    pub fn authenticate_with(
        view: &Ref<WebView2>,
        callback_uri: &str,
        close: Box<dyn Fn()>,
    ) -> Shared<WebAuthenticationResult> {
        let (sender, task) = Shared::channel();
        let flow = Rc::new(Flow {
            view: view.downgrade(),
            sender: RefCell::new(Some(sender)),
            tokens: Cell::new((0, 0, 0)),
            close: RefCell::new(Some(close)),
        });
        let callback = callback_uri.to_owned();
        let weak = Rc::downgrade(&flow);
        let starting =
            view.navigation_starting()
                .add(Rc::new(move |args: &NavigationStartingEventArgs| {
                    if is_callback(&args.uri, &callback) {
                        args.set_cancel(true);
                        if let Some(flow) = weak.upgrade() {
                            flow.finish(WebAuthenticationResult {
                                response_status: WebAuthenticationStatus::Success,
                                response_data: args.uri.clone(),
                                response_error_detail: None,
                            });
                        }
                    }
                }));
        let weak = Rc::downgrade(&flow);
        let completed =
            view.navigation_completed()
                .add(Rc::new(move |args: &NavigationCompletedEventArgs| {
                    if !args.is_success
                        && args.web_error_status != CoreWebView2WebErrorStatus::OperationCanceled
                    {
                        if let Some(flow) = weak.upgrade() {
                            flow.finish(WebAuthenticationResult::error(format!(
                                "{:?}",
                                args.web_error_status
                            )));
                        }
                    }
                }));
        let weak = Rc::downgrade(&flow);
        let initialized = view.core_web_view2_initialized().add(Rc::new(
            move |args: &crate::CoreWebView2InitializedEventArgs| {
                if let (Some(error), Some(flow)) = (&args.exception, weak.upgrade()) {
                    flow.finish(WebAuthenticationResult::error(error.to_string()));
                }
            },
        ));
        flow.tokens.set((starting, completed, initialized));
        FLOWS.with(|flows| flows.borrow_mut().push(flow));
        task
    }

    /// Whether the platform has a sign-in session of its own for
    /// [`authenticate_with_system_session_async`](Self::authenticate_with_system_session_async):
    /// `ASWebAuthenticationSession` on macOS and iOS, a Custom Tab on Android, a popup window in
    /// the browser.
    pub fn is_system_session_available() -> bool {
        crate::engines::has_system_authentication()
    }

    /// Signs in through the platform's own session (the system browser with its saved sign-ins,
    /// which the application cannot read), and on a platform without one through
    /// [`authenticate_async`](Self::authenticate_async).
    ///
    /// - macOS and iOS: `ASWebAuthenticationSession`. A callback with a scheme of its own is
    ///   caught by the session; an `https` callback needs macOS 14.4 or iOS 17.4 and an
    ///   associated domain of the application.
    /// - Android: a Custom Tab. The callback comes back as an activation of the application, so
    ///   its activity declares an intent filter for the callback address; returning to the
    ///   application without it is the user's cancel.
    /// - Browser: a popup window; the callback is an address of the application's own origin,
    ///   where the popup can be read again.
    pub fn authenticate_with_system_session_async(
        request_uri: &str,
        callback_uri: &str,
    ) -> Shared<WebAuthenticationResult> {
        use crate::engines::SystemAuthenticationOutcome as Outcome;
        let (sender, task) = Shared::channel();
        let sender = Rc::new(RefCell::new(Some(sender)));
        let answer = sender.clone();
        let started = crate::engines::authenticate_in_system_session(
            request_uri,
            callback_uri,
            Box::new(move |outcome| {
                let Some(sender) = answer.borrow_mut().take() else {
                    return;
                };
                sender.send(match outcome {
                    Outcome::Callback(uri) => WebAuthenticationResult {
                        response_status: WebAuthenticationStatus::Success,
                        response_data: uri,
                        response_error_detail: None,
                    },
                    Outcome::Canceled => WebAuthenticationResult::cancel(),
                    Outcome::Failed(detail) => WebAuthenticationResult::error(detail),
                });
            }),
        );
        if started.is_err() {
            let sender = sender.borrow_mut().take();
            if let Some(sender) = sender {
                let fallback = Self::authenticate_async(request_uri, callback_uri);
                // Dropping the handle lets the task run on.
                drop(
                    ferroui_base::threading::Dispatcher::ui_thread().spawn_local(async move {
                        sender.send(
                            fallback
                                .await
                                .unwrap_or_else(|_| WebAuthenticationResult::cancel()),
                        );
                    }),
                );
            }
        }
        task
    }

    /// Ends the flow of `view`, if one is in progress, as canceled by the user.
    pub fn cancel(view: &Ref<WebView2>) {
        let target = view.downgrade();
        let flow = FLOWS.with(|flows| {
            flows
                .borrow()
                .iter()
                .find(|flow| flow.view.ptr_eq(&target))
                .cloned()
        });
        if let Some(flow) = flow {
            flow.finish(WebAuthenticationResult::cancel());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_callback;

    #[test]
    fn callback_addresses_match_below_the_callback_only() {
        let callback = "https://app.example/auth/done";
        assert!(is_callback(
            "https://app.example/auth/done?code=1",
            callback
        ));
        assert!(is_callback(
            "HTTPS://APP.EXAMPLE/auth/done#token=2",
            callback
        ));
        assert!(is_callback("https://app.example/auth/done/", callback));
        assert!(!is_callback("https://app.example/auth/doneX", callback));
        assert!(!is_callback("https://evil.example/auth/done", callback));
        assert!(is_callback("myapp://callback?x=1", "myapp://callback"));
        assert!(!is_callback("https://app.example/other", callback));
    }
}
