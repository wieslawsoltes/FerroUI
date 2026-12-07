//! The notification service of the platform: the notification center of Android, iOS and macOS,
//! the app notifications of Windows, the notification portal of Linux and the Notifications API of
//! the browser (docs/porting/native-os-integration.md, #1865). An optional, application-wide
//! service; a platform without it has no system notifications, and `AppNotificationManager`
//! reports that it is not supported.

use crate::app_notifications::{
    AppNotification, AppNotificationActivatedEventArgs, AppNotificationError, AppNotificationSetting,
};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

/// The notifications a removal applies to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AppNotificationRemoval {
    /// The notification with this identifier (`AppNotification::id`).
    Id(u32),
    /// The notifications with this tag, in any group.
    Tag(String),
    /// The notifications with this tag in this group.
    TagAndGroup { tag: String, group: String },
    /// The notifications of this group.
    Group(String),
    /// Every notification of the application.
    All,
}

/// The notification service of the platform, an application-wide platform service.
///
/// A platform binds it with the service locator (`FerroLocator`) as `dyn INotificationImpl`,
/// with `to_lazy`, so that the service is created on first use. Every method is called on the UI
/// thread; the platform calls `invoked` on the UI thread too.
pub trait INotificationImpl {
    /// Starts delivering activations: `invoked` runs when the user activates a notification of
    /// the application or one of its buttons, with the arguments of what was activated and the
    /// text the user entered. A second `register` replaces the callback.
    fn register(&self, invoked: Rc<dyn Fn(AppNotificationActivatedEventArgs)>) -> Result<(), AppNotificationError>;

    /// Stops delivering activations. The notifications that are shown stay, and activating one
    /// of them later starts the application again.
    fn unregister(&self);

    /// Stops delivering activations and removes what `register` set up with the platform for
    /// the application (a notification channel, an activator); for an application that is
    /// uninstalled or that stops using notifications.
    fn unregister_all(&self) {
        self.unregister();
    }

    /// The activation that started the application, when a notification or one of its buttons
    /// started it; given once, after which it is `None`.
    fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs>;

    /// Whether the application may show notifications now.
    fn setting(&self) -> AppNotificationSetting;

    /// Asks the user for permission to show notifications where the platform asks; resolves to
    /// whether the application may show them. A platform without a permission resolves to
    /// `true` at once.
    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>>;

    /// Shows the notification. Its identifier is assigned; showing one with the identifier of a
    /// notification that is shown, or with the tag and group of one, replaces it.
    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError>;

    /// Removes the notifications that are shown.
    fn remove(&self, removal: AppNotificationRemoval) -> Result<(), AppNotificationError>;
}
