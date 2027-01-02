//! The notifications of a web page through the Notifications API (#1276, #1868).
//!
//! Not from upstream. `BrowserAppNotificationManager` is the notification service of the browser,
//! registered only by `use_platform_app_notifications()`; the page side is `NotificationHelper` of
//! the script module (`webapp/modules/ferroui/notifications.ts`, through
//! `interop::notification_helper`).
//!
//! Where a service worker controls the page, the service worker's registration shows a
//! notification (`ServiceWorkerRegistration.showNotification`), with the buttons as its actions,
//! as many as the browser shows. This is the only way on Android, and on iOS and iPadOS, where
//! notifications are for web applications on the Home Screen. Elsewhere a notification is a
//! `new Notification`, without buttons; where the browser refuses the constructor (Chrome on
//! Android), the registration of the page shows it.
//!
//! The first text is the title; the other texts and the attribution text are the body. The app
//! logo is the icon, the hero image (else the inline image) the image, and the icon of a button
//! the icon of its action, each for a URI the page can load: `http:`, `https:`, `data:`, `blob:`
//! or a relative one, which the page resolves against its address. A logo with the circle crop is
//! cut by the page, where the address of the image lets the page read it, as browsers show an icon
//! as it is. A scenario other than the
//! default, or inputs, keep the notification until the user closes it (`requireInteraction`); a
//! muted notification and one whose display is suppressed are `silent`; the time stamp is
//! `timestamp`. The tag of the browser is made from the tag and the group, so that a notification
//! replaces the one with its tag and group, also one an earlier page showed; a notification
//! without a tag has a tag of its id in the page that shows it, as the ids start again in every
//! page. A notification that replaces another one alerts the user again unless it is silent
//! (`renotify`), and what the page waits for happens in the order of the calls, so a removal never
//! overtakes the notification it removes. Text boxes and combo boxes are not shown, and the sound
//! is the one of the system: the Notifications API has no inputs and no sounds.
//!
//! Browsers show notifications for secure pages whose user allowed them. `setting` is
//! `Notification.permission`. `register` asks the user when the user was not asked yet;
//! `request_permission` asks within the call, so that it runs within the caller's user gesture,
//! the only time browsers show the prompt: call it from a click or key handler. `show` fails with
//! `Disabled` until the user allowed notifications.
//!
//! From the first `show` or `register` of the service, a click on a notification focuses the page
//! and raises `AppNotificationManager::raise_notification_invoked` with the arguments of the
//! notification or of its button, on the UI thread (the main thread of the page). Unlike the
//! wording of the contract, the browser reports clicks from the first show without `register`,
//! and `unregister` does not stop them, as #1276 did. A button with an invoke URI opens the URI
//! and activates nothing. The FerroUI service worker (`ferroui-sw.ts`) sends the
//! clicks of its notifications to an open page of the application (one it controls, else one
//! below its scope: the origin may have other applications), and the page comes to the front unless
//! the button activates it in the background; with no page open it opens
//! one with the arguments in the fragment of its address (`#ferroui-notification=`, never sent to
//! a server), which `take_launch_activation` reads once and removes from the address.
//!
//! The removals close the notifications of the page and those of the service worker's
//! registration, so that a removal by tag or group also reaches the notifications of an earlier
//! page. `unregister_all` removes every notification.

use crate::interop::{completion_helper, notification_helper};
use ferroui_windowing_contracts::platform::notifications::{
    AppNotification, AppNotificationActivatedEventArgs, AppNotificationActivationType, AppNotificationError,
    AppNotificationImageCrop, AppNotificationManager, AppNotificationScenario, AppNotificationSetting,
    IAppNotificationManagerImpl,
};
use ferroui_platform_core::utilities::DateTime;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use wasm_bindgen::prelude::*;

/// The permission of the page (`Notification.permission`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotificationPermission {
    Granted,
    Denied,
    /// The user has not been asked yet.
    Default,
}

/// What the page shows of a button.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShownButton {
    pub content: String,
    /// The arguments string of the button.
    pub argument: String,
    pub icon: Option<String>,
    pub invoke_uri: Option<String>,
    /// The page handles the click without coming to the front.
    pub background: bool,
}

