//! Notifications of the operating system: re-exported from [`ferroui_windowing_contracts`],
//! with markup metadata attached here for `AppNotificationScenario`, `AppNotificationButtonStyle` and
//! `AppNotificationActivationType`.

use crate::data::core::ValueTypes;
pub use ferroui_windowing_contracts::platform::notifications::{
    app_notification_manager_impl, badge_notification_manager_impl, register_app_notification_manager_impl,
    register_badge_notification_manager_impl, AppNotification, AppNotificationActivatedEventArgs,
    AppNotificationActivationType, AppNotificationBuilder, AppNotificationButton, AppNotificationButtonStyle,
    AppNotificationChannel, AppNotificationChannelImportance, AppNotificationComboBox,
    AppNotificationConversation, AppNotificationDeferral, AppNotificationError, AppNotificationHeader,
    AppNotificationImageCrop, AppNotificationManager, AppNotificationMessage, AppNotificationPerson,
    AppNotificationPriority, AppNotificationProgressBar, AppNotificationScenario, AppNotificationSetting,
    AppNotificationSoundEvent, AppNotificationTextBox, BadgeNotificationGlyph, BadgeNotificationManager,
    IAppNotificationManagerImpl, IBadgeNotificationManagerImpl,
};

crate::ferro_markup_enum!(
    AppNotificationScenario { Default: 0, Reminder: 1, Alarm: 2, IncomingCall: 3, Urgent: 4 },
    { external_styled: true, namespace: "FerroUI.Controls" }
);

impl crate::data::core::ValueTypeRegistration for AppNotificationScenario {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<AppNotificationScenario>();
    }
}

crate::ferro_markup_enum!(
    AppNotificationButtonStyle { Default: 0, Success: 1, Critical: 2 },
    { external_styled: true, namespace: "FerroUI.Controls" }
);

impl crate::data::core::ValueTypeRegistration for AppNotificationButtonStyle {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<AppNotificationButtonStyle>();
    }
}

crate::ferro_markup_enum!(
    AppNotificationActivationType { Foreground: 0, Background: 1 },
    { external_styled: true, namespace: "FerroUI.Controls" }
);

impl crate::data::core::ValueTypeRegistration for AppNotificationActivationType {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<AppNotificationActivationType>();
    }
}
