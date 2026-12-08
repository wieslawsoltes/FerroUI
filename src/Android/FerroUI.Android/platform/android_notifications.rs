//! The notifications of Android for `AppNotificationManager` (#1867, docs/porting/
//! native-os-integration.md, section 3.10): three channels (default, important, silent), the
//! notification of the platform's `Notification.Builder`, buttons with `RemoteInput` text boxes,
//! the `POST_NOTIFICATIONS` permission (API 33) and a `PendingIntent` back to the main activity
//! with the arguments, which also starts the application from a cold start
//! (`org.ferroui.android.FerroNotifications`). An application-wide service, bound with `to_lazy`
//! so that it is created on first use.

use ferroui_controls::app_notifications::{
    AppNotification, AppNotificationActivatedEventArgs, AppNotificationError, AppNotificationImage,
    AppNotificationPriority, AppNotificationScenario, AppNotificationSetting,
};
use ferroui_controls::platform::{AppNotificationRemoval, INotificationImpl};
use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

/// The flags of a notification, as `FerroNotifications` reads them.
pub(crate) const FLAG_HIGH: i32 = 1;
pub(crate) const FLAG_SILENT: i32 = 2;
pub(crate) const FLAG_SUPPRESS_DISPLAY: i32 = 4;
pub(crate) const FLAG_SHOW_WHEN: i32 = 8;

/// A button of a notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ButtonSpec {
    pub title: String,
    /// The encoded arguments of the button.
    pub argument: String,
    /// The text box the button sends (a reply), by its id.
    pub input: Option<String>,
}

/// What the notification of the platform shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NotificationSpec {
    pub id: i32,
    pub tag: Option<String>,
    pub group: Option<String>,
    /// The first line of text.
    pub title: Option<String>,
    /// The other lines of text.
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
    pub flags: i32,
    /// `Notification.CATEGORY_*`.
    pub category: Option<&'static str>,
    /// The logo and the hero image, as `file:` or `content:` URIs.
    pub large_icon: Option<String>,
    pub big_picture: Option<String>,
}

/// Milliseconds since 1970 of a time; 0 before.
fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
}

/// The URI of an image the platform can read itself.
fn image_uri(image: Option<&AppNotificationImage>) -> Option<String> {
    let uri = image?.uri().absolute_uri().to_string();
    (uri.starts_with("file:") || uri.starts_with("content:")).then_some(uri)
}

/// What the platform shows for a notification, at `now`.
pub(crate) fn notification_spec(notification: &AppNotification, now: SystemTime) -> NotificationSpec {
    let mut lines = notification.text().iter().filter(|line| !line.is_empty());
    let title = lines.next().cloned();
    let body: Vec<&String> = lines.collect();
    let body = (!body.is_empty()).then(|| body.iter().map(|line| line.as_str()).collect::<Vec<_>>().join("\n"));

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
    let category = match notification.scenario() {
        AppNotificationScenario::Default => None,
        AppNotificationScenario::Reminder => Some("reminder"),
        AppNotificationScenario::Alarm => Some("alarm"),
        AppNotificationScenario::IncomingCall => Some("call"),
        AppNotificationScenario::Urgent => Some("msg"),
    };
    let timeout_millis = notification
        .expiration()
        .and_then(|expiration| expiration.duration_since(now).ok())
        .map_or(0, |duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX).max(1));

    let inputs: Vec<(String, String)> = notification
        .text_boxes()
        .iter()
        .filter(|text_box| notification.buttons().iter().any(|button| button.input_id() == Some(text_box.id.as_str())))
        .map(|text_box| {
            let label = text_box.place_holder_text.clone().or_else(|| text_box.title.clone()).unwrap_or_default();
            (text_box.id.clone(), label)
        })
        .collect();
    let buttons = notification
        .buttons()
        .iter()
        .map(|button| ButtonSpec {
            title: button.content().to_string(),
            argument: button.argument(),
            input: button.input_id().filter(|id| inputs.iter().any(|(input, _)| input == id)).map(str::to_string),
        })
        .collect();

    NotificationSpec {
        id: notification.id() as i32,
        tag: notification.tag().filter(|tag| !tag.is_empty()).map(str::to_string),
        group: notification.group().filter(|group| !group.is_empty()).map(str::to_string),
        title,
        body,
        attribution: notification.attribution_text().map(str::to_string),
        argument: notification.argument(),
        buttons,
        inputs,
        when_millis: notification.time_stamp().map_or(0, millis),
        timeout_millis,
        flags,
        category,
        large_icon: image_uri(notification.app_logo_override()),
        big_picture: image_uri(notification.hero_image()),
    }
}