/// What the page shows of a notification.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShownNotification {
    pub id: u32,
    pub title: String,
    pub body: String,
    /// The tag and the group of the application, empty for none; the page makes the tag of the
    /// browser from them.
    pub tag: String,
    pub group: String,
    pub icon: Option<String>,
    /// The icon is cut to a circle.
    pub round_icon: bool,
    pub image: Option<String>,
    pub silent: bool,
    pub require_interaction: bool,
    /// Milliseconds since the Unix epoch.
    pub timestamp: Option<f64>,
    /// The arguments string of the notification.
    pub argument: String,
    pub buttons: Vec<ShownButton>,
}

impl ShownNotification {
    /// What the page shows of `notification`.
    pub(crate) fn of(notification: &AppNotification) -> Self {
        let mut body: Vec<&str> = notification.texts().iter().skip(1).map(String::as_str).collect();
        if let Some(attribution) = notification.attribution_text() {
            body.push(attribution);
        }
        let inline_image = || notification.inline_image().and_then(|(uri, _)| web_image(uri));
        Self {
            id: notification.id(),
            title: notification.title().to_string(),
            body: body.join("\n"),
            tag: notification.tag().to_string(),
            group: notification.group().to_string(),
            icon: notification.app_logo_override().and_then(|(uri, _)| web_image(uri)),
            round_icon: notification
                .app_logo_override()
                .is_some_and(|(uri, crop)| crop == AppNotificationImageCrop::Circle && web_image(uri).is_some()),
            image: notification.hero_image().and_then(web_image).or_else(inline_image),
            silent: notification.is_audio_muted() || notification.suppress_display(),
            require_interaction: notification.scenario() != AppNotificationScenario::Default
                || notification.has_inputs(),
            timestamp: notification.time_stamp().map(|time| {
                time.to_universal_time().subtract_date_time(DateTime::UNIX_EPOCH).total_milliseconds()
            }),
            argument: notification.argument_string(),
            buttons: notification
                .buttons()
                .iter()
                .map(|button| ShownButton {
                    content: button.content().to_string(),
                    argument: button.argument_string(),
                    icon: button.icon().and_then(web_image),
                    invoke_uri: button.invoke_uri().map(str::to_string),
                    background: button.activation_type() == AppNotificationActivationType::Background,
                })
                .collect(),
        }
    }
}

/// `uri` when the page can load it: an `http:`, `https:`, `data:` or `blob:` URI, or a relative
/// one, which the page resolves against its address.
pub(crate) fn web_image(uri: &str) -> Option<String> {
    if uri.is_empty() {
        return None;
    }
    let loads = scheme(uri)
        .is_none_or(|scheme| ["http", "https", "data", "blob"].iter().any(|known| scheme.eq_ignore_ascii_case(known)));
    loads.then(|| uri.to_string())
}

/// The scheme of `uri`; `None` for a relative URI.
fn scheme(uri: &str) -> Option<&str> {
    let (scheme, _) = uri.split_once(':')?;
    let mut characters = scheme.chars();
    let valid = characters.next().is_some_and(|first| first.is_ascii_alphabetic())
        && characters.all(|character| character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.'));
    valid.then_some(scheme)
}

/// A removal of shown notifications.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Removal {
    Id(u32),
    /// The notifications with the tag, in every group.
    Tag(String),
    TagAndGroup(String, String),
    Group(String),
    All,
}

/// What the service is called with when the user clicks a notification: the arguments string of
/// what was clicked.
pub(crate) type ActivatedHandler = Rc<dyn Fn(String)>;

