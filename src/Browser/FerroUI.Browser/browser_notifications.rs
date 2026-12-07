//! The system notifications of the browser: the Notifications API (#1868, part of #1865;
//! docs/porting/native-os-integration.md).
//!
//! Not in the original, which has no system notifications. A notification is shown with
//! `ServiceWorkerRegistration.showNotification` where a service worker controls the page (the
//! FerroUI service worker, `ferroui-sw.ts`, reports clicks back; the only way on Android and on
//! iOS and iPadOS, where notifications are for web apps on the Home Screen), and with
//! `new Notification` elsewhere. The first line of the text is the title, the other lines and the
//! attribution line the body; the logo is the icon and the hero or inline image the image; a
//! reminder, an alarm, an incoming call and an urgent notification stay until the user closes
//! them (`requireInteraction`); muted audio is `silent`. Buttons are the notification's actions
//! where a service worker shows it (as many as the browser shows); text boxes are not shown, the
//! Notifications API has none.
//!
//! The permission is asked with `Notification.requestPermission()`, which browsers grant only
//! within a user gesture: call `AppNotificationManager::request_permission` from a click handler.
//! A click on a notification focuses the page and raises `notification_invoked` with the
//! arguments of the notification or of its button; a click while no page of the application is
//! open opens one, and the arguments come back as its launch activation.
//!
//! The service is bound application-wide (`windowing_platform.rs`) and made on first use, where
//! the page has the Notifications API.

use crate::interop::notification_helper;
use ferroui_base::input::LocalBoxFuture;
use ferroui_base::utilities::Uri;
use ferroui_controls::app_notifications::{
    AppNotification, AppNotificationActivatedEventArgs, AppNotificationError, AppNotificationImage,
    AppNotificationScenario, AppNotificationSetting,
};
use ferroui_controls::platform::{AppNotificationRemoval, INotificationImpl};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::UNIX_EPOCH;

/// A notification as the page shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShownNotification {
    pub id: u32,
    pub title: String,
    pub body: String,
    /// The tag of the browser: showing a notification with the tag of one that is shown replaces
    /// it. From the tag and the group of the notification, else from its identifier.
    pub tag: String,
    pub app_tag: Option<String>,
    pub group: Option<String>,
    pub icon: Option<String>,
    pub image: Option<String>,
    pub silent: bool,
    pub require_interaction: bool,
    /// Milliseconds since the Unix epoch.
    pub timestamp: Option<f64>,
    /// The encoded arguments of the notification.
    pub argument: String,
    /// The buttons: their content and their encoded arguments.
    pub actions: Vec<(String, String)>,
}

/// The tag of the browser for a notification (`tag` and `group` of the notification, or its
/// identifier): equal for the notifications that replace each other.
pub(crate) fn browser_tag(id: u32, tag: Option<&str>, group: Option<&str>) -> String {
    match (tag, group) {
        (Some(tag), Some(group)) => format!("ferroui:{}:{}", escape(group), escape(tag)),
        (Some(tag), None) => format!("ferroui::{}", escape(tag)),
        (None, _) => format!("ferroui#{id}"),
    }
}

/// `value` with `%` and `:` escaped, so that a group and a tag cannot run into each other.
fn escape(value: &str) -> String {
    value.replace('%', "%25").replace(':', "%3A")
}

/// The address of an image the browser can load: an absolute `http`, `https`, `data` or `blob`
/// address, or a relative one (against the page); `None` for anything else (a resource of the
/// application).
fn image_address(image: Option<&AppNotificationImage>) -> Option<String> {
    let uri: &Uri = image?.uri();
    if !uri.is_absolute_uri() {
        return Some(uri.original_string().to_string()).filter(|address| !address.is_empty());
    }
    matches!(uri.scheme().to_ascii_lowercase().as_str(), "http" | "https" | "data" | "blob").then(|| uri.to_string())
}

