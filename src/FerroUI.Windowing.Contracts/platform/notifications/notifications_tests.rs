//! The notifications of the application over a test double of the platform's service: nothing
//! reaches the notification center of the system.

use super::*;
use ferroui_platform_core::utilities::{DateTime, DateTimeKind};
use ferroui_platform_core::FerroLocator;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// A platform service that records what it is asked to do.
#[derive(Default)]
struct RecordingService {
    supported: Cell<bool>,
    registered: Cell<u32>,
    shown: RefCell<Vec<AppNotification>>,
    removed: RefCell<Vec<String>>,
    unregistered_all: Cell<u32>,
    launch: RefCell<Option<AppNotificationActivatedEventArgs>>,
    setting: Cell<Option<AppNotificationSetting>>,
    /// The names and icons of `register_with`; with `identity_on_registration` the registration
    /// gives the application the identity it lacked, as on Windows.
    registered_with: RefCell<Vec<(String, Option<String>)>>,
    channels: RefCell<Vec<AppNotificationChannel>>,
    identity_on_registration: Cell<bool>,
}

impl IAppNotificationManagerImpl for RecordingService {
    fn is_supported(&self) -> bool {
        self.supported.get()
    }

    fn register(&self) {
        self.registered.set(self.registered.get() + 1);
    }

    fn register_with(&self, display_name: &str, icon_uri: Option<&str>) -> Result<(), AppNotificationError> {
        self.registered_with.borrow_mut().push((display_name.to_string(), icon_uri.map(str::to_string)));
        if self.identity_on_registration.get() {
            self.supported.set(true);
        }
        if !self.supported.get() {
            return Err(AppNotificationError::NotSupported);
        }
        self.register();
        Ok(())
    }

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        self.shown.borrow_mut().push(notification.clone());
        Ok(())
    }

    fn remove_by_id(&self, id: u32) {
        self.removed.borrow_mut().push(format!("id {id}"));
    }

    fn remove_by_tag(&self, tag: &str, group: Option<&str>) {
        self.removed.borrow_mut().push(format!("tag {tag} {group:?}"));
    }

    fn remove_by_group(&self, group: &str) {
        self.removed.borrow_mut().push(format!("group {group}"));
    }

    fn remove_all(&self) {
        self.removed.borrow_mut().push("all".into());
    }

    fn create_channel(&self, channel: &AppNotificationChannel) {
        self.channels.borrow_mut().push(channel.clone());
    }

    fn delete_channel(&self, id: &str) {
        self.channels.borrow_mut().retain(|channel| channel.id() != id);
    }

    fn unregister_all(&self) {
        self.unregistered_all.set(self.unregistered_all.get() + 1);
    }

    fn setting(&self) -> AppNotificationSetting {
        self.setting.get().unwrap_or(AppNotificationSetting::Enabled)
    }

    fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
        self.launch.borrow_mut().take()
    }
}

/// Runs a future that completes at once.
fn ready<T>(mut future: std::pin::Pin<Box<dyn std::future::Future<Output = T>>>) -> T {
    let waker = std::task::Waker::noop();
    match future.as_mut().poll(&mut std::task::Context::from_waker(waker)) {
        std::task::Poll::Ready(value) => value,
        std::task::Poll::Pending => panic!("the future is pending"),
    }
}

/// Runs `test` with `service` registered in a scope of the locator.
fn with_service(supported: bool, test: impl FnOnce(&RecordingService)) {
    let scope = FerroLocator::enter_scope();
    let service = Rc::new(RecordingService::default());
    service.supported.set(supported);
    register_app_notification_manager_impl(service.clone());
    test(&service);
    scope.dispose();
}

#[test]
fn without_a_service_notifications_are_not_supported() {
    let scope = FerroLocator::enter_scope();
    assert!(app_notification_manager_impl().is_none());
    assert!(!AppNotificationManager::is_supported());
    let mut notification = AppNotificationBuilder::new().add_text("Title").build_notification();
    assert_eq!(
        AppNotificationManager::default().show(&mut notification),
        Err(AppNotificationError::NotSupported)
    );
    assert_eq!(notification.id(), 0);
    scope.dispose();
}