/// What the notifications ask of the page; replaced by a double in the tests.
pub(crate) trait INotificationPage {
    /// Whether the page has the Notifications API.
    fn has_notification_api(&self) -> bool;
    /// `Notification.permission`.
    fn permission(&self) -> NotificationPermission;
    /// `Notification.requestPermission()`, called now; resolves to whether it is granted.
    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>>;
    /// Shows the notification; an error message when the page cannot.
    fn show(&self, notification: &ShownNotification) -> Result<(), String>;
    /// Closes the shown notifications that match `removal`.
    fn remove(&self, removal: &Removal);
    /// Reports the clicks of notifications to `on_activated` from now on, with the arguments
    /// string of what was clicked.
    fn listen(&self, on_activated: ActivatedHandler);
    /// The arguments of the notification whose click opened the page, once.
    fn take_launch_argument(&self) -> Option<String>;
}

/// The function the page reports clicks to, with the arguments string of what was clicked. It is of
/// the kind of the functions of the web view: wasm-bindgen exports what calls a function by the
/// types of its arguments alone, and a module with a `Fn` and a `FnMut` of the same arguments has
/// that name twice, which no engine takes.
type ActivatedFunction = Closure<dyn FnMut(String)>;

/// The page, through `NotificationHelper` of the script module.
#[derive(Default)]
struct Page {
    /// The function the page reports clicks to, once the service gave it.
    on_activated: RefCell<Option<ActivatedFunction>>,
}

impl INotificationPage for Page {
    fn has_notification_api(&self) -> bool {
        cfg!(target_arch = "wasm32") && notification_helper::is_supported()
    }

    fn permission(&self) -> NotificationPermission {
        match notification_helper::permission() {
            0 => NotificationPermission::Granted,
            1 => NotificationPermission::Denied,
            _ => NotificationPermission::Default,
        }
    }

    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
        let answer = completion_helper::await_promise(&notification_helper::request_permission());
        Box::pin(async move { answer.await.ok().and_then(|granted| granted.as_bool()).unwrap_or(false) })
    }

    fn show(&self, notification: &ShownNotification) -> Result<(), String> {
        let text = |text: &Option<String>| text.clone().unwrap_or_default();
        let texts = vec![
            notification.title.clone(),
            notification.body.clone(),
            notification.tag.clone(),
            notification.group.clone(),
            text(&notification.icon),
            text(&notification.image),
            notification.argument.clone(),
        ];
        let buttons = notification
            .buttons
            .iter()
            .flat_map(|button| {
                [
                    button.content.clone(),
                    button.argument.clone(),
                    text(&button.icon),
                    text(&button.invoke_uri),
                    if button.background { "1" } else { "" }.to_string(),
                ]
            })
            .collect();
        let flags = u32::from(notification.silent)
            | (u32::from(notification.require_interaction) << 1)
            | (u32::from(notification.round_icon) << 2);
        let error =
            notification_helper::show(notification.id, texts, flags, notification.timestamp.unwrap_or(-1.0), buttons);
        if error.is_empty() {
            Ok(())
        } else {
            Err(error)
        }
    }

    fn remove(&self, removal: &Removal) {
        match removal {
            Removal::Id(id) => notification_helper::remove(0, *id, "", ""),
            Removal::Tag(tag) => notification_helper::remove(1, 0, tag, ""),
            Removal::TagAndGroup(tag, group) => notification_helper::remove(2, 0, tag, group),
            Removal::Group(group) => notification_helper::remove(3, 0, "", group),
            Removal::All => notification_helper::remove(4, 0, "", ""),
        }
    }

    fn listen(&self, on_activated: ActivatedHandler) {
        // wasm-bindgen asks for an unwind-safe function. The handler is the application's own
        // callback, called from a JavaScript event like every other event handler.
        let on_activated = std::panic::AssertUnwindSafe(on_activated);
        // `&on_activated` takes the whole wrapper: a closure that named `on_activated.0` would
        // capture the inner field alone (disjoint capture) and lose the assertion.
        let closure = ActivatedFunction::new(move |argument: String| {
            let handler = &on_activated;
            (handler.0)(argument)
        });
        notification_helper::listen(Some(closure.as_ref().unchecked_ref()));
        // The page calls the new function only: the one before can go.
        self.on_activated.replace(Some(closure));
    }

    fn take_launch_argument(&self) -> Option<String> {
        notification_helper::take_launch_argument()
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        // The page stops calling the function before it goes.
        if let Some(on_activated) = self.on_activated.get_mut().take() {
            notification_helper::listen(None);
            drop(on_activated);
        }
    }
}