impl ShownNotification {
    /// What the page shows of `notification`.
    pub(crate) fn of(notification: &AppNotification) -> Self {
        let text = notification.text();
        let mut body: Vec<&str> = text.iter().skip(1).map(String::as_str).collect();
        if let Some(attribution) = notification.attribution_text() {
            body.push(attribution);
        }
        Self {
            id: notification.id(),
            title: text.first().cloned().unwrap_or_default(),
            body: body.join("\n"),
            tag: browser_tag(notification.id(), notification.tag(), notification.group()),
            app_tag: notification.tag().map(str::to_string),
            group: notification.group().map(str::to_string),
            icon: image_address(notification.app_logo_override()),
            image: image_address(notification.hero_image().or_else(|| notification.inline_image())),
            silent: notification.is_audio_muted(),
            require_interaction: notification.scenario() != AppNotificationScenario::Default,
            timestamp: notification
                .time_stamp()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|since| since.as_secs_f64() * 1000.0),
            argument: notification.argument(),
            actions: notification
                .buttons()
                .iter()
                .map(|button| (button.content().to_string(), button.argument()))
                .collect(),
        }
    }
}

/// The setting of the page's permission (`Notification.permission`: 0 granted, 1 denied,
/// 2 default).
pub(crate) fn setting_of(permission: i32) -> AppNotificationSetting {
    match permission {
        0 => AppNotificationSetting::Enabled,
        1 => AppNotificationSetting::DisabledForUser,
        _ => AppNotificationSetting::NotDetermined,
    }
}

/// What the notifications ask of the page; replaced by a recorder in the tests.
pub(crate) trait INotificationPage {
    /// `Notification.permission`: 0 granted, 1 denied, 2 default.
    fn permission(&self) -> i32;
    /// `Notification.requestPermission()`, called now; resolves to whether it is granted.
    fn request_permission(&self) -> LocalBoxFuture<bool>;
    /// Shows the notification; an error message when the page cannot.
    fn show(&self, notification: &ShownNotification) -> Result<(), String>;
    /// Closes the shown notifications that match: `kind` 0 the identifier, 1 the tag, 2 the tag
    /// and the group, 3 the group, 4 all.
    fn remove(&self, kind: i32, id: u32, tag: Option<&str>, group: Option<&str>);
    /// Starts or stops reporting the clicks of notifications.
    fn listen(&self, listen: bool);
    /// The arguments of the notification whose click opened the page, once.
    fn take_launch_argument(&self) -> Option<String>;
}

struct NotificationPage;

impl INotificationPage for NotificationPage {
    fn permission(&self) -> i32 {
        notification_helper::permission()
    }

    fn request_permission(&self) -> LocalBoxFuture<bool> {
        let promise = notification_helper::request_permission();
        let future = crate::interop::completion_helper::await_promise(&promise);
        Box::pin(async move { future.await.ok().and_then(|granted| granted.as_bool()).unwrap_or(false) })
    }

    fn show(&self, notification: &ShownNotification) -> Result<(), String> {
        let (titles, arguments): (Vec<String>, Vec<String>) = notification.actions.iter().cloned().unzip();
        let texts = [
            Some(&notification.title),
            Some(&notification.body),
            Some(&notification.tag),
            notification.app_tag.as_ref(),
            notification.group.as_ref(),
            notification.icon.as_ref(),
            notification.image.as_ref(),
            Some(&notification.argument),
        ]
        .map(|text| text.cloned().unwrap_or_default())
        .to_vec();
        let flags = u32::from(notification.silent) | (u32::from(notification.require_interaction) << 1);
        let error = notification_helper::show(
            notification.id,
            texts,
            flags,
            notification.timestamp.unwrap_or(-1.0),
            titles,
            arguments,
        );
        if error.is_empty() {
            Ok(())
        } else {
            Err(error)
        }
    }

    fn remove(&self, kind: i32, id: u32, tag: Option<&str>, group: Option<&str>) {
        notification_helper::remove(kind, id, tag, group);
    }

    fn listen(&self, listen: bool) {
        notification_helper::listen(listen);
    }

    fn take_launch_argument(&self) -> Option<String> {
        notification_helper::take_launch_argument()
    }
}