#[test]
fn a_service_that_cannot_show_notifications_is_not_used() {
    with_service(false, |service| {
        let manager = AppNotificationManager::default();
        assert!(!AppNotificationManager::is_supported());
        manager.register();
        let mut notification = AppNotificationBuilder::new().add_text("Title").build_notification();
        assert_eq!(manager.show(&mut notification), Err(AppNotificationError::NotSupported));
        manager.remove_all();
        assert_eq!(service.registered.get(), 0);
        assert!(service.shown.borrow().is_empty());
        assert!(service.removed.borrow().is_empty());
    });
}

#[test]
fn show_gives_each_notification_an_id_and_passes_it_to_the_service() {
    with_service(true, |service| {
        let manager = AppNotificationManager::default();
        assert!(AppNotificationManager::is_supported());
        manager.register();
        assert_eq!(service.registered.get(), 1);
        let mut first = AppNotificationBuilder::new().add_text("First").build_notification();
        let mut second = AppNotificationBuilder::new().add_text("Second").build_notification();
        manager.show(&mut first).unwrap();
        manager.show(&mut second).unwrap();
        assert_ne!(first.id(), 0);
        assert_ne!(first.id(), second.id());
        // A notification shown again keeps its id (it replaces itself).
        let id = first.id();
        manager.show(&mut first).unwrap();
        assert_eq!(first.id(), id);
        let shown = service.shown.borrow();
        assert_eq!(shown.len(), 3);
        assert_eq!(shown[0].title(), "First");
        assert_eq!(shown[0].id(), id);
    });
}

#[test]
fn remove_calls_reach_the_service() {
    with_service(true, |service| {
        let manager = AppNotificationManager::default();
        manager.remove_by_id(7);
        manager.remove_by_tag("download");
        manager.remove_by_tag_and_group("download", "files");
        manager.remove_by_group("files");
        manager.remove_all();
        assert_eq!(
            *service.removed.borrow(),
            [
                "id 7",
                "tag download None",
                "tag download Some(\"files\")",
                "group files",
                "all"
            ]
        );
    });
}

#[test]
fn notification_invoked_reaches_the_handlers_until_they_are_dropped() {
    let manager = AppNotificationManager::default();
    let received = Rc::new(RefCell::new(Vec::new()));
    let sink = received.clone();
    let subscription = manager.notification_invoked(move |args| {
        sink.borrow_mut().push((args.argument().to_string(), args.user_input().clone()));
    });
    let mut input = BTreeMap::new();
    input.insert("comment".to_string(), "Nice".to_string());
    AppNotificationManager::raise_notification_invoked(&AppNotificationActivatedEventArgs::new(
        "action=submit_survey",
        input.clone(),
    ));
    drop(subscription);
    AppNotificationManager::raise_notification_invoked(&AppNotificationActivatedEventArgs::default());
    assert_eq!(*received.borrow(), [("action=submit_survey".to_string(), input)]);
}

#[test]
fn arguments_are_escaped_and_parsed_back() {
    let button = AppNotificationButton::new("Open")
        .add_argument("action", "open;file=a%b")
        .add_argument("flag", "");
    assert_eq!(button.argument_string(), "action=open%3Bfile%3Da%25b;flag");
    let args = AppNotificationActivatedEventArgs::new(button.argument_string(), BTreeMap::new());
    assert_eq!(
        args.arguments(),
        [("action".to_string(), "open;file=a%b".to_string()), ("flag".to_string(), String::new())]
    );
}

#[test]
fn the_builder_keeps_what_the_notification_shows() {
    let notification = AppNotificationBuilder::new()
        .add_text("Survey")
        .add_text("Please select your satisfaction level")
        .add_text("and leave a comment.")
        .set_attribution_text("WinUI gallery")
        .set_app_logo_override("file:///logo.png", AppNotificationImageCrop::Circle)
        .set_audio_event(AppNotificationSoundEvent::IM)
        .add_combo_box(
            AppNotificationComboBox::new("satisfaction")
                .add_item("1", "Bad")
                .add_item("2", "Good")
                .set_selected_item("2"),
        )
        .add_text_box("comment", "Leave a comment here...", "")
        .add_button(AppNotificationButton::new("Submit").add_argument("action", "submit_survey"))
        .set_tag("survey")
        .set_group("feedback")
        .build_notification();
    assert_eq!(notification.title(), "Survey");
    assert_eq!(notification.body(), "Please select your satisfaction level\nand leave a comment.");
    assert_eq!(notification.attribution_text(), Some("WinUI gallery"));
    assert_eq!(
        notification.app_logo_override(),
        Some(("file:///logo.png", AppNotificationImageCrop::Circle))
    );
    assert_eq!(notification.audio_event(), Some(AppNotificationSoundEvent::IM));
    assert!(notification.has_inputs());
    assert_eq!(notification.combo_boxes()[0].selected_item(), Some("2"));
    assert_eq!(notification.text_boxes()[0].placeholder_text(), "Leave a comment here...");
    assert_eq!(notification.buttons()[0].argument_string(), "action=submit_survey");
    assert_eq!((notification.tag(), notification.group()), ("survey", "feedback"));
    assert!(!AppNotificationBuilder::new().add_text("Plain").build_notification().has_inputs());
}