/// The notification service of a web page: the Notifications API, through the page and the
/// service worker that controls it; see the module documentation. Registered by
/// `use_platform_app_notifications()` of the browser platform.
pub struct BrowserAppNotificationManager {
    page: Box<dyn INotificationPage>,
    /// Whether the page reports the clicks: from the first `show` or `register`.
    reports_clicks: Cell<bool>,
}

impl Default for BrowserAppNotificationManager {
    fn default() -> Self {
        Self::new()
    }
}

impl BrowserAppNotificationManager {
    /// The service of the page.
    pub fn new() -> Self {
        Self::with_page(Box::new(Page::default()))
    }

    /// The service over `page`.
    pub(crate) fn with_page(page: Box<dyn INotificationPage>) -> Self {
        Self { page, reports_clicks: Cell::new(false) }
    }

    /// Registers the Notifications API as the notification service of the application.
    pub fn register() {
        ferroui_windowing_contracts::platform::notifications::register_app_notification_manager_impl(Rc::new(Self::new()));
    }

    fn remove(&self, removal: Removal) {
        if self.page.has_notification_api() {
            self.page.remove(&removal);
        }
    }

    /// Has the page report the clicks of notifications from now on, once.
    fn report_clicks(&self) {
        if !self.reports_clicks.replace(true) {
            self.page.listen(Rc::new(activated));
        }
    }
}

/// A click on a notification, reported by the page on its main thread, the UI thread.
fn activated(argument: String) {
    AppNotificationManager::raise_notification_invoked(&AppNotificationActivatedEventArgs::new(
        argument,
        BTreeMap::new(),
    ));
}

impl IAppNotificationManagerImpl for BrowserAppNotificationManager {
    fn is_supported(&self) -> bool {
        self.page.has_notification_api() && self.page.permission() != NotificationPermission::Denied
    }

    fn register(&self) {
        if !self.page.has_notification_api() {
            return;
        }
        if self.page.permission() == NotificationPermission::Default {
            // The browser asks the user; the answer is the permission `show` reads.
            drop(self.page.request_permission());
        }
        self.report_clicks();
    }

    fn unregister_all(&self) {
        self.remove(Removal::All);
    }

    fn setting(&self) -> AppNotificationSetting {
        if !self.page.has_notification_api() {
            return AppNotificationSetting::Unsupported;
        }
        match self.page.permission() {
            NotificationPermission::Granted => AppNotificationSetting::Enabled,
            NotificationPermission::Denied => AppNotificationSetting::DisabledForUser,
            NotificationPermission::Default => AppNotificationSetting::NotDetermined,
        }
    }

    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
        if !self.page.has_notification_api() {
            return Box::pin(std::future::ready(false));
        }
        // Asked now, within the user gesture of the caller.
        self.page.request_permission()
    }

    fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
        if !self.page.has_notification_api() {
            return None;
        }
        let argument = self.page.take_launch_argument()?;
        Some(AppNotificationActivatedEventArgs::new(argument, BTreeMap::new()))
    }

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        if !self.page.has_notification_api() {
            return Err(AppNotificationError::NotSupported);
        }
        if self.page.permission() != NotificationPermission::Granted {
            return Err(AppNotificationError::Disabled);
        }
        self.report_clicks();
        self.page.show(&ShownNotification::of(notification)).map_err(AppNotificationError::Failed)
    }

    fn remove_by_id(&self, id: u32) {
        self.remove(Removal::Id(id));
    }

    fn remove_by_tag(&self, tag: &str, group: Option<&str>) {
        self.remove(match group {
            Some(group) => Removal::TagAndGroup(tag.to_string(), group.to_string()),
            None => Removal::Tag(tag.to_string()),
        });
    }

    fn remove_by_group(&self, group: &str) {
        self.remove(Removal::Group(group.to_string()));
    }

    fn remove_all(&self) {
        self.remove(Removal::All);
    }
}

#[cfg(test)]
#[path = "browser_app_notification_manager_tests.rs"]
mod tests;
