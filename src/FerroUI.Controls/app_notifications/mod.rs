//! System notifications of the application, shaped after the Windows App SDK
//! (`Microsoft.Windows.AppNotifications`): `AppNotificationManager` shows the notifications that
//! `AppNotificationBuilder` builds and delivers their activations, through the notification
//! service of the platform (`platform::INotificationImpl`, #1866). Not in the original, which
//! has in-app notifications only (`WindowNotificationManager`); those stay as they are.

mod app_notification;
mod app_notification_builder;
mod app_notification_manager;

pub use app_notification::{
    AppNotification, AppNotificationButton, AppNotificationButtonStyle, AppNotificationImage,
    AppNotificationImageCrop, AppNotificationPriority, AppNotificationScenario, AppNotificationTextBox,
};
pub use app_notification_builder::{AppNotificationBuilder, AppNotificationImagePlacement};
pub use app_notification_manager::{
    AppNotificationActivatedEventArgs, AppNotificationError, AppNotificationManager, AppNotificationSetting,
};

#[cfg(test)]
mod app_notifications_tests;