#[test]
fn the_payload_is_the_xml_of_a_windows_notification() {
    let time = DateTime::new_with_time(2026, 11, 27, 10, 30, 5).specify_kind(DateTimeKind::Utc);
    let notification = AppNotificationBuilder::new()
        .add_text("Harbor <Scene>")
        .add_text("Boats & \"water\"")
        .set_attribution_text("Gallery")
        .set_app_logo_override("https://example.com/logo.png", AppNotificationImageCrop::Circle)
        // Windows cannot load this one: it is left out.
        .set_hero_image("ferres://Gallery/Assets/hero.jpg")
        .set_time_stamp(time)
        .add_argument("page", "harbor")
        .add_progress_bar(
            AppNotificationProgressBar::new()
                .set_title("Demo")
                .set_value(0.6)
                .set_value_string_override("60%")
                .set_status("In progress..."),
        )
        .add_combo_box(AppNotificationComboBox::new("level").add_item("1", "Bad").set_selected_item("1"))
        .add_text_box("comment", "Comment", "")
        .add_button(AppNotificationButton::new("Submit").add_argument("action", "submit").set_input_id("comment"))
        .set_audio_event(AppNotificationSoundEvent::Alarm)
        .set_scenario(AppNotificationScenario::Reminder)
        .build_notification();
    assert_eq!(
        notification.payload(),
        concat!(
            "<toast launch=\"page=harbor\" scenario=\"reminder\" displayTimestamp=\"2026-11-27T10:30:05Z\">",
            "<visual><binding template=\"ToastGeneric\">",
            "<text>Harbor &lt;Scene&gt;</text><text>Boats &amp; &quot;water&quot;</text>",
            "<text placement=\"attribution\">Gallery</text>",
            "<image placement=\"appLogoOverride\" src=\"https://example.com/logo.png\" hint-crop=\"circle\"/>",
            "<progress title=\"Demo\" value=\"0.6\" valueStringOverride=\"60%\" status=\"In progress...\"/>",
            "</binding></visual><actions>",
            "<input type=\"text\" id=\"comment\" placeHolderContent=\"Comment\"/>",
            "<input type=\"selection\" id=\"level\" defaultInput=\"1\"><selection id=\"1\" content=\"Bad\"/></input>",
            "<action content=\"Submit\" arguments=\"action=submit\" hint-inputId=\"comment\"/>",
            "</actions><audio src=\"ms-winsoundevent:Notification.Looping.Alarm\"/></toast>"
        )
    );
    let muted = AppNotificationBuilder::new().add_text("Quiet").mute_audio().build_notification();
    assert_eq!(
        muted.payload(),
        "<toast><visual><binding template=\"ToastGeneric\"><text>Quiet</text></binding></visual>\
         <audio silent=\"true\"/></toast>"
    );
}

