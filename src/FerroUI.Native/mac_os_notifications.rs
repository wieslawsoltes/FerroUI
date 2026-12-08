//! The notification service of macOS (#1868, docs/porting/native-os-integration.md, section
//! 3.10): the notification center of the application (`UNUserNotificationCenter`) through the
//! optional native interface `IFrnNotifications` of the platform settings (FrnNotifications.mm).
//! The service is created on first use, and the native side loads UserNotifications then, so an
//! application that shows no notification loads nothing of it. The notification center needs an
//! application bundle (a signed one to be allowed to notify); without one the service reports
//! `Unsupported`.
//!
//! A notification of the framework becomes a notification request: its first line of text is the
//! title, the other lines the body, the attribution text the subtitle, its group the thread of the
//! notification center. Its arguments and those of its buttons are kept in the request and given
//! back on activation; a button with a text box is a reply button with a text field. A tagged
//! notification has an identifier made of its tag and group, so showing another with them
//! replaces it, as on Windows.

use crate::frn_string::to_c_string;
use crate::interop::*;
use ferroui_controls::app_notifications::{
    AppNotification, AppNotificationActivatedEventArgs, AppNotificationButtonStyle, AppNotificationError,
    AppNotificationScenario, AppNotificationSetting,
};
use ferroui_controls::platform::{AppNotificationRemoval, INotificationImpl};
use ferroui_microcom::ComPtr;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CStr;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// A button of a native notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeNotificationButton {
    pub(crate) title: String,
    pub(crate) argument: String,
    /// `FrnNotificationButtonFlags`.
    pub(crate) flags: i32,
    /// The text box of a reply button: its id and placeholder.
    pub(crate) input: Option<(String, Option<String>)>,
}

/// A notification request of the notification center.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeNotification {
    pub(crate) identifier: String,
    pub(crate) title: String,
    pub(crate) subtitle: Option<String>,
    pub(crate) body: String,
    pub(crate) argument: String,
    pub(crate) tag: Option<String>,
    pub(crate) group: Option<String>,
    /// `FrnNotificationFlags`.
    pub(crate) flags: i32,
    pub(crate) buttons: Vec<NativeNotificationButton>,
    /// The paths of the images of the local file system (the hero image, then the inline one).
    pub(crate) attachments: Vec<String>,
}

fn escape(text: &str) -> String {
    text.replace('%', "%25").replace('/', "%2F")
}

/// The identifier of a request: one per tag and group for a tagged notification, so that showing
/// another replaces it, else one per notification of this run of the application (`session`).
pub(crate) fn request_identifier(notification: &AppNotification, session: &str) -> String {
    match notification.tag() {
        Some(tag) => format!("ferroui.tag/{}/{}", escape(notification.group().unwrap_or("")), escape(tag)),
        None => format!("ferroui.{session}.{}", notification.id()),
    }
}

/// The request of `notification`.
pub(crate) fn native_notification(notification: &AppNotification, session: &str) -> NativeNotification {
    let mut flags = FrnNotificationFlags::FrnNotificationFlagsNone.0;
    if notification.is_audio_muted() {
        flags |= FrnNotificationFlags::FrnNotificationFlagsMuted.0;
    }
    if matches!(
        notification.scenario(),
        AppNotificationScenario::Alarm | AppNotificationScenario::IncomingCall | AppNotificationScenario::Urgent
    ) {
        flags |= FrnNotificationFlags::FrnNotificationFlagsTimeSensitive.0;
    }
    if notification.suppress_display() {
        flags |= FrnNotificationFlags::FrnNotificationFlagsPassive.0;
    }

    let buttons = notification
        .buttons()
        .iter()
        .map(|button| {
            let mut flags = FrnNotificationButtonFlags::FrnNotificationButtonFlagsNone.0;
            if button.button_style() == AppNotificationButtonStyle::Critical {
                flags |= FrnNotificationButtonFlags::FrnNotificationButtonFlagsDestructive.0;
            }
            let input = button.input_id().map(|id| {
                flags |= FrnNotificationButtonFlags::FrnNotificationButtonFlagsTextInput.0;
                let placeholder = notification
                    .text_boxes()
                    .iter()
                    .find(|text_box| text_box.id == id)
                    .and_then(|text_box| text_box.place_holder_text.clone());
                (id.to_owned(), placeholder)
            });
            NativeNotificationButton { title: button.content().to_owned(), argument: button.argument(), flags, input }
        })
        .collect();

    let attachments = [notification.hero_image(), notification.inline_image()]
        .into_iter()
        .flatten()
        .filter(|image| image.uri().scheme() == "file")
        .map(|image| image.uri().local_path())
        .collect();

    let text = notification.text();
    NativeNotification {
        identifier: request_identifier(notification, session),
        title: text.first().cloned().unwrap_or_default(),
        subtitle: notification.attribution_text().map(str::to_owned),
        body: text.iter().skip(1).cloned().collect::<Vec<_>>().join("\n"),
        argument: notification.argument(),
        tag: notification.tag().map(str::to_owned),
        group: notification.group().map(str::to_owned),
        flags,
        buttons,
        attachments,
    }
}

