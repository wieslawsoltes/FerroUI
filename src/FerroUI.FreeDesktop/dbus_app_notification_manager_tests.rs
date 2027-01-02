//! The notification service over doubles of the notification server and of the notification
//! portal, on a socket pair: no notification reaches the desktop. The mapping of a notification to
//! both services, and the activations of a Flatpak through `org.freedesktop.Application`.

use super::*;
use crate::test_support::{expect_calls, log, peer_call, pump_until, scope, show, Log, TestConnections};
use ferroui_base::platform::notifications::{
    AppNotificationBuilder, AppNotificationButton, AppNotificationConversation, AppNotificationImageCrop,
    AppNotificationProgressBar, AppNotificationSetting,
};
use ferroui_base::reactive::Subscription;
use ferroui_base::FerroLocator;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

const INTERFACE: &str = "org.freedesktop.Notifications";
const PORTAL_INTERFACE: &str = "org.freedesktop.portal.Notification";
const APPLICATION_INTERFACE: &str = "org.freedesktop.Application";
const APPLICATION_PATH: &str = "/org/example/Chat";

/// A double of the notification server: logs the calls, gives ids from 100, and has
/// `capabilities`.
struct Server {
    next_id: Arc<AtomicU32>,
    capabilities: Vec<String>,
    log: Log,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        _app_icon: &str,
        summary: &str,
        body: &str,
        actions: Vec<String>,
        hints: HashMap<String, zbus::OwnedVariant>,
        expire_timeout: i32,
    ) -> u32 {
        let mut hints: Vec<String> =
            hints.iter().map(|(key, value)| format!("{key}={}", crate::test_support::show(value))).collect();
        hints.sort();
        log(
            &self.log,
            format!(
                "Notify({app_name}, {replaces_id}, {summary}, {body}, [{}], [{}], {expire_timeout})",
                actions.join(","),
                hints.join(",")
            ),
        );
        if replaces_id != 0 {
            replaces_id
        } else {
            self.next_id.fetch_add(1, Ordering::SeqCst)
        }
    }

    fn close_notification(&self, id: u32) {
        log(&self.log, format!("CloseNotification({id})"));
    }

    fn get_capabilities(&self) -> Vec<String> {
        self.capabilities.clone()
    }
}

/// A double of the notification portal: logs the calls with the entries of the notification,
/// each shown as text.
struct Portal {
    version: u32,
    log: Log,
}

#[zbus::interface(name = "org.freedesktop.portal.Notification")]
impl Portal {
    fn add_notification(&self, id: &str, notification: HashMap<String, zbus::OwnedVariant>) {
        let mut entries: Vec<String> =
            notification.iter().map(|(key, value)| format!("{key}={}", show(value))).collect();
        entries.sort();
        log(&self.log, format!("AddNotification({id}, {})", entries.join("; ")));
    }

    fn remove_notification(&self, id: &str) {
        log(&self.log, format!("RemoveNotification({id})"));
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        self.version
    }
}

struct Fixture {
    connections: TestConnections,
    log: Log,
    manager: Rc<DBusAppNotificationManager>,
    _locator: Rc<dyn IDisposable>,
}

fn register(manager: &Rc<DBusAppNotificationManager>) -> Rc<dyn IDisposable> {
    let locator = FerroLocator::enter_scope();
    ferroui_base::platform::notifications::register_app_notification_manager_impl(manager.clone());
    locator
}

/// The service over a double of a server with `capabilities`, registered with the locator.
fn server_fixture(capabilities: &[&str]) -> Fixture {
    let log: Log = Arc::default();
    let server = Server {
        next_id: Arc::new(AtomicU32::new(100)),
        capabilities: capabilities.iter().map(|capability| capability.to_string()).collect(),
        log: log.clone(),
    };
    let connections = TestConnections::new(PATH, move |builder| builder.serve_at(PATH, server));
    connections.start(SERVICE);
    let manager = DBusAppNotificationManager::with_connection(Some(connections.client.clone()), "Gallery");
    let locator = register(&manager);
    Fixture { connections, log, manager, _locator: locator }
}

fn fixture() -> Fixture {
    server_fixture(&["actions", "body", "body-markup"])
}

/// The service over a double of a portal of `version`, serving `flatpak` in `register`.
fn portal_fixture(version: u32, flatpak: Option<FlatpakApplication>) -> Fixture {
    let log: Log = Arc::default();
    let portal = Portal { version, log: log.clone() };
    let connections = TestConnections::new(PORTAL_PATH, move |builder| builder.serve_at(PORTAL_PATH, portal));
    connections.start(PORTAL_SERVICE);
    let manager =
        DBusAppNotificationManager::with_backend(Some(connections.client.clone()), "Chat", Backend::Portal, flatpak, None);
    let locator = register(&manager);
    Fixture { connections, log, manager, _locator: locator }
}