#[test]
fn the_payload_has_the_header_the_sound_and_the_background_activation() {
    let notification = AppNotificationBuilder::new()
        .add_text("Ada")
        .add_header(AppNotificationHeader::new("chat-9", "Walkers & talkers").add_argument("chat", "9"))
        .set_audio_uri("ms-appx:///Sounds/message.wav")
        .add_button(
            AppNotificationButton::new("Mark as read")
                .add_argument("action", "read")
                .set_activation_type(AppNotificationActivationType::Background),
        )
        // A URI is opened by the system, whatever the activation of the button.
        .add_button(
            AppNotificationButton::new("Open")
                .set_invoke_uri("https://example.com/")
                .set_activation_type(AppNotificationActivationType::Background),
        )
        .build_notification();
    assert_eq!(
        notification.payload(),
        concat!(
            "<toast><header id=\"chat-9\" title=\"Walkers &amp; talkers\" arguments=\"chat=9\"/>",
            "<visual><binding template=\"ToastGeneric\"><text>Ada</text></binding></visual><actions>",
            "<action content=\"Mark as read\" arguments=\"action=read\" activationType=\"background\"/>",
            "<action content=\"Open\" arguments=\"https://example.com/\" activationType=\"protocol\"/>",
            "</actions><audio src=\"ms-appx:///Sounds/message.wav\"/></toast>"
        )
    );
    // Windows plays no sound of another scheme: the notification has the default one.
    let file = AppNotificationBuilder::new().add_text("A").set_audio_uri("file:///message.wav").build_notification();
    assert_eq!(file.audio_uri(), Some("file:///message.wav"));
    assert!(!file.payload().contains("<audio"), "{}", file.payload());
}

#[test]
fn the_last_sound_that_was_set_is_the_sound() {
    let uri = || AppNotificationBuilder::new().set_audio_uri("ms-appx:///message.wav");
    let event = uri().set_audio_event(AppNotificationSoundEvent::IM).build_notification();
    assert_eq!((event.audio_event(), event.audio_uri()), (Some(AppNotificationSoundEvent::IM), None));
    let muted = uri().mute_audio().build_notification();
    assert!(muted.is_audio_muted());
    assert!(muted.payload().contains("<audio silent=\"true\"/>"), "{}", muted.payload());
    let again = AppNotificationBuilder::new()
        .set_audio_event(AppNotificationSoundEvent::IM)
        .mute_audio()
        .set_audio_uri("ms-appx:///message.wav")
        .build_notification();
    assert_eq!((again.audio_event(), again.audio_uri()), (None, Some("ms-appx:///message.wav")));
    assert!(!again.is_audio_muted());
}

#[test]
fn a_conversation_keeps_its_messages_and_who_wrote_them() {
    let time = DateTime::new_with_time(2026, 11, 27, 10, 30, 5).specify_kind(DateTimeKind::Utc);
    let ada = AppNotificationPerson::new("7", "Ada").set_image("file:///pictures/ada.png");
    let notification = AppNotificationBuilder::new()
        .add_text("Walkers")
        .set_channel_id("groups")
        .set_conversation(
            AppNotificationConversation::new("9")
                .set_title("Walkers")
                .set_group_conversation(true)
                .set_user_name("You")
                .set_image("file:///pictures/walkers.png")
                .add_message(AppNotificationMessage::new("Lunch?").set_sender(ada.clone()).set_time_stamp(time))
                .add_message(AppNotificationMessage::new("Yes")),
        )
        .build_notification();
    assert_eq!(notification.channel_id(), Some("groups"));
    let conversation = notification.conversation().unwrap();
    assert_eq!((conversation.id(), conversation.title()), ("9", Some("Walkers")));
    assert!(conversation.is_group_conversation());
    assert_eq!((conversation.user_name(), conversation.image()), (Some("You"), Some("file:///pictures/walkers.png")));
    let messages = conversation.messages();
    assert_eq!((messages[0].text(), messages[0].time_stamp(), messages[0].sender()), ("Lunch?", Some(time), Some(&ada)));
    assert_eq!((ada.id(), ada.name(), ada.image()), ("7", "Ada", Some("file:///pictures/ada.png")));
    // A message without a sender is of the user.
    assert_eq!((messages[1].text(), messages[1].time_stamp(), messages[1].sender()), ("Yes", None, None));
    // The texts of the notification stand for the conversation where a platform has none.
    assert_eq!(notification.title(), "Walkers");
}