/// The setting of an authorization status of the notification center (`UNAuthorizationStatus`),
/// -1 without a notification center.
pub(crate) fn setting_of(status: i32) -> AppNotificationSetting {
    match status {
        0 => AppNotificationSetting::NotDetermined,
        1 => AppNotificationSetting::DisabledForUser,
        // Authorized, provisional, ephemeral.
        2..=4 => AppNotificationSetting::Enabled,
        _ => AppNotificationSetting::Unsupported,
    }
}

/// What the service asks of the native notification center.
pub(crate) trait INativeNotifications {
    fn is_available(&self) -> bool;
    /// Delivers the activations to `activated` (the argument, the text box id and its text).
    fn register(&self, activated: Rc<dyn Fn(String, Option<String>, Option<String>)>) -> bool;
    fn unregister(&self);
    fn authorization(&self) -> i32;
    /// Asks for permission; `completed` runs with the answer on the UI thread.
    fn request_permission(&self, completed: Box<dyn FnOnce(bool)>) -> bool;
    fn show(&self, notification: &NativeNotification) -> Result<(), String>;
    /// Removes by identifier, by tag and group (`None` matches any), or all.
    fn remove(&self, identifier: Option<&str>, tag: Option<&str>, group: Option<&str>, all: bool) -> bool;
}

/// The notification service of macOS.
pub(crate) struct MacNotifications {
    native: Box<dyn INativeNotifications>,
    /// The identifier of this run of the application, in the identifiers of untagged requests.
    session: String,
    /// The identifiers of the requests of the notifications shown, by their id.
    shown: RefCell<HashMap<u32, String>>,
}

impl MacNotifications {
    pub(crate) fn new(native: Box<dyn INativeNotifications>, session: String) -> Self {
        Self { native, session, shown: RefCell::new(HashMap::new()) }
    }

    /// The service over the native notification center of the platform settings.
    pub(crate) fn for_native(native: ComPtr<IFrnNotifications>) -> Self {
        // The process and the time it started the service: unique enough between runs.
        let started = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis());
        Self::new(Box::new(NativeNotifications { native }), format!("{:x}.{started:x}", std::process::id()))
    }
}

/// The answer of a permission request, as a future.
#[derive(Default)]
struct PermissionState {
    granted: RefCell<Option<bool>>,
    waker: RefCell<Option<Waker>>,
}

struct PermissionFuture(Rc<PermissionState>);

impl Future for PermissionFuture {
    type Output = bool;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<bool> {
        match self.0.granted.borrow_mut().take() {
            Some(granted) => Poll::Ready(granted),
            None => {
                *self.0.waker.borrow_mut() = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

impl INotificationImpl for MacNotifications {
    fn register(&self, invoked: Rc<dyn Fn(AppNotificationActivatedEventArgs)>) -> Result<(), AppNotificationError> {
        if !self.native.is_available() {
            return Err(AppNotificationError::NotSupported);
        }
        let activated: Rc<dyn Fn(String, Option<String>, Option<String>)> =
            Rc::new(move |argument, input_id, input_text| {
                let mut user_input = HashMap::new();
                if let Some(input_id) = input_id {
                    user_input.insert(input_id, input_text.unwrap_or_default());
                }
                invoked(AppNotificationActivatedEventArgs::new(argument, user_input));
            });
        if self.native.register(activated) {
            Ok(())
        } else {
            Err(AppNotificationError::Platform("the notification center refused the delegate".into()))
        }
    }

    fn unregister(&self) {
        self.native.unregister();
    }

    /// The activation that launched the application comes through the callback of `register`
    /// (the notification center delivers it once the application finished launching).
    fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
        None
    }

    fn setting(&self) -> AppNotificationSetting {
        if !self.native.is_available() {
            return AppNotificationSetting::Unsupported;
        }
        setting_of(self.native.authorization())
    }

    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
        let state = Rc::new(PermissionState::default());
        let answer = state.clone();
        let asked = self.native.is_available()
            && self.native.request_permission(Box::new(move |granted| {
                *answer.granted.borrow_mut() = Some(granted);
                let waker = answer.waker.borrow_mut().take();
                if let Some(waker) = waker {
                    waker.wake();
                }
            }));
        if !asked {
            return Box::pin(std::future::ready(false));
        }
        Box::pin(PermissionFuture(state))
    }

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        if !self.native.is_available() {
            return Err(AppNotificationError::NotSupported);
        }
        let request = native_notification(notification, &self.session);
        self.native.show(&request).map_err(AppNotificationError::Platform)?;
        self.shown.borrow_mut().insert(notification.id(), request.identifier);
        Ok(())
    }

    fn remove(&self, removal: AppNotificationRemoval) -> Result<(), AppNotificationError> {
        if !self.native.is_available() {
            return Err(AppNotificationError::NotSupported);
        }
        let removed = match &removal {
            AppNotificationRemoval::Id(id) => {
                let shown = self.shown.borrow_mut().remove(id);
                let identifier = shown.unwrap_or_else(|| format!("ferroui.{}.{id}", self.session));
                self.native.remove(Some(&identifier), None, None, false)
            }
            AppNotificationRemoval::Tag(tag) => self.native.remove(None, Some(tag), None, false),
            AppNotificationRemoval::TagAndGroup { tag, group } => {
                self.native.remove(None, Some(tag), Some(group), false)
            }
            AppNotificationRemoval::Group(group) => self.native.remove(None, None, Some(group), false),
            AppNotificationRemoval::All => {
                self.shown.borrow_mut().clear();
                self.native.remove(None, None, None, true)
            }
        };
        if removed {
            Ok(())
        } else {
            Err(AppNotificationError::Platform("the notification center did not remove the notifications".into()))
        }
    }
}

/// The native notification center (`IFrnNotifications`).
struct NativeNotifications {
    native: ComPtr<IFrnNotifications>,
}

fn optional(text: Option<&str>) -> Option<std::ffi::CString> {
    text.map(to_c_string)
}

impl INativeNotifications for NativeNotifications {
    fn is_available(&self) -> bool {
        self.native.is_notification_center_available()
    }