fn chat_flatpak(started_by_bus: bool) -> Option<FlatpakApplication> {
    Some(FlatpakApplication { id: "org.example.Chat".to_string(), started_by_bus })
}

/// Shows `notification` as the application does: through `AppNotificationManager`, which
/// gives it its id and calls the service the fixture registered.
fn shown(notification: &mut AppNotification) {
    AppNotificationManager.show(notification).unwrap();
}

type Received = Rc<RefCell<Vec<(String, BTreeMap<String, String>)>>>;

/// The activations `notification_invoked` reports, as the argument and the user input.
fn received() -> (Received, Subscription) {
    let received = Rc::new(RefCell::new(Vec::new()));
    let sink = received.clone();
    let subscription = AppNotificationManager.notification_invoked(move |args| {
        sink.borrow_mut().push((args.argument().to_string(), args.user_input().clone()))
    });
    (received, subscription)
}

fn reply(input_id: &str, text: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(input_id.to_string(), text.to_string())])
}

/// A notification of a chat: a hero image, a reply, a button and a button with an invoke URI.
fn chat_notification() -> AppNotification {
    AppNotificationBuilder::new()
        .add_argument("conversation", "9")
        .add_text("Ada")
        .add_text("Sent you a picture")
        .set_attribution_text("via Chat")
        .set_hero_image("file:///home/user/My%20Pictures/cat.png")
        .add_text_box("reply", "Type a reply", "")
        .add_button(AppNotificationButton::new("Send").add_argument("action", "reply").set_input_id("reply"))
        .add_button(AppNotificationButton::new("Like").add_argument("action", "like"))
        .add_button(AppNotificationButton::new("Open").set_invoke_uri("https://example.com/"))
        .build_notification()
}

fn owned(value: impl Into<Variant<'static>>) -> OwnedVariant {
    OwnedVariant::try_from(value.into()).unwrap()
}

#[test]
fn without_a_connection_notifications_are_not_supported() {
    let _scope = scope();
    let manager = DBusAppNotificationManager::with_connection(None, "Gallery");
    assert!(!manager.is_supported());
    assert_eq!(manager.setting(), AppNotificationSetting::Unsupported);
    let notification = AppNotificationBuilder::new().add_text("Title").build_notification();
    assert_eq!(manager.show(&notification), Err(AppNotificationError::NotSupported));
    manager.register();
    assert_eq!(manager.take_launch_activation(), None);
}

#[test]
fn the_portal_is_used_in_a_sandbox() {
    assert_eq!(backend_for(true, false), Backend::Portal);
    assert_eq!(backend_for(false, true), Backend::Portal);
    assert_eq!(backend_for(false, false), Backend::Server);
}

#[test]
fn images_are_files_of_file_uris() {
    assert_eq!(file_path("file:///home/a%20b.png").as_deref(), Some("/home/a b.png"));
    assert_eq!(file_path("file://localhost/tmp/x.png").as_deref(), Some("/tmp/x.png"));
    assert_eq!(file_path("https://example.com/x.png"), None);
    assert_eq!(file_path("/tmp/x.png"), None);
    // A malformed escape stays as it is.
    assert_eq!(file_path("file:///tmp/100%.png").as_deref(), Some("/tmp/100%.png"));
}

#[test]
fn a_notification_is_the_summary_body_actions_and_hints_of_notify() {
    let _scope = scope();
    let f = fixture();
    assert!(f.manager.is_supported());
    assert_eq!(f.manager.setting(), AppNotificationSetting::Enabled);
    let mut notification = AppNotificationBuilder::new()
        .add_text("Survey")
        .add_text("Pick <one> & comment.")
        .set_attribution_text("Gallery")
        .set_audio_event(AppNotificationSoundEvent::IM)
        .add_text_box("comment", "Leave a comment here...", "")
        .add_button(AppNotificationButton::new("Submit").add_argument("action", "submit_survey"))
        .build_notification();
    shown(&mut notification);
    expect_calls(
        &f.connections,
        &f.log,
        &["Notify(Gallery, 0, Survey, Pick &lt;one&gt; &amp; comment.\nGallery, [default,,0,Submit], \
           [sound-name=message-new-instant,urgency=1], 0)"],
    );

    let mut progress = AppNotificationBuilder::new()
        .add_text("Progress")
        .add_progress_bar(AppNotificationProgressBar::new().set_value(0.6).set_status("In progress..."))
        .mute_audio()
        .build_notification();
    shown(&mut progress);
    expect_calls(
        &f.connections,
        &f.log,
        &["Notify(Gallery, 0, Progress, In progress..., [default,], [suppress-sound=true,urgency=1,value=60], -1)"],
    );
}