#[test]
fn channels_reach_a_service_that_can_show_notifications() {
    let channel = AppNotificationChannel::new("groups", "Groups", AppNotificationChannelImportance::High)
        .set_description("Messages of groups")
        .set_sound("content://media/internal/audio/media/7")
        .set_vibration(true)
        .set_shows_badge(false);
    assert_eq!((channel.id(), channel.name(), channel.description()), ("groups", "Groups", Some("Messages of groups")));
    assert_eq!(channel.importance(), AppNotificationChannelImportance::High);
    assert_eq!(channel.sound(), Some("content://media/internal/audio/media/7"));
    assert!(channel.vibration() && !channel.shows_badge());
    with_service(true, |service| {
        let manager = AppNotificationManager::default();
        manager.create_channel(&channel);
        assert_eq!(*service.channels.borrow(), [channel.clone()]);
        manager.delete_channel("groups");
        assert!(service.channels.borrow().is_empty());
    });
    with_service(false, |service| {
        AppNotificationManager::default().create_channel(&channel);
        assert!(service.channels.borrow().is_empty());
    });
    // A platform without channels ignores them.
    let bundled = BundledService { supported: true, registered: Cell::new(0) };
    bundled.create_channel(&channel);
    bundled.delete_channel("groups");
}

#[test]
fn the_platform_waits_for_the_handlers_and_the_deferrals_of_an_activation() {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    let completed = Arc::new(AtomicU32::new(0));
    let activation = || {
        let counter = completed.clone();
        AppNotificationActivatedEventArgs::new("action=read", BTreeMap::new())
            .with_completion(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            })
    };
    let count = || completed.load(Ordering::SeqCst);

    // Without a deferral, until the handlers returned.
    let args = activation();
    assert_eq!(args, AppNotificationActivatedEventArgs::new("action=read", BTreeMap::new()));
    AppNotificationManager::raise_notification_invoked(&args);
    assert_eq!(count(), 0);
    drop(args);
    assert_eq!(count(), 1);

    // Until the last deferral is complete; one that is dropped is complete too.
    let deferrals = Rc::new(RefCell::new(Vec::new()));
    let taken = deferrals.clone();
    let manager = AppNotificationManager::default();
    let _subscription =
        manager.notification_invoked(move |args| taken.borrow_mut().extend([args.get_deferral(), args.get_deferral()]));
    AppNotificationManager::raise_notification_invoked(&activation());
    assert_eq!(count(), 1);
    let second = deferrals.borrow_mut().pop().unwrap();
    second.complete();
    assert_eq!(count(), 1);
    deferrals.borrow_mut().clear();
    assert_eq!(count(), 2);

    // A platform that does not wait gives deferrals that do nothing.
    AppNotificationActivatedEventArgs::default().get_deferral().complete();
    assert_eq!(count(), 2);

    // The activation that started the application is kept without keeping the platform waiting.
    with_service(true, |service| {
        service.launch.replace(Some(activation()));
        manager.register();
        assert_eq!(manager.launch_activated_event_args().unwrap().argument(), "action=read");
        deferrals.borrow_mut().clear();
        assert_eq!(count(), 3);
    });
}

#[test]
fn the_progress_value_is_clamped() {
    assert_eq!(AppNotificationProgressBar::new().set_value(1.5).value(), 1.0);
    assert_eq!(AppNotificationProgressBar::new().set_value(f64::NAN).value(), 0.0);
}

#[test]
fn register_raises_and_keeps_the_click_that_started_the_application() {
    with_service(true, |service| {
        let launch = AppNotificationActivatedEventArgs::new("action=open;id=7", BTreeMap::new());
        service.launch.replace(Some(launch.clone()));
        let received = Rc::new(RefCell::new(Vec::new()));
        let sink = received.clone();
        let manager = AppNotificationManager::default();
        let _subscription = manager.notification_invoked(move |args| sink.borrow_mut().push(args.clone()));

        manager.register();
        assert_eq!(*received.borrow(), [launch.clone()]);
        assert_eq!(manager.launch_activated_event_args(), Some(launch));
        // The platform gives it once: registering again raises nothing more.
        manager.register();
        assert_eq!(received.borrow().len(), 1);
    });
}

#[test]
fn the_setting_and_the_permission_come_from_the_service() {
    with_service(true, |service| {
        let manager = AppNotificationManager::default();
        assert_eq!(manager.setting(), AppNotificationSetting::Enabled);
        assert!(ready(manager.request_permission()));
        service.setting.set(Some(AppNotificationSetting::NotDetermined));
        assert_eq!(manager.setting(), AppNotificationSetting::NotDetermined);
        // The default request answers with the setting.
        assert!(!ready(manager.request_permission()));
        manager.unregister_all();
        assert_eq!(service.unregistered_all.get(), 1);
    });
    let scope = FerroLocator::enter_scope();
    let manager = AppNotificationManager::default();
    assert_eq!(manager.setting(), AppNotificationSetting::Unsupported);
    assert!(!ready(manager.request_permission()));
    scope.dispose();
}