/// The notification service of the browser; see the module documentation.
pub(crate) struct BrowserNotifications {
    page: Box<dyn INotificationPage>,
    invoked: RefCell<Option<Rc<dyn Fn(AppNotificationActivatedEventArgs)>>>,
    launch: RefCell<Option<AppNotificationActivatedEventArgs>>,
    launch_read: Cell<bool>,
}

ferroui_base::ferro_thread_local! {
    /// The service, once made; `None` inside until the first lookup.
    static INSTANCE: RefCell<Option<Option<Rc<BrowserNotifications>>>> = const { RefCell::new(None) };
}

impl BrowserNotifications {
    pub(crate) fn with_page(page: Box<dyn INotificationPage>) -> Self {
        Self { page, invoked: RefCell::new(None), launch: RefCell::new(None), launch_read: Cell::new(false) }
    }

    /// The service of the page, made on the first call; `None` where the page has no
    /// Notifications API.
    pub(crate) fn instance() -> Option<Rc<dyn INotificationImpl>> {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            let service = instance.get_or_insert_with(|| {
                notification_helper::is_supported().then(|| Rc::new(Self::with_page(Box::new(NotificationPage))))
            });
            service.clone().map(|service| service as Rc<dyn INotificationImpl>)
        })
    }

    /// The service if it was made.
    fn existing() -> Option<Rc<BrowserNotifications>> {
        INSTANCE.with(|instance| instance.borrow().clone().flatten())
    }

    /// A notification or one of its buttons was clicked: `argument` are its encoded arguments.
    pub(crate) fn on_activated(&self, argument: String) {
        let invoked = self.invoked.borrow().clone();
        if let Some(invoked) = invoked {
            invoked(AppNotificationActivatedEventArgs::new(argument, HashMap::new()));
        }
    }
}

/// A click of a notification reported by the page.
pub(crate) fn activated(argument: String) {
    if let Some(service) = BrowserNotifications::existing() {
        service.on_activated(argument);
    }
}

impl INotificationImpl for BrowserNotifications {
    fn register(&self, invoked: Rc<dyn Fn(AppNotificationActivatedEventArgs)>) -> Result<(), AppNotificationError> {
        *self.invoked.borrow_mut() = Some(invoked);
        self.page.listen(true);
        Ok(())
    }

    fn unregister(&self) {
        self.invoked.borrow_mut().take();
        self.page.listen(false);
    }

    fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
        if !self.launch_read.replace(true) {
            *self.launch.borrow_mut() = self
                .page
                .take_launch_argument()
                .map(|argument| AppNotificationActivatedEventArgs::new(argument, HashMap::new()));
        }
        self.launch.borrow_mut().take()
    }

    fn setting(&self) -> AppNotificationSetting {
        setting_of(self.page.permission())
    }

    fn request_permission(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = bool>>> {
        // Asked now, within the gesture of the caller.
        self.page.request_permission()
    }

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        match setting_of(self.page.permission()) {
            AppNotificationSetting::Enabled => {}
            AppNotificationSetting::NotDetermined => {
                return Err(AppNotificationError::Platform(
                    "the user has not allowed notifications yet: call request_permission from a click".to_string(),
                ));
            }
            _ => return Err(AppNotificationError::Platform("the user blocked notifications".to_string())),
        }
        self.page.show(&ShownNotification::of(notification)).map_err(AppNotificationError::Platform)
    }

    fn remove(&self, removal: AppNotificationRemoval) -> Result<(), AppNotificationError> {
        match &removal {
            AppNotificationRemoval::Id(id) => self.page.remove(0, *id, None, None),
            AppNotificationRemoval::Tag(tag) => self.page.remove(1, 0, Some(tag), None),
            AppNotificationRemoval::TagAndGroup { tag, group } => self.page.remove(2, 0, Some(tag), Some(group)),
            AppNotificationRemoval::Group(group) => self.page.remove(3, 0, None, Some(group)),
            AppNotificationRemoval::All => self.page.remove(4, 0, None, None),
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "browser_notifications_tests.rs"]
mod tests;