#[test]
fn the_body_is_escaped_only_where_the_server_reads_markup() {
    assert_eq!(server_body("a < b & c", true), "a &lt; b &amp; c");
    assert_eq!(server_body("a < b", false), "a < b");
    let _scope = scope();
    let f = server_fixture(&["actions", "body"]);
    let mut notification = AppNotificationBuilder::new().add_text("Plain").add_text("a < b").build_notification();
    shown(&mut notification);
    expect_calls(&f.connections, &f.log, &["Notify(Gallery, 0, Plain, a < b, [default,], [urgency=1], -1)"]);
}

#[test]
fn a_notification_with_the_tag_of_a_shown_one_replaces_it_and_remove_closes_it() {
    let _scope = scope();
    let f = fixture();
    let mut first = AppNotificationBuilder::new().add_text("One").set_tag("download").build_notification();
    shown(&mut first);
    expect_calls(&f.connections, &f.log, &["Notify(Gallery, 0, One, , [default,], [urgency=1], -1)"]);
    let mut second = AppNotificationBuilder::new().add_text("Two").set_tag("download").build_notification();
    shown(&mut second);
    expect_calls(&f.connections, &f.log, &["Notify(Gallery, 100, Two, , [default,], [urgency=1], -1)"]);
    f.manager.remove_by_tag("download", None);
    expect_calls(&f.connections, &f.log, &["CloseNotification(100)"]);
    // Nothing is left to remove.
    f.manager.remove_all();
    f.connections.settle();
    assert!(f.log.lock().unwrap().is_empty());
}

#[test]
fn a_notification_replaced_before_it_was_shown_is_never_shown() {
    let _scope = scope();
    let f = fixture();
    let mut first = AppNotificationBuilder::new().add_text("One").set_tag("download").build_notification();
    let mut second = AppNotificationBuilder::new().add_text("Two").set_tag("download").build_notification();
    shown(&mut first);
    shown(&mut second);
    expect_calls(&f.connections, &f.log, &["Notify(Gallery, 0, Two, , [default,], [urgency=1], -1)"]);
}

#[test]
fn a_notification_removed_before_the_server_answered_is_closed_when_it_answers() {
    let _scope = scope();
    let f = fixture();
    let mut notification = AppNotificationBuilder::new().add_text("Gone").set_group("files").build_notification();
    shown(&mut notification);
    f.manager.remove_by_group("files");
    expect_calls(
        &f.connections,
        &f.log,
        &["Notify(Gallery, 0, Gone, , [default,], [urgency=1], -1)", "CloseNotification(100)"],
    );
}

#[test]
fn removals_select_by_id_tag_and_group() {
    let _scope = scope();
    let f = fixture();
    let mut plain = AppNotificationBuilder::new().add_text("A").build_notification();
    let mut sports =
        AppNotificationBuilder::new().add_text("B").set_tag("news").set_group("sports").build_notification();
    let mut weather =
        AppNotificationBuilder::new().add_text("C").set_tag("news").set_group("weather").build_notification();
    let mut grouped = AppNotificationBuilder::new().add_text("D").set_group("weather").build_notification();
    for notification in [&mut plain, &mut sports, &mut weather, &mut grouped] {
        shown(notification);
    }
    f.connections.settle();
    pump_until(|| f.log.lock().unwrap().len() == 4);
    f.log.lock().unwrap().clear();

    let manager = AppNotificationManager;
    manager.remove_by_id(plain.id());
    expect_calls(&f.connections, &f.log, &["CloseNotification(100)"]);
    manager.remove_by_tag_and_group("news", "sports");
    expect_calls(&f.connections, &f.log, &["CloseNotification(101)"]);
    manager.remove_by_tag("news");
    expect_calls(&f.connections, &f.log, &["CloseNotification(102)"]);
    manager.remove_by_group("weather");
    expect_calls(&f.connections, &f.log, &["CloseNotification(103)"]);
    manager.remove_all();
    f.connections.settle();
    assert!(f.log.lock().unwrap().is_empty());
}

