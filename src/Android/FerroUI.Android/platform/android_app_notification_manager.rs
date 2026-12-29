//! The notifications of Android through the notification manager of the system (#1276, #1867;
//! docs/porting/native-os-integration.md, section 3.10).
//!
//! Not from upstream. `NotificationManager` posts the notifications of `AppNotificationManager`
//! with the platform's `Notification.Builder` (`NotificationHelper.java`) to one of three channels
//! of the application: the default one, the important one (high importance: the `High` priority
//! and the `Reminder`, `Alarm`, `IncomingCall` and `Urgent` scenarios, which also set the category
//! of the notification) and the silent one (low importance: a muted notification and one whose
//! display is suppressed). Each channel is named after the application, as the channels of #1276
//! are.
//!
//! The first text is the title, the other texts and the status of the progress bar are the body
//! (big text style), and the attribution text is the sub text. The time stamp is shown, the
//! expiration is the timeout of the notification, and the progress bar is its progress. The logo
//! is the large icon, and the hero image (else the inline image) the big picture, when its URI is a
//! `file:` or `content:` URI, which the platform reads itself. The buttons are the actions (the
//! system shows three): a button with an input id sends the text box of that id as a `RemoteInput`
//! reply, and a button with an invoke URI opens the URI in place of activating the application. A
//! notification with a scenario or inputs stays when it is tapped.
//!
//! A tap on a notification or on one of its buttons starts the launch activity of the application
//! with the arguments of what was tapped in an extra of its intent. `FerroActivity` hands every
//! intent to the helper: while the service is registered, the activation raises
//! [`AppNotificationManager::raise_notification_invoked`] on the UI thread, with the text of the
//! reply as the user input; the activation that started the application is kept for
//! [`IAppNotificationManagerImpl::take_launch_activation`] when the service is not registered yet
//! (an application that registers in its start-up, before the activity is created, is given it as
//! a click).
//!
//! `register` creates the channels, starts reporting activations and asks for the permission to
//! post notifications on Android 13 and later, which the application declares in its manifest.
//! `request_permission` asks and resolves with the answer, `setting` tells a permission that was
//! not asked for yet (`NotDetermined`) from a refusal, and `unregister_all` deletes the channels.
//! The Java side is reached through `INotificationHost`, so that the service is tested on any
//! system.

use ferroui_windowing_contracts::platform::notifications::{
    AppNotification, AppNotificationActivatedEventArgs, AppNotificationError, AppNotificationManager,
    AppNotificationPriority, AppNotificationScenario, AppNotificationSetting, IAppNotificationManagerImpl,
};
use ferroui_platform_core::utilities::DateTime;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

/// The Java side of the notifications.
pub(crate) const NOTIFICATION_HELPER: &str = "org/ferroui/android/NotificationHelper";

/// The flags of a notification, as `NotificationHelper.show` reads them.
pub(crate) const FLAG_HIGH: i32 = 1;
pub(crate) const FLAG_SILENT: i32 = 2;
pub(crate) const FLAG_SUPPRESS_DISPLAY: i32 = 4;
pub(crate) const FLAG_SHOW_WHEN: i32 = 8;
/// A tap on the notification does not remove it.
pub(crate) const FLAG_STAYS: i32 = 16;

/// The ticks of a `DateTime` in a millisecond.
const TICKS_PER_MILLISECOND: i64 = 10_000;

/// A button of a notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ButtonSpec {
    pub title: String,
    /// The encoded arguments of the button.
    pub argument: String,
    /// The text box the button sends (a reply), by its id.
    pub input: Option<String>,
    /// The URI the button opens in place of activating the application.
    pub invoke_uri: Option<String>,
}

/// What the notification of the platform shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NotificationSpec {
    pub id: i32,
    pub tag: Option<String>,
    pub group: Option<String>,
    /// The first text.
    pub title: Option<String>,
    /// The other texts and the status of the progress bar, one per line.
    pub body: Option<String>,
    pub attribution: Option<String>,
    /// The encoded arguments of the notification.
    pub argument: String,
    pub buttons: Vec<ButtonSpec>,
    /// The text boxes a button sends: id and label.
    pub inputs: Vec<(String, String)>,
    /// The time stamp, in milliseconds since 1970; 0 for none.
    pub when_millis: i64,
    /// The time until the notification expires, in milliseconds; 0 for none.
    pub timeout_millis: i64,
    /// The value of the progress bar from 0 to 100; -1 for none.
    pub progress: i32,
    pub flags: i32,
    /// `Notification.CATEGORY_*`.
    pub category: Option<&'static str>,
    /// The logo, and the hero or inline image, as `file:` or `content:` URIs.
    pub large_icon: Option<String>,
    pub big_picture: Option<String>,
}