/// A removal as `FerroNotifications.remove` reads it: the kind, the id, the tag and the group.
pub(crate) fn removal_args(removal: &AppNotificationRemoval) -> (i32, i32, Option<&str>, Option<&str>) {
    match removal {
        AppNotificationRemoval::Id(id) => (0, *id as i32, None, None),
        AppNotificationRemoval::Tag(tag) => (1, 0, Some(tag), None),
        AppNotificationRemoval::TagAndGroup { tag, group } => (2, 0, Some(tag), Some(group)),
        AppNotificationRemoval::Group(group) => (3, 0, None, Some(group)),
        AppNotificationRemoval::All => (4, 0, None, None),
    }
}

/// The setting of what `FerroNotifications.setting` answers.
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

/// An activation from what `FerroNotifications` reports: the encoded arguments, and the text of
/// the text boxes (id, unit separator, text, record separator, for each).
pub(crate) fn activation(argument: &str, inputs: &str) -> AppNotificationActivatedEventArgs {
    let user_input: HashMap<String, String> = inputs
        .split(RECORD)
        .filter_map(|record| record.split_once(UNIT))
        .map(|(id, text)| (id.to_string(), text.to_string()))
        .collect();
    AppNotificationActivatedEventArgs::new(argument, user_input)
}

/// What the notifications ask of the Java side.
pub(crate) trait INotificationHost {
    /// Creates the channels and receives the activations; `None` stops receiving them.
    fn register(&self, invoked: Option<Rc<dyn Fn(AppNotificationActivatedEventArgs)>>);
    fn delete_channels(&self);
    /// The arguments and the text boxes of the activation that started the application, once.
    fn take_launch_activation(&self) -> Option<(String, String)>;
    /// `FerroNotifications.setting`.
    fn setting(&self) -> i32;
    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>>;
    fn show(&self, spec: &NotificationSpec) -> Result<(), String>;
    fn remove(&self, removal: &AppNotificationRemoval) -> Result<(), String>;
}

/// The notification service of Android.
pub(crate) struct AndroidNotifications {
    host: Box<dyn INotificationHost>,
    /// The time, for the expiration; the clock in the tests.
    now: Box<dyn Fn() -> SystemTime>,
    registered: RefCell<bool>,
}

impl AndroidNotifications {
    pub(crate) fn new(host: Box<dyn INotificationHost>, now: Box<dyn Fn() -> SystemTime>) -> Rc<Self> {
        Rc::new(Self { host, now, registered: RefCell::new(false) })
    }
}

impl INotificationImpl for AndroidNotifications {
    fn register(&self, invoked: Rc<dyn Fn(AppNotificationActivatedEventArgs)>) -> Result<(), AppNotificationError> {
        self.host.register(Some(invoked));
        *self.registered.borrow_mut() = true;
        Ok(())
    }

    fn unregister(&self) {
        if self.registered.replace(false) {
            self.host.register(None);
        }
    }

    fn unregister_all(&self) {
        self.unregister();
        self.host.delete_channels();
    }

    fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
        self.host.take_launch_activation().map(|(argument, inputs)| activation(&argument, &inputs))
    }

    fn setting(&self) -> AppNotificationSetting {
        setting_of(self.host.setting())
    }

    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
        self.host.request_permission()
    }

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        let spec = notification_spec(notification, (self.now)());
        self.host.show(&spec).map_err(AppNotificationError::Platform)
    }

    fn remove(&self, removal: AppNotificationRemoval) -> Result<(), AppNotificationError> {
        self.host.remove(&removal).map_err(AppNotificationError::Platform)
    }
}

#[cfg(target_os = "android")]
pub(crate) use imp::ApplicationNotificationHost;

#[cfg(target_os = "android")]
mod imp {
    use super::{activation, removal_args, INotificationHost, NotificationSpec};
    use crate::ferro_activity::FerroActivity;
    use crate::interop::java::{
        call_static_boolean, call_static_int, call_static_object, call_static_void, new_optional_string_array,
        new_string_array, string_array_of, string_of, JavaClass, JavaLocal, JavaObject, JavaValue,
    };
    use crate::interop::java_callback::JavaCallback;
    use crate::interop::natives::sdk_int;
    use ferroui_controls::app_notifications::AppNotificationActivatedEventArgs;
    use ferroui_controls::platform::AppNotificationRemoval;
    use std::cell::RefCell;
    use std::future::Future;
    use std::pin::Pin;
    use std::rc::Rc;