#[test]
fn actions_of_the_server_raise_notification_invoked_with_the_arguments() {
    let _scope = scope();
    let f = fixture();
    f.manager.register();
    f.connections.settle();
    let mut notification = AppNotificationBuilder::new()
        .add_text("Survey")
        .add_argument("page", "survey")
        .add_button(AppNotificationButton::new("Submit").add_argument("action", "submit_survey"))
        .build_notification();
    shown(&mut notification);
    f.connections.settle();
    f.log.lock().unwrap().clear();

    let received = Rc::new(RefCell::new(Vec::new()));
    let sink = received.clone();
    let _subscription =
        AppNotificationManager.notification_invoked(move |args| sink.borrow_mut().push(args.argument().to_string()));
    f.connections.emit(PATH, INTERFACE, "ActionInvoked", &(100u32, "0"));
    pump_until(|| received.borrow().len() == 1);
    f.connections.emit(PATH, INTERFACE, "ActionInvoked", &(100u32, DEFAULT_ACTION));
    pump_until(|| received.borrow().len() == 2);
    // Another application's notification, and an action of none.
    f.connections.emit(PATH, INTERFACE, "ActionInvoked", &(7u32, DEFAULT_ACTION));
    f.connections.emit(PATH, INTERFACE, "ActionInvoked", &(100u32, "9"));
    // The server closed it: its actions are no longer reported.
    f.connections.emit(PATH, INTERFACE, "NotificationClosed", &(100u32, 2u32));
    f.connections.settle();
    f.connections.emit(PATH, INTERFACE, "ActionInvoked", &(100u32, DEFAULT_ACTION));
    f.connections.settle();
    assert_eq!(*received.borrow(), ["action=submit_survey", "page=survey"]);

    f.manager.unregister();
}

#[test]
fn the_server_replies_inline_and_activates_until_it_is_unregistered() {
    let _scope = scope();
    let f = server_fixture(&["actions", "body", "body-markup", "inline-reply"]);
    f.manager.register();
    f.connections.settle();
    let (received, _subscription) = received();

    let mut notification = chat_notification();
    notification.set_tag("chat");
    shown(&mut notification);
    expect_calls(
        &f.connections,
        &f.log,
        &["Notify(Gallery, 0, Ada, Sent you a picture\nvia Chat, [default,,inline-reply,Send,1,Like,2,Open], \
           [image-path=/home/user/My Pictures/cat.png,urgency=1,x-kde-reply-placeholder-text=Type a reply], 0)"],
    );

    // The body, a button, the inline reply; the action of the reply is not reported twice, and
    // another application's notification is not this one.
    f.connections.emit(PATH, INTERFACE, "ActionInvoked", &(100u32, DEFAULT_ACTION));
    pump_until(|| received.borrow().len() == 1);
    f.connections.emit(PATH, INTERFACE, "ActionInvoked", &(100u32, "1"));
    pump_until(|| received.borrow().len() == 2);
    f.connections.emit(PATH, INTERFACE, "ActionInvoked", &(100u32, REPLY_ACTION));
    f.connections.emit(PATH, INTERFACE, "NotificationReplied", &(100u32, "On my way"));
    pump_until(|| received.borrow().len() == 3);
    f.connections.emit(PATH, INTERFACE, "ActionInvoked", &(99u32, DEFAULT_ACTION));
    f.connections.settle();
    assert_eq!(
        *received.borrow(),
        [
            ("conversation=9".to_string(), BTreeMap::new()),
            ("action=like".to_string(), BTreeMap::new()),
            ("action=reply".to_string(), reply("reply", "On my way")),
        ]
    );

    // The same tag replaces it; removing by tag closes it.
    shown(&mut notification);
    pump_until(|| f.log.lock().unwrap().len() == 1);
    assert!(f.log.lock().unwrap()[0].starts_with("Notify(Gallery, 100, Ada, "));
    f.log.lock().unwrap().clear();
    AppNotificationManager.remove_by_tag("chat");
    expect_calls(&f.connections, &f.log, &["CloseNotification(100)"]);

    f.manager.unregister();
    f.connections.emit(PATH, INTERFACE, "ActionInvoked", &(100u32, DEFAULT_ACTION));
    f.connections.settle();
    assert_eq!(received.borrow().len(), 3);
}

#[test]
fn an_image_is_a_hint_only_with_a_file_uri() {
    let with_file = AppNotificationBuilder::new()
        .add_text("Image")
        .set_hero_image("file:///tmp/hero.png")
        .build_notification();
    assert_eq!(NotificationContent::of(&with_file).image_path.as_deref(), Some("/tmp/hero.png"));
    let with_asset = AppNotificationBuilder::new()
        .add_text("Image")
        .set_hero_image("ferres://Gallery/Assets/hero.jpg")
        .build_notification();
    assert_eq!(NotificationContent::of(&with_asset).image_path, None);
    // The first image of a file: the inline image after a hero image of an asset; the logo is the
    // icon too.
    let with_inline = AppNotificationBuilder::new()
        .add_text("Image")
        .set_hero_image("ferres://Gallery/Assets/hero.jpg")
        .set_inline_image("file:///tmp/inline.png", AppNotificationImageCrop::Default)
        .set_app_logo_override("file:///tmp/logo.png", AppNotificationImageCrop::Circle)
        .build_notification();
    let content = NotificationContent::of(&with_inline);
    assert_eq!(content.image_path.as_deref(), Some("/tmp/inline.png"));
    assert_eq!(content.icon_path.as_deref(), Some("/tmp/logo.png"));
    let urgent = AppNotificationBuilder::new()
        .add_text("Call")
        .set_scenario(AppNotificationScenario::IncomingCall)
        .build_notification();
    let content = NotificationContent::of(&urgent);
    assert_eq!((content.urgency, content.expire_timeout), (2, 0));
}