/// The ticks since 1970 of a date and time; a local or unspecified one is converted to UTC.
fn unix_ticks(time: DateTime) -> i64 {
    time.to_universal_time().ticks() - DateTime::UNIX_EPOCH.ticks()
}

/// Milliseconds since 1970 of a date and time.
fn unix_millis(time: DateTime) -> i64 {
    unix_ticks(time).div_euclid(TICKS_PER_MILLISECOND)
}

/// The URI of an image the platform reads itself.
fn image_uri(uri: &str) -> Option<String> {
    (uri.starts_with("file:") || uri.starts_with("content:")).then(|| uri.to_string())
}

/// A text, `None` when it is empty.
fn non_empty(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_string())
}

/// What the platform shows for a notification, at `now`.
pub(crate) fn notification_spec(notification: &AppNotification, now: DateTime) -> NotificationSpec {
    let mut lines: Vec<&str> =
        notification.texts().iter().skip(1).map(String::as_str).filter(|line| !line.is_empty()).collect();
    if let Some(status) = notification.progress_bar().map(|progress| progress.status()).filter(|s| !s.is_empty()) {
        lines.push(status);
    }
    let body = (!lines.is_empty()).then(|| lines.join("\n"));

    let urgent = matches!(
        notification.scenario(),
        AppNotificationScenario::Reminder
            | AppNotificationScenario::Alarm
            | AppNotificationScenario::IncomingCall
            | AppNotificationScenario::Urgent
    );
    let mut flags = 0;
    if urgent || notification.priority() == AppNotificationPriority::High {
        flags |= FLAG_HIGH;
    }
    if notification.is_audio_muted() {
        flags |= FLAG_SILENT;
    }
    if notification.suppress_display() {
        flags |= FLAG_SUPPRESS_DISPLAY;
    }
    if notification.time_stamp().is_some() {
        flags |= FLAG_SHOW_WHEN;
    }
    if notification.scenario() != AppNotificationScenario::Default || notification.has_inputs() {
        flags |= FLAG_STAYS;
    }
    let category = match notification.scenario() {
        AppNotificationScenario::Default => None,
        AppNotificationScenario::Reminder => Some("reminder"),
        AppNotificationScenario::Alarm => Some("alarm"),
        AppNotificationScenario::IncomingCall => Some("call"),
        AppNotificationScenario::Urgent => Some("msg"),
    };
    // An expiration in the past sets no timeout; the time left is rounded up to a millisecond.
    let timeout_millis = notification.expiration().map_or(0, |expiration| {
        let left = unix_ticks(expiration) - unix_ticks(now);
        if left > 0 { (left + TICKS_PER_MILLISECOND - 1) / TICKS_PER_MILLISECOND } else { 0 }
    });

    // A button with an invoke URI opens the URI and sends no text box.
    let buttons: Vec<ButtonSpec> = notification
        .buttons()
        .iter()
        .map(|button| {
            let invoke_uri = button.invoke_uri().and_then(non_empty);
            let sent = |id: &&str| notification.text_boxes().iter().any(|text_box| text_box.id() == *id);
            let input = button.input_id().filter(|id| invoke_uri.is_none() && sent(id)).map(str::to_string);
            ButtonSpec { title: button.content().to_string(), argument: button.argument_string(), input, invoke_uri }
        })
        .collect();
    let inputs: Vec<(String, String)> = notification
        .text_boxes()
        .iter()
        .filter(|text_box| buttons.iter().any(|button| button.input.as_deref() == Some(text_box.id())))
        .map(|text_box| {
            let placeholder = text_box.placeholder_text();
            let label = if placeholder.is_empty() { text_box.title() } else { placeholder };
            (text_box.id().to_string(), label.to_string())
        })
        .collect();

    NotificationSpec {
        id: notification.id() as i32,
        tag: non_empty(notification.tag()),
        group: non_empty(notification.group()),
        title: non_empty(notification.title()),
        body,
        attribution: notification.attribution_text().and_then(non_empty),
        argument: notification.argument_string(),
        buttons,
        inputs,
        when_millis: notification.time_stamp().map_or(0, unix_millis),
        timeout_millis,
        progress: notification.progress_bar().map_or(-1, |progress| (progress.value() * 100.0).round() as i32),
        flags,
        category,
        large_icon: notification.app_logo_override().and_then(|(uri, _)| image_uri(uri)),
        big_picture: notification
            .hero_image()
            .and_then(image_uri)
            .or_else(|| notification.inline_image().and_then(|(uri, _)| image_uri(uri))),
    }
}