    const FERRO_NOTIFICATIONS: &str = "org/ferroui/android/FerroNotifications";
    const POST_NOTIFICATIONS: &str = "android.permission.POST_NOTIFICATIONS";

    fn class() -> JavaClass {
        JavaClass::find(FERRO_NOTIFICATIONS)
    }

    fn string(text: &Option<String>) -> JavaValue<'_> {
        match text {
            Some(text) => JavaValue::String(text),
            None => JavaValue::Object(None),
        }
    }

    fn message(error: Option<JavaLocal>) -> Result<(), String> {
        match error {
            Some(error) => Err(string_of(&error)),
            None => Ok(()),
        }
    }

    /// The notifications of the application context.
    pub(crate) struct ApplicationNotificationHost {
        context: JavaObject,
        callback: RefCell<Option<JavaCallback>>,
    }

    impl ApplicationNotificationHost {
        pub(crate) fn new(context: JavaObject) -> Self {
            Self { context, callback: RefCell::new(None) }
        }
    }

    impl INotificationHost for ApplicationNotificationHost {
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
                call_static_void(
                    &class(),
                    "ensureChannels",
                    "(Landroid/content/Context;)V",
                    &[JavaValue::Object(Some(&self.context))],
                );
            }
            let handle = callback.as_ref().map_or(0, JavaCallback::handle);
            call_static_void(&class(), "setCallback", "(J)V", &[JavaValue::Long(handle)]);
            let previous = std::mem::replace(&mut *self.callback.borrow_mut(), callback);
            drop(previous);
        }

        fn delete_channels(&self) {
            call_static_void(
                &class(),
                "deleteChannels",
                "(Landroid/content/Context;)V",
                &[JavaValue::Object(Some(&self.context))],
            );
        }

        fn take_launch_activation(&self) -> Option<(String, String)> {
            let values = call_static_object(&class(), "takeLaunchActivation", "()[Ljava/lang/String;", &[])?;
            let values = string_array_of(&values);
            Some((values.first().cloned().unwrap_or_default(), values.get(1).cloned().unwrap_or_default()))
        }

        fn setting(&self) -> i32 {
            call_static_int(
                &class(),
                "setting",
                "(Landroid/content/Context;)I",
                &[JavaValue::Object(Some(&self.context))],
            )
        }

        fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
            let enabled = || {
                call_static_boolean(
                    &class(),
                    "areEnabled",
                    "(Landroid/content/Context;)Z",
                    &[JavaValue::Object(Some(&self.context))],
                )
            };
            if sdk_int() < 33 {
                return Box::pin(std::future::ready(enabled()));
            }
            let Some(activity) = FerroActivity::current_main_activity() else {
                return Box::pin(std::future::ready(enabled()));
            };
            call_static_void(
                &class(),
                "markPermissionAsked",
                "(Landroid/content/Context;)V",
                &[JavaValue::Object(Some(&self.context))],
            );
            crate::platform::platform_support::check_permission(activity.java_object(), POST_NOTIFICATIONS)
        }

        fn show(&self, spec: &NotificationSpec) -> Result<(), String> {
            let titles: Vec<String> = spec.buttons.iter().map(|button| button.title.clone()).collect();
            let arguments: Vec<String> = spec.buttons.iter().map(|button| button.argument.clone()).collect();
            // A button without a text box has a null element.
            let button_inputs: Vec<Option<String>> = spec.buttons.iter().map(|button| button.input.clone()).collect();
            let titles = new_string_array(&titles);
            let arguments = new_string_array(&arguments);
            let button_inputs = new_optional_string_array(&button_inputs);
            let input_ids: Vec<String> = spec.inputs.iter().map(|(id, _)| id.clone()).collect();
            let input_labels: Vec<String> = spec.inputs.iter().map(|(_, label)| label.clone()).collect();
            let input_ids = new_string_array(&input_ids);
            let input_labels = new_string_array(&input_labels);
            let error = call_static_object(
                &class(),
                "show",
                concat!(
                    "(Landroid/content/Context;ILjava/lang/String;Ljava/lang/String;Ljava/lang/String;",
                    "Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;",
                    "[Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;JJI",
                    "Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"
                ),
                &[
                    JavaValue::Object(Some(&self.context)),
                    JavaValue::Int(spec.id),
                    string(&spec.tag),
                    string(&spec.group),
                    string(&spec.title),
                    string(&spec.body),
                    string(&spec.attribution),
                    JavaValue::String(&spec.argument),
                    JavaValue::Object(Some(&titles)),
                    JavaValue::Object(Some(&arguments)),
                    JavaValue::Object(Some(&button_inputs)),
                    JavaValue::Object(Some(&input_ids)),
                    JavaValue::Object(Some(&input_labels)),
                    JavaValue::Long(spec.when_millis),
                    JavaValue::Long(spec.timeout_millis),
                    JavaValue::Int(spec.flags),
                    match spec.category {
                        Some(category) => JavaValue::String(category),
                        None => JavaValue::Object(None),
                    },
                    string(&spec.large_icon),
                    string(&spec.big_picture),
                ],
            );
            message(error)
        }

        fn remove(&self, removal: &AppNotificationRemoval) -> Result<(), String> {
            let (kind, id, tag, group) = removal_args(removal);
            let optional = |text: Option<&str>| match text {
                Some(text) => JavaValue::String(text),
                None => JavaValue::Object(None),
            };
            let error = call_static_object(
                &class(),
                "remove",
                "(Landroid/content/Context;IILjava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[
                    JavaValue::Object(Some(&self.context)),
                    JavaValue::Int(kind),
                    JavaValue::Int(id),
                    optional(tag),
                    optional(group),
                ],
            );
            message(error)
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no system notifications.
    use super::*;
    use ferroui_controls::app_notifications::{
        AppNotificationBuilder, AppNotificationButton, AppNotificationImageCrop,
    };
    use ferroui_base::utilities::{Uri, UriKind};
    use std::cell::Cell;
    use std::time::Duration;

    fn uri(text: &str) -> Uri {
        Uri::new(text, UriKind::Absolute).unwrap()
    }

    #[test]
    fn the_lines_buttons_and_text_boxes_become_the_notification_of_the_platform() {
        let now = UNIX_EPOCH + Duration::from_secs(1_000);
        let mut notification = AppNotificationBuilder::new()
            .add_argument("meeting", "42")
            .add_text("Meeting at 10:00")
            .add_text("Room 4")
            .add_text("Second floor")
            .set_attribution_text("Calendar")
            .set_time_stamp(UNIX_EPOCH + Duration::from_secs(900))
            .set_app_logo_override(uri("file:///data/logo.png"), AppNotificationImageCrop::Circle)
            .set_hero_image(uri("https://example.com/hero.png"))
            .add_text_box("reply", Some("Type a reply".into()), None)
            .add_text_box("unused", None, Some("Unused".into()))
            .add_button(AppNotificationButton::new("Reply").add_argument("action", "reply").set_input_id("reply"))
            .add_button(AppNotificationButton::new("Dismiss").add_argument("action", "dismiss"))
            .set_scenario(AppNotificationScenario::Reminder)
            .set_tag("meeting-42")
            .set_group("calendar")
            .build_notification()
            .unwrap();
        notification.set_expiration(Some(now + Duration::from_secs(60)));

        let spec = notification_spec(&notification, now);
        assert_eq!(spec.title.as_deref(), Some("Meeting at 10:00"));
        assert_eq!(spec.body.as_deref(), Some("Room 4\nSecond floor"));
        assert_eq!(spec.attribution.as_deref(), Some("Calendar"));
        assert_eq!(spec.argument, "meeting=42");
        assert_eq!(
            spec.buttons,
            [
                ButtonSpec { title: "Reply".into(), argument: "action=reply".into(), input: Some("reply".into()) },
                ButtonSpec { title: "Dismiss".into(), argument: "action=dismiss".into(), input: None },
            ]
        );
        // Only a text box that a button sends is shown, as the reply of that button.
        assert_eq!(spec.inputs, [("reply".to_string(), "Type a reply".to_string())]);
        assert_eq!(spec.when_millis, 900_000);
        assert_eq!(spec.timeout_millis, 60_000);
        assert_eq!(spec.flags, FLAG_HIGH | FLAG_SHOW_WHEN);
        assert_eq!(spec.category, Some("reminder"));
        assert_eq!(spec.tag.as_deref(), Some("meeting-42"));
        assert_eq!(spec.group.as_deref(), Some("calendar"));
        // The platform reads files and content; a web image is left out.
        assert_eq!(spec.large_icon.as_deref(), Some("file:///data/logo.png"));
        assert_eq!(spec.big_picture, None);
    }

    #[test]
    fn a_plain_notification_has_the_default_channel_and_nothing_else() {
        let notification = AppNotificationBuilder::new().add_text("Done").mute_audio().build_notification().unwrap();
        let spec = notification_spec(&notification, SystemTime::now());
        assert_eq!(spec.title.as_deref(), Some("Done"));
        assert_eq!(spec.body, None);
        assert_eq!(spec.flags, FLAG_SILENT);
        assert_eq!(spec.category, None);
        assert_eq!(spec.when_millis, 0);
        assert_eq!(spec.timeout_millis, 0);
        assert!(spec.buttons.is_empty() && spec.inputs.is_empty());
        assert_eq!(spec.tag, None);
    }

    #[test]
    fn an_expiration_in_the_past_sets_no_timeout() {
        let now = SystemTime::now();
        let mut notification = AppNotificationBuilder::new().add_text("Old").build_notification().unwrap();
        notification.set_expiration(Some(now - Duration::from_secs(1)));
        notification.set_suppress_display(true);
        notification.set_priority(AppNotificationPriority::High);
        let spec = notification_spec(&notification, now);
        assert_eq!(spec.timeout_millis, 0);
        assert_eq!(spec.flags, FLAG_HIGH | FLAG_SUPPRESS_DISPLAY);
    }

    #[test]
    fn removals_settings_and_activations_are_read() {
        assert_eq!(removal_args(&AppNotificationRemoval::Id(7)), (0, 7, None, None));
        assert_eq!(removal_args(&AppNotificationRemoval::Tag("t".into())), (1, 0, Some("t"), None));
        let both = AppNotificationRemoval::TagAndGroup { tag: "t".into(), group: "g".into() };
        assert_eq!(removal_args(&both), (2, 0, Some("t"), Some("g")));
        assert_eq!(removal_args(&AppNotificationRemoval::Group("g".into())), (3, 0, None, Some("g")));
        assert_eq!(removal_args(&AppNotificationRemoval::All), (4, 0, None, None));

        assert_eq!(setting_of(0), AppNotificationSetting::Enabled);
        assert_eq!(setting_of(1), AppNotificationSetting::DisabledForApplication);
        assert_eq!(setting_of(2), AppNotificationSetting::NotDetermined);

        let args = activation("action=reply;meeting=42", "reply\u{1f}On my way\u{1e}other\u{1f}x\u{1e}");
        assert_eq!(args.argument(), "action=reply;meeting=42");
        assert_eq!(args.arguments().get("meeting").map(String::as_str), Some("42"));
        assert_eq!(args.user_input().get("reply").map(String::as_str), Some("On my way"));
        assert_eq!(args.user_input().len(), 2);
        assert!(activation("", "").user_input().is_empty());
    }

    #[derive(Default)]
    struct HostState {
        registered: Cell<Option<bool>>,
        deleted: Cell<bool>,
        launch: RefCell<Option<(String, String)>>,
        shown: RefCell<Vec<NotificationSpec>>,
        fail: Cell<bool>,
    }

    struct Host(Rc<HostState>);

    impl INotificationHost for Host {
        fn register(&self, invoked: Option<Rc<dyn Fn(AppNotificationActivatedEventArgs)>>) {
            self.0.registered.set(Some(invoked.is_some()));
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
        fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
            Box::pin(std::future::ready(true))
        }
        fn show(&self, spec: &NotificationSpec) -> Result<(), String> {
            self.0.shown.borrow_mut().push(spec.clone());
            if self.0.fail.get() { Err("refused".into()) } else { Ok(()) }
        }
        fn remove(&self, _removal: &AppNotificationRemoval) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn the_service_registers_shows_and_gives_the_launch_activation_once() {
        let state = Rc::new(HostState::default());
        let service = AndroidNotifications::new(Box::new(Host(state.clone())), Box::new(SystemTime::now));
        assert!(service.register(Rc::new(|_| {})).is_ok());
        assert_eq!(state.registered.get(), Some(true));
        assert_eq!(service.setting(), AppNotificationSetting::NotDetermined);

        *state.launch.borrow_mut() = Some(("open=1".into(), String::new()));
        assert_eq!(service.take_launch_activation().map(|args| args.argument().to_string()), Some("open=1".into()));
        assert!(service.take_launch_activation().is_none());

        let notification = AppNotificationBuilder::new().add_text("Hello").build_notification().unwrap();
        assert!(service.show(&notification).is_ok());
        state.fail.set(true);
        assert_eq!(service.show(&notification), Err(AppNotificationError::Platform("refused".into())));
        assert_eq!(state.shown.borrow().len(), 2);
        assert!(service.remove(AppNotificationRemoval::All).is_ok());

        service.unregister_all();
        assert_eq!(state.registered.get(), Some(false));
        assert!(state.deleted.get());
    }
}