#[test]
fn a_notification_becomes_the_content_of_the_services() {
    let content = NotificationContent::of(&chat_notification());
    assert_eq!(content.summary, "Ada");
    assert_eq!(content.body, "Sent you a picture\nvia Chat");
    assert_eq!((content.priority, content.urgency, content.resident), ("normal", 1, false));
    assert_eq!(content.argument, "conversation=9");
    assert_eq!(content.image_path.as_deref(), Some("/home/user/My Pictures/cat.png"));
    assert_eq!(content.icon_path, None);
    assert_eq!(content.actions.len(), 3);
    assert_eq!(content.actions[0].key, "0");
    assert_eq!(
        content.actions[0].target,
        ActionTarget::Reply { argument: "action=reply".to_string(), input_id: "reply".to_string() }
    );
    assert_eq!(content.actions[0].placeholder.as_deref(), Some("Type a reply"));
    assert_eq!(content.actions[1].target, ActionTarget::Activate("action=like".to_string()));
    assert_eq!(content.actions[2].target, ActionTarget::OpenUri("https://example.com/".to_string()));

    let alarm = AppNotificationBuilder::new()
        .add_text("Wake up")
        .set_scenario(AppNotificationScenario::Alarm)
        .mute_audio()
        .build_notification();
    let content = NotificationContent::of(&alarm);
    assert_eq!(
        (content.priority, content.urgency, content.resident, content.suppress_sound),
        ("urgent", 2, true, true)
    );
    assert!(content.body.is_empty());

    let mut high = AppNotificationBuilder::new().add_text("Build failed").build_notification();
    high.set_priority(AppNotificationPriority::High);
    let content = NotificationContent::of(&high);
    assert_eq!((content.priority, content.urgency, content.expire_timeout), ("high", 2, -1));
    high.set_suppress_display(true);
    let content = NotificationContent::of(&high);
    assert_eq!((content.priority, content.urgency, content.suppress_sound), ("low", 0, true));

    // Only the first button that names a text box is the reply, and the title stands for a
    // missing placeholder.
    let two_replies = AppNotificationBuilder::new()
        .add_text("Two")
        .add_text_box("first", "", "Answer")
        .add_button(AppNotificationButton::new("A").set_input_id("first"))
        .add_button(AppNotificationButton::new("B").set_input_id("first"))
        .add_button(AppNotificationButton::new("C").set_input_id("missing"))
        .build_notification();
    let content = NotificationContent::of(&two_replies);
    assert_eq!(content.actions[0].placeholder.as_deref(), Some("Answer"));
    assert!(matches!(content.actions[0].target, ActionTarget::Reply { .. }));
    assert_eq!(content.actions[1].target, ActionTarget::Activate(String::new()));
    assert_eq!(content.actions[2].target, ActionTarget::Activate(String::new()));
}

#[test]
fn portal_keys_replace_by_tag_and_group() {
    assert_eq!(portal_key("s1", 3, "", ""), "ferroui-id-s1-3");
    assert_eq!(portal_key("s1", 3, "", "g"), "ferroui-id-s1-3");
    assert_eq!(portal_key("s1", 3, "t", ""), "ferroui-tag-0--t");
    // The tag and group of another run have the same identifier.
    assert_eq!(portal_key("s1", 4, "t", "g"), portal_key("s2", 5, "t", "g"));
    // The length of the group keeps a dash of the group apart from one of the tag.
    assert_ne!(portal_key("s1", 1, "b-c", "a"), portal_key("s1", 1, "c", "a-b"));
}

#[test]
fn the_server_gets_actions_and_hints() {
    let content = NotificationContent::of(&chat_notification());
    assert_eq!(content.server_actions(false), ["default", "", "0", "Send", "1", "Like", "2", "Open"]);
    assert_eq!(content.server_actions(true)[2], "inline-reply");
    // The activations of the actions.
    assert_eq!(content.target_of("default"), Some(ActionTarget::Activate("conversation=9".to_string())));
    assert_eq!(content.target_of("ferroui-default"), Some(ActionTarget::Activate("conversation=9".to_string())));
    assert!(matches!(content.target_of("inline-reply"), Some(ActionTarget::Reply { .. })));
    assert_eq!(content.target_of("1"), Some(ActionTarget::Activate("action=like".to_string())));
    assert_eq!(content.target_of("unknown"), None);

    let hints = content.server_hints(true);
    assert!(hints.contains_key("urgency"));
    assert!(hints.contains_key("image-path"));
    assert!(hints.contains_key("x-kde-reply-placeholder-text"));
    assert!(!content.server_hints(false).contains_key("x-kde-reply-placeholder-text"));
    let reminder = AppNotificationBuilder::new()
        .add_text("Meeting")
        .set_scenario(AppNotificationScenario::Reminder)
        .build_notification();
    assert!(NotificationContent::of(&reminder).server_hints(false).contains_key("resident"));
}