    fn register(&self, activated: Rc<dyn Fn(String, Option<String>, Option<String>)>) -> bool {
        let events = IFrnNotificationEvents::from_impl(NotificationEvents { activated });
        self.native.register_notifications(Some(&events)).is_ok()
    }

    fn unregister(&self) {
        self.native.unregister_notifications();
    }

    fn authorization(&self) -> i32 {
        self.native.get_notification_authorization()
    }

    fn request_permission(&self, completed: Box<dyn FnOnce(bool)>) -> bool {
        let callback =
            IFrnNotificationPermissionCallback::from_impl(PermissionCallback { completed: RefCell::new(Some(completed)) });
        self.native.request_notification_permission(Some(&callback)).is_ok()
    }

    fn show(&self, notification: &NativeNotification) -> Result<(), String> {
        let identifier = to_c_string(&notification.identifier);
        let title = to_c_string(&notification.title);
        let subtitle = optional(notification.subtitle.as_deref());
        let body = to_c_string(&notification.body);
        let argument = to_c_string(&notification.argument);
        let tag = optional(notification.tag.as_deref());
        let group = optional(notification.group.as_deref());
        self.native
            .begin_notification(
                Some(identifier.as_c_str()),
                Some(title.as_c_str()),
                subtitle.as_deref(),
                Some(body.as_c_str()),
                Some(argument.as_c_str()),
                tag.as_deref(),
                group.as_deref(),
                notification.flags,
            )
            .map_err(|_| "the notification center cannot build the notification".to_owned())?;
        for button in &notification.buttons {
            let title = to_c_string(&button.title);
            let argument = to_c_string(&button.argument);
            let input_id = optional(button.input.as_ref().map(|(id, _)| id.as_str()));
            let placeholder = optional(button.input.as_ref().and_then(|(_, placeholder)| placeholder.as_deref()));
            self.native
                .add_notification_button(
                    Some(title.as_c_str()),
                    Some(argument.as_c_str()),
                    button.flags,
                    input_id.as_deref(),
                    placeholder.as_deref(),
                )
                .map_err(|_| format!("the notification center cannot add the button {:?}", button.title))?;
        }
        for path in &notification.attachments {
            // An image the notification center cannot take is left out.
            let _ = self.native.add_notification_attachment(Some(to_c_string(path).as_c_str()));
        }
        self.native.show_notification().map_err(|_| "the notification center cannot show the notification".to_owned())
    }

    fn remove(&self, identifier: Option<&str>, tag: Option<&str>, group: Option<&str>, all: bool) -> bool {
        let identifier = optional(identifier);
        let tag = optional(tag);
        let group = optional(group);
        self.native.remove_notifications(identifier.as_deref(), tag.as_deref(), group.as_deref(), all).is_ok()
    }
}

/// Receives the activations of the notification center.
struct NotificationEvents {
    activated: Rc<dyn Fn(String, Option<String>, Option<String>)>,
}

impl IFrnNotificationEventsImpl for NotificationEvents {
    fn activated(&self, argument: Option<&CStr>, input_id: Option<&CStr>, input_text: Option<&CStr>) {
        crate::callback_base::guard((), || {
            let text = |text: Option<&CStr>| text.map(|text| text.to_string_lossy().into_owned());
            (self.activated)(text(argument).unwrap_or_default(), text(input_id), text(input_text));
        })
    }
}

/// Receives the answer of one permission request.
struct PermissionCallback {
    completed: RefCell<Option<Box<dyn FnOnce(bool)>>>,
}

impl IFrnNotificationPermissionCallbackImpl for PermissionCallback {
    fn completed(&self, granted: bool) {
        crate::callback_base::guard((), || {
            let completed = self.completed.borrow_mut().take();
            if let Some(completed) = completed {
                completed(granted);
            }
        })
    }
}

#[cfg(test)]
#[path = "mac_os_notifications_tests.rs"]
mod tests;