#[test]
fn the_payload_has_the_inline_image_and_the_looks_of_the_buttons() {
    let notification = AppNotificationBuilder::new()
        .add_text("Title")
        .set_inline_image("https://example.com/inline.png", AppNotificationImageCrop::Circle)
        .add_button(
            AppNotificationButton::new("Delete")
                .add_argument("action", "delete")
                .set_button_style(AppNotificationButtonStyle::Critical)
                .set_tool_tip("Deletes the message")
                .set_icon("ms-appx:///Assets/delete.png"),
        )
        .add_button(AppNotificationButton::new("Docs").set_invoke_uri("https://example.com/docs"))
        .build_notification();
    let payload = notification.payload();
    assert!(payload.starts_with("<toast useButtonStyle=\"true\">"), "{payload}");
    assert!(payload.contains("<image src=\"https://example.com/inline.png\" hint-crop=\"circle\"/>"), "{payload}");
    assert!(
        payload.contains(
            "<action content=\"Delete\" arguments=\"action=delete\" imageUri=\"ms-appx:///Assets/delete.png\" \
             hint-toolTip=\"Deletes the message\" hint-buttonStyle=\"Critical\"/>"
        ),
        "{payload}"
    );
    assert!(
        payload.contains("<action content=\"Docs\" arguments=\"https://example.com/docs\" activationType=\"protocol\"/>"),
        "{payload}"
    );
}

#[test]
fn encoded_arguments_are_added_in_their_order() {
    let notification = AppNotificationBuilder::new()
        .add_encoded_arguments("conversation=9813;text=a%3Bb%3Dc;flag")
        .add_button(AppNotificationButton::new("Open").add_encoded_arguments("action=open"))
        .build_notification();
    assert_eq!(
        notification.arguments(),
        [
            ("conversation".to_string(), "9813".to_string()),
            ("text".to_string(), "a;b=c".to_string()),
            ("flag".to_string(), String::new()),
        ]
    );
    assert_eq!(notification.argument_string(), "conversation=9813;text=a%3Bb%3Dc;flag");
    assert_eq!(notification.buttons()[0].argument_string(), "action=open");
}

#[test]
fn the_properties_of_the_notification_keep_their_values() {
    let mut notification = AppNotificationBuilder::new().add_text("Title").build_notification();
    assert_eq!(notification.priority(), AppNotificationPriority::Default);
    assert!(!notification.suppress_display() && !notification.expires_on_reboot());
    let expiration = DateTime::new_with_time(2026, 12, 24, 18, 0, 0).specify_kind(DateTimeKind::Utc);
    notification.set_priority(AppNotificationPriority::High);
    notification.set_expiration(Some(expiration));
    notification.set_expires_on_reboot(true);
    notification.set_suppress_display(true);
    assert_eq!(notification.priority(), AppNotificationPriority::High);
    assert_eq!(notification.expiration(), Some(expiration));
    assert!(notification.expires_on_reboot() && notification.suppress_display());
}

/// A service that keeps the default `register_with`: a platform whose applications have the name
/// and icon of their bundle.
struct BundledService {
    supported: bool,
    registered: Cell<u32>,
}

impl IAppNotificationManagerImpl for BundledService {
    fn is_supported(&self) -> bool {
        self.supported
    }

    fn register(&self) {
        self.registered.set(self.registered.get() + 1);
    }

    fn show(&self, _notification: &AppNotification) -> Result<(), AppNotificationError> {
        Ok(())
    }

    fn remove_by_id(&self, _id: u32) {}

    fn remove_by_tag(&self, _tag: &str, _group: Option<&str>) {}

    fn remove_by_group(&self, _group: &str) {}

    fn remove_all(&self) {}
}