#[test]
fn a_conversation_has_a_category_and_a_sound_of_the_application_is_a_file() {
    let message = AppNotificationBuilder::new()
        .add_text("Ada")
        .set_audio_uri("file:///usr/share/chat/My%20Sounds/message.oga")
        .set_conversation(AppNotificationConversation::new("9"))
        .build_notification();
    let content = NotificationContent::of(&message);
    let hints = content.server_hints(false);
    assert_eq!(hints.get("category"), Some(&Variant::from("im.received")));
    assert_eq!(hints.get("sound-file"), Some(&Variant::from("/usr/share/chat/My Sounds/message.oga")));
    assert!(!hints.contains_key("sound-name"));
    assert_eq!(content.portal_notification(None, false, 2).get("category"), Some(&Variant::from("im.message")));
    assert!(!content.portal_notification(None, false, 1).contains_key("category"));

    // Another scheme is no file the server can read, and a notification of no conversation has no
    // category.
    let other = AppNotificationBuilder::new()
        .add_text("Title")
        .set_audio_uri("ferres://Chat/Assets/message.oga")
        .build_notification();
    let hints_of_other = NotificationContent::of(&other);
    let hints = hints_of_other.server_hints(false);
    assert!(!hints.contains_key("sound-file"));
    assert!(!hints.contains_key("category"));
}

#[test]
fn the_server_is_told_the_desktop_entry() {
    let _scope = scope();
    let log: Log = Arc::default();
    let server =
        Server { next_id: Arc::new(AtomicU32::new(100)), capabilities: vec!["body".to_string()], log: log.clone() };
    let connections = TestConnections::new(PATH, move |builder| builder.serve_at(PATH, server));
    connections.start(SERVICE);
    let manager = DBusAppNotificationManager::with_backend(
        Some(connections.client.clone()),
        "Chat",
        Backend::Server,
        None,
        Some("org.example.Chat".to_string()),
    );
    let _locator = register(&manager);
    shown(&mut AppNotificationBuilder::new().add_text("Ada").build_notification());
    pump_until(|| !log.lock().unwrap().is_empty());
    assert!(log.lock().unwrap()[0].contains("desktop-entry=org.example.Chat"), "{:?}", log.lock().unwrap());
}

#[test]
fn the_portal_gets_the_purpose_and_the_silence_from_version_2() {
    let mut notification = chat_notification();
    notification.set_suppress_display(true);
    let content = NotificationContent::of(&notification);
    let version_1 = content.portal_notification(None, false, 1);
    let mut keys: Vec<&str> = version_1.keys().copied().collect();
    keys.sort();
    assert_eq!(keys, ["body", "buttons", "default-action", "default-action-target", "priority", "title"]);
    assert!(!show(&version_1["buttons"]).contains("purpose"));
    let version_2 = content.portal_notification(Some(&[1, 2, 3]), false, 2);
    assert_eq!(version_2.get("sound"), Some(&Variant::from("silent")));
    assert_eq!(version_2.get("priority"), Some(&Variant::from("low")));
    assert!(show(&version_2["buttons"]).contains("purpose=im.reply-with-text"));
    assert_eq!(show(&version_2["icon"]), "(bytes,[1,2,3])");
}

#[test]
fn application_actions_carry_the_activation() {
    let targets = [
        ActionTarget::Activate("conversation=9".to_string()),
        ActionTarget::Reply { argument: "action=reply".to_string(), input_id: "reply".to_string() },
        ActionTarget::OpenUri("https://example.com/a?b=c".to_string()),
        ActionTarget::Activate(String::new()),
    ];
    for target in &targets {
        assert_eq!(decode_target(&encode_target(target)).as_ref(), Some(target));
    }
    assert_eq!(decode_target("x\u{1f}y"), None);
    assert_eq!(decode_target("no separator"), None);
    assert_eq!(application_object_path("org.example.Chat-App"), "/org/example/Chat_App");

    // ActivateAction: the target first, a reply after it or in the platform data.
    let target = owned(encode_target(&targets[1]));
    let (activation, text) = activation_of_call(
        "app.ferroui-notification",
        &[target.try_clone().unwrap(), owned("on my way")],
        &HashMap::new(),
    )
    .unwrap();
    assert_eq!(activation, targets[1]);
    assert_eq!(text.as_deref(), Some("on my way"));
    let platform_data = HashMap::from([("reply".to_string(), owned("later"))]);
    let (_, text) = activation_of_call("ferroui-notification", &[target.try_clone().unwrap()], &platform_data).unwrap();
    assert_eq!(text.as_deref(), Some("later"));
    assert!(activation_of_call("app.other", &[target], &HashMap::new()).is_none());
    assert!(activation_of_call("ferroui-notification", &[], &HashMap::new()).is_none());

    // The portal payload: every action carries its target; with application actions the body
    // and the buttons are the action of the application.
    let content = NotificationContent::of(&chat_notification());
    let application = content.portal_notification(None, true, 2);
    assert_eq!(application.get("default-action"), Some(&Variant::from("app.ferroui-notification")));
    assert_eq!(application.get("default-action-target"), Some(&Variant::from(encode_target(&targets[0]))));
    assert!(show(&application["buttons"]).contains("action=app.ferroui-notification"));
    let plain = content.portal_notification(None, false, 2);
    assert_eq!(plain.get("default-action"), Some(&Variant::from("ferroui-default")));
    assert_eq!(plain.get("default-action-target"), Some(&Variant::from(encode_target(&targets[0]))));
    assert!(show(&plain["buttons"]).contains("action=1"));
}