/// Which shown notifications a removal removes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Removal<'a> {
    Id(u32),
    Tag { tag: &'a str, group: Option<&'a str> },
    Group(&'a str),
    All,
}

/// A removal as `NotificationHelper.remove` reads it: the kind, the id, the tag and the group.
pub(crate) fn removal_args(removal: Removal<'_>) -> (i32, i32, Option<&str>, Option<&str>) {
    match removal {
        Removal::Id(id) => (0, id as i32, None, None),
        Removal::Tag { tag, group: None } => (1, 0, Some(tag), None),
        Removal::Tag { tag, group: Some(group) } => (2, 0, Some(tag), Some(group)),
        Removal::Group(group) => (3, 0, None, Some(group)),
        Removal::All => (4, 0, None, None),
    }
}

/// The setting of what `NotificationHelper.setting` answers.
pub(crate) fn setting_of(value: i32) -> AppNotificationSetting {
    match value {
        0 => AppNotificationSetting::Enabled,
        2 => AppNotificationSetting::NotDetermined,
        _ => AppNotificationSetting::DisabledForApplication,
    }
}

/// The separators of the text boxes of an activation.
const UNIT: char = '\u{1f}';
const RECORD: char = '\u{1e}';

/// An activation from what `NotificationHelper` reports: the encoded arguments, and the text of
/// the text boxes (id, unit separator, text, record separator, for each).
pub(crate) fn activation(argument: &str, inputs: &str) -> AppNotificationActivatedEventArgs {
    let user_input: BTreeMap<String, String> = inputs
        .split(RECORD)
        .filter_map(|record| record.split_once(UNIT))
        .map(|(id, text)| (id.to_string(), text.to_string()))
        .collect();
    AppNotificationActivatedEventArgs::new(argument, user_input)
}

/// What the notifications ask of the Java side.
pub(crate) trait INotificationHost {
    /// Whether the application has a context, through which the notification manager is reached.
    fn is_available(&self) -> bool;
    /// Creates the channels and reports the activations to `invoked`; `None` stops reporting them.
    fn register(&self, invoked: Option<Rc<dyn Fn(AppNotificationActivatedEventArgs)>>);
    /// Asks for the permission to post notifications (Android 13 and later) without waiting for
    /// the answer.
    fn ask_permission(&self);
    /// Removes the notifications and the channels.
    fn delete_channels(&self);
    /// The arguments and the text boxes of the activation that started the application, once.
    fn take_launch_activation(&self) -> Option<(String, String)>;
    /// `NotificationHelper.setting`.
    fn setting(&self) -> i32;
    /// Whether the user allows the notifications of the application now.
    fn can_post(&self) -> bool;
    /// Asks for the permission to post notifications; resolves with the answer.
    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>>;
    /// Posts the notification; the error is the message of the platform.
    fn show(&self, spec: &NotificationSpec) -> Result<(), String>;
    fn remove(&self, removal: Removal<'_>);
}

/// The notification service of Android. Registered by `use_platform_app_notifications()` of the
/// Android platform.
pub struct AndroidAppNotificationManager {
    host: Box<dyn INotificationHost>,
    registered: Cell<bool>,
}

impl AndroidAppNotificationManager {
    /// The service of the application.
    #[cfg(target_os = "android")]
    pub fn new() -> Self {
        Self::with_host(Box::new(imp::ApplicationNotificationHost::default()))
    }

    /// The service over `host`.
    pub(crate) fn with_host(host: Box<dyn INotificationHost>) -> Self {
        Self { host, registered: Cell::new(false) }
    }

    /// Registers the notification manager of the system as the notification service of the
    /// application.
    #[cfg(target_os = "android")]
    pub fn register() {
        ferroui_windowing_contracts::platform::notifications::register_app_notification_manager_impl(Rc::new(Self::new()));
    }
}

#[cfg(target_os = "android")]
impl Default for AndroidAppNotificationManager {
    fn default() -> Self {
        Self::new()
    }
}

impl IAppNotificationManagerImpl for AndroidAppNotificationManager {
    fn is_supported(&self) -> bool {
        self.host.is_available()
    }

    fn register(&self) {
        let invoked: Rc<dyn Fn(AppNotificationActivatedEventArgs)> =
            Rc::new(|args| AppNotificationManager::raise_notification_invoked(&args));
        self.host.register(Some(invoked));
        self.registered.set(true);
        self.host.ask_permission();
    }