#[test]
fn register_with_gives_the_service_the_name_and_the_icon() {
    // A service that is not supported before the registration is asked to register: the
    // registration is what gives an unpackaged Windows application its identity.
    with_service(false, |service| {
        service.identity_on_registration.set(true);
        let launch = AppNotificationActivatedEventArgs::new("action=open", BTreeMap::new());
        service.launch.replace(Some(launch.clone()));
        let received = Rc::new(RefCell::new(Vec::new()));
        let sink = received.clone();
        let manager = AppNotificationManager;
        let _subscription = manager.notification_invoked(move |args| sink.borrow_mut().push(args.clone()));

        assert!(!AppNotificationManager::is_supported());
        manager.register_with("Contoso Mail", Some("file:///C:/Contoso/mail.png")).unwrap();
        assert!(AppNotificationManager::is_supported());
        assert_eq!(
            *service.registered_with.borrow(),
            [("Contoso Mail".to_string(), Some("file:///C:/Contoso/mail.png".to_string()))]
        );
        assert_eq!(service.registered.get(), 1);
        // The click that started the application is raised and kept, as by `register`.
        assert_eq!(received.borrow().len(), 1);
        assert_eq!(received.borrow()[0], launch);
        assert_eq!(manager.launch_activated_event_args(), Some(launch));
    });
    with_service(false, |service| {
        let manager = AppNotificationManager;
        assert_eq!(manager.register_with("Contoso Mail", None), Err(AppNotificationError::NotSupported));
        assert_eq!(service.registered_with.borrow().len(), 1);
        assert_eq!(service.registered.get(), 0);
    });
    let scope = FerroLocator::enter_scope();
    assert_eq!(
        AppNotificationManager.register_with("Contoso Mail", None),
        Err(AppNotificationError::NotSupported)
    );
    scope.dispose();
}

#[test]
fn the_default_register_with_ignores_the_name_and_registers() {
    for supported in [true, false] {
        let scope = FerroLocator::enter_scope();
        let service = Rc::new(BundledService { supported, registered: Cell::new(0) });
        register_app_notification_manager_impl(service.clone());
        let result = AppNotificationManager.register_with("Contoso Mail", None);
        if supported {
            assert_eq!(result, Ok(()));
            assert_eq!(service.registered.get(), 1);
        } else {
            assert_eq!(result, Err(AppNotificationError::NotSupported));
            assert_eq!(service.registered.get(), 0);
        }
        scope.dispose();
    }
}

#[test]
fn the_payload_has_the_alternate_texts_of_the_images() {
    let notification = AppNotificationBuilder::new()
        .add_text("Harbor")
        .set_app_logo_override_with_alternate_text(
            "https://example.com/logo.png",
            AppNotificationImageCrop::Circle,
            "Logo of \"Harbor\"",
        )
        .set_hero_image_with_alternate_text("https://example.com/hero.png", "Boats in the harbor")
        .set_inline_image_with_alternate_text("https://example.com/inline.png", AppNotificationImageCrop::Default, "A map")
        .build_notification();
    assert_eq!(notification.app_logo_override_alternate_text(), Some("Logo of \"Harbor\""));
    assert_eq!(notification.hero_image_alternate_text(), Some("Boats in the harbor"));
    assert_eq!(notification.inline_image_alternate_text(), Some("A map"));
    let payload = notification.payload();
    assert!(
        payload.contains(
            "<image placement=\"appLogoOverride\" src=\"https://example.com/logo.png\" hint-crop=\"circle\" \
             alt=\"Logo of &quot;Harbor&quot;\"/>"
        ),
        "{payload}"
    );
    assert!(
        payload.contains("<image placement=\"hero\" src=\"https://example.com/hero.png\" alt=\"Boats in the harbor\"/>"),
        "{payload}"
    );
    assert!(payload.contains("<image src=\"https://example.com/inline.png\" alt=\"A map\"/>"), "{payload}");

    // An image set again without one has no alternate text.
    let replaced = AppNotificationBuilder::new()
        .set_hero_image_with_alternate_text("https://example.com/hero.png", "Boats")
        .set_hero_image("https://example.com/other.png")
        .build_notification();
    assert_eq!(replaced.hero_image_alternate_text(), None);
    assert!(!replaced.payload().contains("alt="));
}

#[test]
fn the_payload_leaves_out_the_characters_xml_does_not_allow() {
    let notification = AppNotificationBuilder::new().add_text("line\nnext\u{1}\ttab").build_notification();
    assert_eq!(
        notification.payload(),
        "<toast><visual><binding template=\"ToastGeneric\"><text>line\nnext\ttab</text></binding></visual></toast>"
    );
}