#[test]
fn the_portal_adds_activates_and_removes_notifications() {
    let _scope = scope();
    let f = portal_fixture(2, None);
    f.manager.register();
    f.connections.settle();
    let (received, _subscription) = received();

    let mut notification = chat_notification();
    shown(&mut notification);
    let key = format!("ferroui-id-{}-{}", f.manager.session, notification.id());
    let buttons = "[{action=0,label=Send,purpose=im.reply-with-text,target=r\u{1f}reply\u{1f}action=reply},\
                   {action=1,label=Like,target=a\u{1f}action=like},\
                   {action=2,label=Open,target=u\u{1f}https://example.com/}]";
    expect_calls(
        &f.connections,
        &f.log,
        &[format!(
            "AddNotification({key}, body=Sent you a picture\nvia Chat; buttons={buttons}; \
             default-action-target=a\u{1f}conversation=9; default-action=ferroui-default; priority=normal; title=Ada)"
        )
        .as_str()],
    );

    // The body; the reply after the target; an action without a parameter; another notification.
    let reply_target = encode_target(&ActionTarget::Reply {
        argument: "action=reply".to_string(),
        input_id: "reply".to_string(),
    });
    f.connections.emit(
        PORTAL_PATH,
        PORTAL_INTERFACE,
        "ActionInvoked",
        &(key.as_str(), PORTAL_DEFAULT_ACTION, vec![Variant::from("a\u{1f}conversation=9")]),
    );
    pump_until(|| received.borrow().len() == 1);
    f.connections.emit(
        PORTAL_PATH,
        PORTAL_INTERFACE,
        "ActionInvoked",
        &(key.as_str(), "0", vec![Variant::from(reply_target), Variant::from("Thanks")]),
    );
    pump_until(|| received.borrow().len() == 2);
    let none: Vec<Variant<'static>> = Vec::new();
    f.connections.emit(PORTAL_PATH, PORTAL_INTERFACE, "ActionInvoked", &(key.as_str(), "1", none.clone()));
    pump_until(|| received.borrow().len() == 3);
    f.connections.emit(PORTAL_PATH, PORTAL_INTERFACE, "ActionInvoked", &("another", PORTAL_DEFAULT_ACTION, none));
    f.connections.settle();
    assert_eq!(
        *received.borrow(),
        [
            ("conversation=9".to_string(), BTreeMap::new()),
            ("action=reply".to_string(), reply("reply", "Thanks")),
            ("action=like".to_string(), BTreeMap::new()),
        ]
    );

    // The same notification again replaces it under its identifier; a tag gives another.
    shown(&mut notification);
    pump_until(|| f.log.lock().unwrap().len() == 1);
    assert!(f.log.lock().unwrap()[0].starts_with(&format!("AddNotification({key}, ")));
    f.log.lock().unwrap().clear();
    notification.set_tag("chat");
    shown(&mut notification);
    pump_until(|| f.log.lock().unwrap().len() == 2);
    assert_eq!(f.log.lock().unwrap()[0], format!("RemoveNotification({key})"));
    assert!(f.log.lock().unwrap()[1].starts_with("AddNotification(ferroui-tag-0--chat, "));
    f.log.lock().unwrap().clear();
    AppNotificationManager.remove_all();
    expect_calls(&f.connections, &f.log, &["RemoveNotification(ferroui-tag-0--chat)"]);
}