    fn unregister(&self) {
        if self.registered.replace(false) {
            self.host.register(None);
        }
    }

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        if !self.host.is_available() {
            return Err(AppNotificationError::NotSupported);
        }
        if !self.host.can_post() {
            return Err(AppNotificationError::Disabled);
        }
        let spec = notification_spec(notification, DateTime::utc_now());
        self.host.show(&spec).map_err(AppNotificationError::Failed)
    }

    fn remove_by_id(&self, id: u32) {
        self.host.remove(Removal::Id(id));
    }

    fn remove_by_tag(&self, tag: &str, group: Option<&str>) {
        self.host.remove(Removal::Tag { tag, group });
    }

    fn remove_by_group(&self, group: &str) {
        self.host.remove(Removal::Group(group));
    }

    fn remove_all(&self) {
        self.host.remove(Removal::All);
    }

    fn unregister_all(&self) {
        self.unregister();
        self.host.delete_channels();
    }

    fn setting(&self) -> AppNotificationSetting {
        if self.host.is_available() {
            setting_of(self.host.setting())
        } else {
            AppNotificationSetting::Unsupported
        }
    }

    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
        if self.host.is_available() {
            self.host.request_permission()
        } else {
            Box::pin(std::future::ready(false))
        }
    }

    fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
        self.host.take_launch_activation().map(|(argument, inputs)| activation(&argument, &inputs))
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::{activation, removal_args, INotificationHost, NotificationSpec, Removal, NOTIFICATION_HELPER};
    use crate::ferro_activity::FerroActivity;
    use crate::ferro_android_application::FerroAndroidApplication;
    use crate::interop::java::{
        call_static_boolean, call_static_int, call_static_object, call_static_void, new_optional_string_array,
        new_string_array, string_array_of, string_of, JavaClass, JavaValue,
    };
    use crate::interop::java_callback::JavaCallback;
    use crate::interop::natives::sdk_int;
    use ferroui_windowing_contracts::platform::notifications::AppNotificationActivatedEventArgs;
    use std::cell::RefCell;
    use std::future::Future;
    use std::pin::Pin;
    use std::rc::Rc;

    const POST_NOTIFICATIONS: &str = "android.permission.POST_NOTIFICATIONS";
    const CONTEXT: &str = "(Landroid/content/Context;)V";

    fn helper() -> JavaClass {
        JavaClass::find(NOTIFICATION_HELPER)
    }

    fn optional(text: Option<&str>) -> JavaValue<'_> {
        match text {
            Some(text) => JavaValue::String(text),
            None => JavaValue::Object(None),
        }
    }

    /// Calls a static method of the helper that takes the application context and returns
    /// nothing; nothing happens without a context.
    fn with_context(name: &str) {
        if let Some(context) = FerroAndroidApplication::try_context() {
            call_static_void(&helper(), name, CONTEXT, &[JavaValue::Object(Some(&context))]);
        }
    }

    fn can_post() -> bool {
        FerroAndroidApplication::try_context().is_some_and(|context| {
            let args = [JavaValue::Object(Some(&context))];
            call_static_boolean(&helper(), "canPost", "(Landroid/content/Context;)Z", &args)
        })
    }

    /// The notifications of the application context.
    #[derive(Default)]
    pub(crate) struct ApplicationNotificationHost {
        /// The callback the helper reports the activations to while the service is registered.
        callback: RefCell<Option<JavaCallback>>,
    }

    impl INotificationHost for ApplicationNotificationHost {
        fn is_available(&self) -> bool {
            FerroAndroidApplication::try_context().is_some()
        }

        fn register(&self, invoked: Option<Rc<dyn Fn(AppNotificationActivatedEventArgs)>>) {
            let callback = invoked.map(|invoked| {
                JavaCallback::new(move |args| {
                    invoked(activation(
                        args.first_text.as_deref().unwrap_or_default(),
                        args.second_text.as_deref().unwrap_or_default(),
                    ));
                    true
                })
            });
            if callback.is_some() {
                with_context("ensureChannels");
            }
            let handle = callback.as_ref().map_or(0, JavaCallback::handle);
            call_static_void(&helper(), "setCallback", "(J)V", &[JavaValue::Long(handle)]);
            let previous = self.callback.replace(callback);
            drop(previous);
        }

        fn ask_permission(&self) {
            if let Some(activity) = FerroActivity::current_main_activity() {
                call_static_void(
                    &helper(),
                    "requestPermission",
                    "(Landroid/app/Activity;)V",
                    &[JavaValue::Object(Some(activity.java()))],
                );
            }
        }

        fn delete_channels(&self) {
            with_context("deleteChannels");
        }

        fn take_launch_activation(&self) -> Option<(String, String)> {
            let values = call_static_object(&helper(), "takeLaunchActivation", "()[Ljava/lang/String;", &[])?;
            let values = string_array_of(&values);
            Some((values.first().cloned().unwrap_or_default(), values.get(1).cloned().unwrap_or_default()))
        }

        fn setting(&self) -> i32 {
            FerroAndroidApplication::try_context().map_or(1, |context| {
                let args = [JavaValue::Object(Some(&context))];
                call_static_int(&helper(), "setting", "(Landroid/content/Context;)I", &args)
            })
        }

        fn can_post(&self) -> bool {
            can_post()
        }

        fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
            if sdk_int() < 33 {
                return Box::pin(std::future::ready(can_post()));
            }
            let Some(activity) = FerroActivity::current_main_activity() else {
                return Box::pin(std::future::ready(can_post()));
            };
            with_context("markPermissionAsked");
            crate::platform::platform_support::check_permission(activity.java_object(), POST_NOTIFICATIONS)
        }

        fn show(&self, spec: &NotificationSpec) -> Result<(), String> {
            let Some(context) = FerroAndroidApplication::try_context() else {
                return Err("the application has no context".into());
            };
            let titles: Vec<String> = spec.buttons.iter().map(|button| button.title.clone()).collect();
            let arguments: Vec<String> = spec.buttons.iter().map(|button| button.argument.clone()).collect();
            // A button without a text box or a URI has a null element.
            let button_inputs: Vec<Option<String>> = spec.buttons.iter().map(|button| button.input.clone()).collect();
            let button_uris: Vec<Option<String>> =
                spec.buttons.iter().map(|button| button.invoke_uri.clone()).collect();
            let input_ids: Vec<String> = spec.inputs.iter().map(|(id, _)| id.clone()).collect();
            let input_labels: Vec<String> = spec.inputs.iter().map(|(_, label)| label.clone()).collect();
            let (titles, arguments) = (new_string_array(&titles), new_string_array(&arguments));
            let (button_inputs, button_uris) =
                (new_optional_string_array(&button_inputs), new_optional_string_array(&button_uris));
            let (input_ids, input_labels) = (new_string_array(&input_ids), new_string_array(&input_labels));
            let error = call_static_object(
                &helper(),
                "show",
                concat!(
                    "(Landroid/content/Context;ILjava/lang/String;Ljava/lang/String;Ljava/lang/String;",
                    "Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;",
                    "[Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;",
                    "[Ljava/lang/String;JJIILjava/lang/String;Ljava/lang/String;Ljava/lang/String;)",
                    "Ljava/lang/String;"
                ),
                &[
                    JavaValue::Object(Some(&context)),
                    JavaValue::Int(spec.id),
                    optional(spec.tag.as_deref()),
                    optional(spec.group.as_deref()),
                    optional(spec.title.as_deref()),
                    optional(spec.body.as_deref()),
                    optional(spec.attribution.as_deref()),
                    JavaValue::String(&spec.argument),
                    JavaValue::Object(Some(&titles)),
                    JavaValue::Object(Some(&arguments)),
                    JavaValue::Object(Some(&button_inputs)),
                    JavaValue::Object(Some(&button_uris)),
                    JavaValue::Object(Some(&input_ids)),
                    JavaValue::Object(Some(&input_labels)),
                    JavaValue::Long(spec.when_millis),
                    JavaValue::Long(spec.timeout_millis),
                    JavaValue::Int(spec.progress),
                    JavaValue::Int(spec.flags),
                    optional(spec.category),
                    optional(spec.large_icon.as_deref()),
                    optional(spec.big_picture.as_deref()),
                ],
            );
            match error {
                Some(error) => Err(string_of(&error)),
                None => Ok(()),
            }
        }

        fn remove(&self, removal: Removal<'_>) {
            let Some(context) = FerroAndroidApplication::try_context() else { return };
            let (kind, id, tag, group) = removal_args(removal);
            call_static_void(
                &helper(),
                "remove",
                "(Landroid/content/Context;IILjava/lang/String;Ljava/lang/String;)V",
                &[
                    JavaValue::Object(Some(&context)),
                    JavaValue::Int(kind),
                    JavaValue::Int(id),
                    optional(tag),
                    optional(group),
                ],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no system notifications.
    use super::*;
    use ferroui_windowing_contracts::platform::notifications::{
        AppNotificationBuilder, AppNotificationButton, AppNotificationImageCrop, AppNotificationProgressBar,
    };
    use std::cell::RefCell;

    /// The time `millis` milliseconds after 1970, in UTC.
    fn at(millis: i64) -> DateTime {
        DateTime::UNIX_EPOCH.add_ticks(millis * TICKS_PER_MILLISECOND)
    }

    #[test]
    fn the_texts_buttons_and_text_boxes_become_the_notification_of_the_platform() {
        let now = at(1_000_000);
        let mut notification = AppNotificationBuilder::new()
            .add_argument("meeting", "42")
            .add_text("Meeting at 10:00")
            .add_text("Room 4")
            .add_text("Second floor")
            .set_attribution_text("Calendar")
            .set_time_stamp(at(900_000))
            .set_app_logo_override("file:///data/logo.png", AppNotificationImageCrop::Circle)
            .set_hero_image("https://example.com/hero.png")
            .add_text_box("reply", "Type a reply", "")
            .add_text_box("unused", "", "Unused")
            .add_button(AppNotificationButton::new("Reply").add_argument("action", "reply").set_input_id("reply"))
            .add_button(AppNotificationButton::new("Dismiss").add_argument("action", "dismiss"))
            .set_scenario(AppNotificationScenario::Reminder)
            .set_tag("meeting-42")
            .set_group("calendar")
            .build_notification();
        notification.set_expiration(Some(at(1_060_000)));

        let spec = notification_spec(&notification, now);
        assert_eq!(spec.title.as_deref(), Some("Meeting at 10:00"));
        assert_eq!(spec.body.as_deref(), Some("Room 4\nSecond floor"));
        assert_eq!(spec.attribution.as_deref(), Some("Calendar"));
        assert_eq!(spec.argument, "meeting=42");
        assert_eq!(
            spec.buttons,
            [
                ButtonSpec {
                    title: "Reply".into(),
                    argument: "action=reply".into(),
                    input: Some("reply".into()),
                    invoke_uri: None,
                },
                ButtonSpec {
                    title: "Dismiss".into(),
                    argument: "action=dismiss".into(),
                    input: None,
                    invoke_uri: None,
                },
            ]
        );
        // Only a text box that a button sends is shown, as the reply of that button.
        assert_eq!(spec.inputs, [("reply".to_string(), "Type a reply".to_string())]);
        assert_eq!(spec.when_millis, 900_000);
        assert_eq!(spec.timeout_millis, 60_000);
        // A scenario is important, and keeps the notification when it is tapped.
        assert_eq!(spec.flags, FLAG_HIGH | FLAG_SHOW_WHEN | FLAG_STAYS);
        assert_eq!(spec.category, Some("reminder"));
        assert_eq!(spec.tag.as_deref(), Some("meeting-42"));
        assert_eq!(spec.group.as_deref(), Some("calendar"));
        assert_eq!(spec.progress, -1);
        // The platform reads files and content; a web image is left out.
        assert_eq!(spec.large_icon.as_deref(), Some("file:///data/logo.png"));
        assert_eq!(spec.big_picture, None);
    }

    #[test]
    fn a_muted_notification_goes_to_the_silent_channel_and_has_nothing_else() {
        let notification = AppNotificationBuilder::new().add_text("Done").mute_audio().build_notification();
        let spec = notification_spec(&notification, DateTime::UNIX_EPOCH);
        assert_eq!(spec.title.as_deref(), Some("Done"));
        assert_eq!(spec.body, None);
        assert_eq!(spec.attribution, None);
        assert_eq!(spec.flags, FLAG_SILENT);
        assert_eq!(spec.category, None);
        assert_eq!(spec.when_millis, 0);
        assert_eq!(spec.timeout_millis, 0);
        assert_eq!(spec.progress, -1);
        assert!(spec.buttons.is_empty() && spec.inputs.is_empty());
        assert_eq!((spec.tag, spec.group), (None, None));
    }

    #[test]
    fn the_progress_bar_is_the_progress_and_its_status_a_line_of_the_body() {
        let notification = AppNotificationBuilder::new()
            .add_text("Downloading")
            .add_text("report.pdf")
            .add_progress_bar(AppNotificationProgressBar::new().set_value(0.426).set_status("3 of 7 MB"))
            .build_notification();
        let spec = notification_spec(&notification, DateTime::UNIX_EPOCH);
        assert_eq!(spec.progress, 43);
        assert_eq!(spec.body.as_deref(), Some("report.pdf\n3 of 7 MB"));
        assert_eq!(spec.flags, 0);
    }

    #[test]
    fn an_expiration_in_the_past_sets_no_timeout() {
        let now = at(10_000);
        let mut notification = AppNotificationBuilder::new().add_text("Old").build_notification();
        notification.set_expiration(Some(at(9_000)));
        notification.set_suppress_display(true);
        notification.set_priority(AppNotificationPriority::High);
        let spec = notification_spec(&notification, now);
        assert_eq!(spec.timeout_millis, 0);
        assert_eq!(spec.flags, FLAG_HIGH | FLAG_SUPPRESS_DISPLAY);

        // Less than a millisecond left is a timeout of one millisecond.
        notification.set_expiration(Some(now.add_ticks(1)));
        assert_eq!(notification_spec(&notification, now).timeout_millis, 1);
    }

    #[test]
    fn the_inline_image_is_the_big_picture_without_a_hero_image_and_an_invoke_uri_sends_no_reply() {
        let notification = AppNotificationBuilder::new()
            .add_text("Photo")
            .set_inline_image("content://media/external/images/1", AppNotificationImageCrop::Default)
            .add_text_box("reply", "", "Reply")
            .add_button(
                AppNotificationButton::new("Open")
                    .add_argument("action", "open")
                    .set_input_id("reply")
                    .set_invoke_uri("https://example.com/photo/1"),
            )
            .build_notification();
        let spec = notification_spec(&notification, DateTime::UNIX_EPOCH);
        assert_eq!(spec.big_picture.as_deref(), Some("content://media/external/images/1"));
        assert_eq!(
            spec.buttons,
            [ButtonSpec {
                title: "Open".into(),
                argument: "action=open".into(),
                input: None,
                invoke_uri: Some("https://example.com/photo/1".into()),
            }]
        );
        // No button sends the text box.
        assert!(spec.inputs.is_empty());
        // Inputs keep the notification when it is tapped.
        assert_eq!(spec.flags, FLAG_STAYS);
    }

    #[test]
    fn removals_settings_and_activations_are_read() {
        assert_eq!(removal_args(Removal::Id(7)), (0, 7, None, None));
        assert_eq!(removal_args(Removal::Tag { tag: "t", group: None }), (1, 0, Some("t"), None));
        assert_eq!(removal_args(Removal::Tag { tag: "t", group: Some("g") }), (2, 0, Some("t"), Some("g")));
        assert_eq!(removal_args(Removal::Group("g")), (3, 0, None, Some("g")));
        assert_eq!(removal_args(Removal::All), (4, 0, None, None));

        assert_eq!(setting_of(0), AppNotificationSetting::Enabled);
        assert_eq!(setting_of(1), AppNotificationSetting::DisabledForApplication);
        assert_eq!(setting_of(2), AppNotificationSetting::NotDetermined);

        let args = activation("action=reply;meeting=42", "reply\u{1f}On my way\u{1e}other\u{1f}x\u{1e}");
        assert_eq!(args.argument(), "action=reply;meeting=42");
        assert!(args.arguments().contains(&("meeting".to_string(), "42".to_string())));
        assert_eq!(args.user_input().get("reply").map(String::as_str), Some("On my way"));
        assert_eq!(args.user_input().len(), 2);
        assert!(activation("", "").user_input().is_empty());
    }

    struct HostState {
        available: Cell<bool>,
        can_post: Cell<bool>,
        invoked: RefCell<Option<Rc<dyn Fn(AppNotificationActivatedEventArgs)>>>,
        registered: Cell<Option<bool>>,
        asked: Cell<bool>,
        deleted: Cell<bool>,
        launch: RefCell<Option<(String, String)>>,
        shown: RefCell<Vec<NotificationSpec>>,
        removed: RefCell<Vec<String>>,
        fail: Cell<bool>,
    }

    impl Default for HostState {
        fn default() -> Self {
            Self {
                available: Cell::new(true),
                can_post: Cell::new(true),
                invoked: RefCell::new(None),
                registered: Cell::new(None),
                asked: Cell::new(false),
                deleted: Cell::new(false),
                launch: RefCell::new(None),
                shown: RefCell::new(Vec::new()),
                removed: RefCell::new(Vec::new()),
                fail: Cell::new(false),
            }
        }
    }

    struct Host(Rc<HostState>);

    impl INotificationHost for Host {
        fn is_available(&self) -> bool {
            self.0.available.get()
        }
        fn register(&self, invoked: Option<Rc<dyn Fn(AppNotificationActivatedEventArgs)>>) {
            self.0.registered.set(Some(invoked.is_some()));
            *self.0.invoked.borrow_mut() = invoked;
        }
        fn ask_permission(&self) {
            self.0.asked.set(true);
        }
        fn delete_channels(&self) {
            self.0.deleted.set(true);
        }
        fn take_launch_activation(&self) -> Option<(String, String)> {
            self.0.launch.borrow_mut().take()
        }
        fn setting(&self) -> i32 {
            2
        }
        fn can_post(&self) -> bool {
            self.0.can_post.get()
        }
        fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
            Box::pin(std::future::ready(true))
        }
        fn show(&self, spec: &NotificationSpec) -> Result<(), String> {
            self.0.shown.borrow_mut().push(spec.clone());
            if self.0.fail.get() { Err("refused".into()) } else { Ok(()) }
        }
        fn remove(&self, removal: Removal<'_>) {
            self.0.removed.borrow_mut().push(format!("{removal:?}"));
        }
    }

    fn service() -> (AndroidAppNotificationManager, Rc<HostState>) {
        let state = Rc::new(HostState::default());
        (AndroidAppNotificationManager::with_host(Box::new(Host(state.clone()))), state)
    }

    #[test]
    fn register_creates_the_channels_asks_for_the_permission_and_raises_the_activations() {
        let (service, state) = service();
        service.register();
        assert_eq!(state.registered.get(), Some(true));
        assert!(state.asked.get());

        let received = Rc::new(RefCell::new(Vec::new()));
        let _subscription = AppNotificationManager.notification_invoked({
            let received = received.clone();
            move |args| received.borrow_mut().push((args.argument().to_string(), args.user_input().clone()))
        });
        let invoked = state.invoked.borrow().clone().expect("register reports the activations");
        invoked(activation("action=reply", "reply\u{1f}On my way\u{1e}"));
        assert_eq!(received.borrow().len(), 1);
        assert_eq!(received.borrow()[0].0, "action=reply");
        assert_eq!(received.borrow()[0].1.get("reply").map(String::as_str), Some("On my way"));

        service.unregister();
        assert_eq!(state.registered.get(), Some(false));
        // A second unregistration does not reach the platform.
        state.registered.set(None);
        service.unregister();
        assert_eq!(state.registered.get(), None);
    }

    #[test]
    fn the_launch_activation_is_given_once() {
        let (service, state) = service();
        *state.launch.borrow_mut() = Some(("open=1".into(), "reply\u{1f}Yes\u{1e}".into()));
        let args = service.take_launch_activation().expect("the activation that started the application");
        assert_eq!(args.argument(), "open=1");
        assert_eq!(args.user_input().get("reply").map(String::as_str), Some("Yes"));
        assert!(service.take_launch_activation().is_none());
    }

    #[test]
    fn show_fails_where_notifications_are_not_allowed_or_are_refused() {
        let (service, state) = service();
        let notification = AppNotificationBuilder::new().add_text("Hello").build_notification();
        assert_eq!(service.show(&notification), Ok(()));
        state.fail.set(true);
        assert_eq!(service.show(&notification), Err(AppNotificationError::Failed("refused".into())));
        assert_eq!(state.shown.borrow().len(), 2);

        state.can_post.set(false);
        assert_eq!(service.show(&notification), Err(AppNotificationError::Disabled));
        state.available.set(false);
        assert_eq!(service.show(&notification), Err(AppNotificationError::NotSupported));
        assert_eq!(state.shown.borrow().len(), 2);
    }

    #[test]
    fn the_removals_the_setting_and_unregister_all_reach_the_platform() {
        let (service, state) = service();
        service.remove_by_id(3);
        service.remove_by_tag("t", None);
        service.remove_by_tag("t", Some("g"));
        service.remove_by_group("g");
        service.remove_all();
        assert_eq!(
            *state.removed.borrow(),
            [
                "Id(3)",
                "Tag { tag: \"t\", group: None }",
                "Tag { tag: \"t\", group: Some(\"g\") }",
                "Group(\"g\")",
                "All",
            ]
        );

        assert!(service.is_supported());
        assert_eq!(service.setting(), AppNotificationSetting::NotDetermined);

        service.register();
        service.unregister_all();
        assert_eq!(state.registered.get(), Some(false));
        assert!(state.deleted.get());

        state.available.set(false);
        assert!(!service.is_supported());
        assert_eq!(service.setting(), AppNotificationSetting::Unsupported);
    }
}