#[test]
fn in_a_flatpak_register_serves_the_application_and_its_actions_activate() {
    let _scope = scope();
    let f = portal_fixture(2, chat_flatpak(false));
    let activate = || {
        let body = (HashMap::<String, Variant<'static>>::new(),);
        peer_call(&f.connections, APPLICATION_PATH, APPLICATION_INTERFACE, "Activate", body)
    };
    // Nothing is served before `register`.
    assert!(activate().is_err());
    let (received, _subscription) = received();
    AppNotificationManager.register();
    assert_eq!(AppNotificationManager.launch_activated_event_args(), None);
    let mut notification = AppNotificationBuilder::new()
        .add_text("Ada")
        .add_argument("conversation", "9")
        .build_notification();
    shown(&mut notification);
    pump_until(|| f.log.lock().unwrap().len() == 1);
    let added = f.log.lock().unwrap().remove(0);
    assert!(added.contains("default-action=app.ferroui-notification;"), "{added}");

    // The portal calls the application with the target and the reply; a call of another action,
    // and one of a notification of an earlier run, which the target carries.
    let call = |parameter: Vec<Variant<'static>>| {
        let body = ("ferroui-notification".to_string(), parameter, HashMap::<String, Variant<'static>>::new());
        peer_call(&f.connections, APPLICATION_PATH, APPLICATION_INTERFACE, "ActivateAction", body).unwrap();
    };
    let reply_target = encode_target(&ActionTarget::Reply {
        argument: "action=reply".to_string(),
        input_id: "reply".to_string(),
    });
    call(vec![Variant::from(reply_target), Variant::from("On my way")]);
    pump_until(|| received.borrow().len() == 1);
    let other = ("other".to_string(), Vec::<Variant<'static>>::new(), HashMap::<String, Variant<'static>>::new());
    peer_call(&f.connections, APPLICATION_PATH, APPLICATION_INTERFACE, "ActivateAction", other).unwrap();
    call(vec![Variant::from("a\u{1f}conversation=1")]);
    pump_until(|| received.borrow().len() == 2);
    f.connections.settle();
    assert_eq!(
        *received.borrow(),
        [("action=reply".to_string(), reply("reply", "On my way")), ("conversation=1".to_string(), BTreeMap::new())]
    );

    // `unregister_all` removes the notifications and stops serving the application.
    AppNotificationManager.unregister_all();
    pump_until(|| f.log.lock().unwrap().len() == 1);
    f.connections.settle();
    assert!(f.log.lock().unwrap()[0].starts_with("RemoveNotification(ferroui-id-"));
    pump_until(|| activate().is_err());
}

/// Calls `org.freedesktop.Application` from another thread until the application serves it, as
/// D-Bus activation does: the call waits for the name.
fn call_when_served(
    connections: &TestConnections,
    method: &'static str,
    parameter: Option<String>,
) -> std::thread::JoinHandle<()> {
    let service = connections.service.clone();
    let destination = connections.client.unique_name().map(|name| name.to_string());
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let platform_data = HashMap::<String, Variant<'static>>::new();
            let reply = match &parameter {
                Some(target) => zbus::block_on(service.call_method(
                    destination.as_deref(),
                    APPLICATION_PATH,
                    Some(APPLICATION_INTERFACE),
                    method,
                    &(APPLICATION_ACTION, vec![Variant::from(target.clone())], platform_data),
                )),
                None => zbus::block_on(service.call_method(
                    destination.as_deref(),
                    APPLICATION_PATH,
                    Some(APPLICATION_INTERFACE),
                    method,
                    &(platform_data,),
                )),
            };
            if reply.is_ok() {
                return;
            }
            assert!(Instant::now() < deadline, "the application was not served");
            std::thread::sleep(Duration::from_millis(5));
        }
    })
}

#[test]
fn a_process_the_bus_started_is_given_the_launch_activation_in_register() {
    let _scope = scope();
    let f = portal_fixture(2, chat_flatpak(true));
    let (received, _subscription) = received();
    let caller = call_when_served(&f.connections, "ActivateAction", Some("a\u{1f}conversation=9".to_string()));
    AppNotificationManager.register();
    caller.join().unwrap();
    let launch = AppNotificationManager.launch_activated_event_args().unwrap();
    assert_eq!(launch.argument(), "conversation=9");
    assert_eq!(*received.borrow(), [("conversation=9".to_string(), BTreeMap::new())]);
    // The call is not delivered a second time.
    f.connections.settle();
    assert_eq!(received.borrow().len(), 1);
}

#[test]
fn an_activation_of_the_application_ends_the_wait_without_a_launch_activation() {
    let _scope = scope();
    let f = portal_fixture(2, chat_flatpak(true));
    let caller = call_when_served(&f.connections, "Activate", None);
    let started = Instant::now();
    AppNotificationManager.register();
    caller.join().unwrap();
    assert!(started.elapsed() < LAUNCH_ACTIVATION_TIMEOUT);
    assert_eq!(AppNotificationManager.launch_activated_event_args(), None);
}
