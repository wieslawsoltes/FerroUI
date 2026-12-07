//! The system notifications of a FreeDesktop session (#1868): the mapping of a notification to
//! the portal and the server, and both services through doubles.

use super::*;
use crate::test_support::{log, pump_until, scope, Log, TestConnections};
use ferroui_base::utilities::Uri;
use ferroui_controls::app_notifications::{AppNotificationBuilder, AppNotificationButton};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

fn rich_notification() -> AppNotification {
    AppNotificationBuilder::new()
        .add_argument("conversation", "9")
        .add_text("Ada")
        .add_text("Sent you a picture")
        .set_attribution_text("via Chat")
        .set_hero_image(Uri::absolute("file:///home/ada/My%20Pictures/cat.png").unwrap())
        .add_text_box("reply", Some("Type a reply".to_owned()), None)
        .add_button(AppNotificationButton::new("Send").add_argument("action", "reply").set_input_id("reply"))
        .add_button(AppNotificationButton::new("Like").add_argument("action", "like"))
        .add_button(AppNotificationButton::new("Open").set_invoke_uri(Uri::absolute("https://example.com/").unwrap()))
        .build_notification()
        .unwrap()
}

#[test]
fn the_portal_is_used_in_a_sandbox() {
    assert_eq!(backend_for(true, false), Backend::Portal);
    assert_eq!(backend_for(false, true), Backend::Portal);
    assert_eq!(backend_for(false, false), Backend::Server);
}

#[test]
fn images_are_local_files() {
    assert_eq!(local_path("file:///home/a%20b.png").as_deref(), Some("/home/a b.png"));
    assert_eq!(local_path("file://localhost/tmp/x.png").as_deref(), Some("/tmp/x.png"));
    assert_eq!(local_path("/tmp/x.png").as_deref(), Some("/tmp/x.png"));
    assert_eq!(local_path("https://example.com/x.png"), None);
    // A malformed escape stays as it is.
    assert_eq!(local_path("file:///tmp/100%.png").as_deref(), Some("/tmp/100%.png"));
}

#[test]
fn a_notification_becomes_the_content_of_the_services() {
    let content = content_of(&rich_notification());
    assert_eq!(content.summary, "Ada");
    assert_eq!(content.body, "Sent you a picture\nvia Chat");
    assert_eq!((content.priority, content.urgency, content.resident), ("normal", 1, false));
    assert_eq!(content.default_argument, "conversation=9");
    assert_eq!(content.image_path.as_deref(), Some("/home/ada/My Pictures/cat.png"));
    assert_eq!(content.icon_path, None);
    assert_eq!(content.actions.len(), 3);
    assert_eq!(content.actions[0].name, "ferroui-button-0");
    assert_eq!(
        content.actions[0].target,
        ActionTarget::Reply { argument: "action=reply".to_owned(), input_id: "reply".to_owned() }
    );
    assert_eq!(content.actions[0].place_holder.as_deref(), Some("Type a reply"));
    assert_eq!(content.actions[1].target, ActionTarget::Activate("action=like".to_owned()));
    assert_eq!(content.actions[2].target, ActionTarget::OpenUri("https://example.com/".to_owned()));

    let alarm = AppNotificationBuilder::new()
        .add_text("Wake up")
        .set_scenario(AppNotificationScenario::Alarm)
        .mute_audio()
        .build_notification()
        .unwrap();
    let content = content_of(&alarm);
    assert_eq!((content.priority, content.urgency, content.resident, content.muted), ("urgent", 2, true, true));
    assert!(content.body.is_empty());
}

#[test]
fn keys_replace_by_tag_and_group() {
    assert_eq!(notification_key(3, None, None), "ferroui-id-3");
    assert_eq!(notification_key(3, Some(""), Some("g")), "ferroui-id-3");
    assert_eq!(notification_key(3, Some("t"), None), "ferroui-tag--t");
    assert_eq!(notification_key(4, Some("t"), Some("g")), notification_key(5, Some("t"), Some("g")));
}

#[test]
fn the_server_gets_actions_and_escaped_markup() {
    assert_eq!(server_body("a < b & c", true), "a &lt; b &amp; c");
    assert_eq!(server_body("a < b", false), "a < b");
    let content = content_of(&rich_notification());
    assert_eq!(
        server_actions(&content, false),
        ["default", "", "ferroui-button-0", "Send", "ferroui-button-1", "Like", "ferroui-button-2", "Open"]
    );
    assert_eq!(server_actions(&content, true)[2], "inline-reply");
    // The activations of the actions.
    assert_eq!(target_of(&content, "default"), Some(ActionTarget::Activate("conversation=9".to_owned())));
    assert_eq!(target_of(&content, "ferroui-default"), Some(ActionTarget::Activate("conversation=9".to_owned())));
    assert!(matches!(target_of(&content, "inline-reply"), Some(ActionTarget::Reply { .. })));
    assert_eq!(target_of(&content, "ferroui-button-1"), Some(ActionTarget::Activate("action=like".to_owned())));
    assert_eq!(target_of(&content, "unknown"), None);

    let hints = server_hints(&content, true);
    assert!(hints.contains_key("urgency"));
    assert!(hints.contains_key("image-path"));
    assert!(hints.contains_key("x-kde-reply-placeholder-text"));
    let portal = portal_notification(&content, None);
    for key in ["title", "body", "priority", "default-action", "buttons"] {
        assert!(portal.contains_key(key), "{key}");
    }
}

#[test]
fn application_actions_carry_the_activation() {
    let targets = [
        ActionTarget::Activate("conversation=9".to_owned()),
        ActionTarget::Reply { argument: "action=reply".to_owned(), input_id: "reply".to_owned() },
        ActionTarget::OpenUri("https://example.com/a?b=c".to_owned()),
        ActionTarget::Activate(String::new()),
    ];
    for target in &targets {
        assert_eq!(decode_target(&encode_target(target)).as_ref(), Some(target));
    }
    assert_eq!(decode_target("x\u{1f}y"), None);
    assert_eq!(decode_target("no separator"), None);
    assert_eq!(application_object_path("org.example.Chat-App"), "/org/example/Chat_App");

    // ActivateAction: the target first, a reply after it or in the platform data.
    let target = OwnedVariant::try_from(Variant::from(encode_target(&targets[1]))).unwrap();
    let reply = OwnedVariant::try_from(Variant::from("on my way")).unwrap();
    let (activation, text) =
        activation_of_call("app.ferroui-notification", &[target.try_clone().unwrap(), reply], &HashMap::new()).unwrap();
    assert_eq!(activation, targets[1]);
    assert_eq!(text.as_deref(), Some("on my way"));
    let mut platform_data = HashMap::new();
    platform_data.insert("reply".to_owned(), OwnedVariant::try_from(Variant::from("later")).unwrap());
    let (_, text) = activation_of_call("ferroui-notification", &[target.try_clone().unwrap()], &platform_data).unwrap();
    assert_eq!(text.as_deref(), Some("later"));
    assert!(activation_of_call("app.other", &[target], &HashMap::new()).is_none());
    assert!(activation_of_call("ferroui-notification", &[], &HashMap::new()).is_none());

    // The portal payload with application actions.
    let content = content_of(&rich_notification());
    let portal = portal_notification_with(&content, None, true);
    assert_eq!(portal.get("default-action"), Some(&Variant::from("app.ferroui-notification")));
    assert_eq!(
        portal.get("default-action-target"),
        Some(&Variant::from(encode_target(&ActionTarget::Activate("conversation=9".to_owned()))))
    );
    let plain = portal_notification(&content, None);
    assert_eq!(plain.get("default-action"), Some(&Variant::from("ferroui-default")));
    assert!(!plain.contains_key("default-action-target"));
}

#[test]
fn removals_select_by_id_tag_and_group() {
    let shown = |id, tag: Option<&str>, group: Option<&str>| Shown {
        sequence: u64::from(id),
        id,
        tag: tag.map(str::to_owned),
        group: group.map(str::to_owned),
        key: notification_key(id, tag, group),
        server_id: None,
        content: content_of(&rich_notification()),
    };
    let a = shown(1, None, None);
    let b = shown(2, Some("news"), Some("sports"));
    assert!(removal_applies(&AppNotificationRemoval::Id(1), &a));
    assert!(!removal_applies(&AppNotificationRemoval::Id(1), &b));
    assert!(removal_applies(&AppNotificationRemoval::Tag("news".to_owned()), &b));
    assert!(removal_applies(
        &AppNotificationRemoval::TagAndGroup { tag: "news".to_owned(), group: "sports".to_owned() },
        &b
    ));
    assert!(!removal_applies(&AppNotificationRemoval::Group("weather".to_owned()), &b));
    assert!(removal_applies(&AppNotificationRemoval::All, &a));
}

/// A double of the notification server.
struct Server {
    log: Log,
    next: Arc<AtomicU32>,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        _app_name: String,
        replaces_id: u32,
        _app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        _hints: HashMap<String, OwnedVariant>,
        expire_timeout: i32,
    ) -> u32 {
        log(&self.log, format!("Notify({replaces_id}, {summary}, {body}, {}, {expire_timeout})", actions.join("|")));
        self.next.fetch_add(1, Ordering::SeqCst)
    }

    fn close_notification(&self, id: u32) {
        log(&self.log, format!("CloseNotification({id})"));
    }

    fn get_capabilities(&self) -> Vec<String> {
        vec!["body".to_owned(), "actions".to_owned(), "inline-reply".to_owned()]
    }
}

fn recorded(notifications: &DBusNotifications) -> Rc<RefCell<Vec<AppNotificationActivatedEventArgs>>> {
    let activations = Rc::new(RefCell::new(Vec::new()));
    let sink = activations.clone();
    notifications.register(Rc::new(move |args| sink.borrow_mut().push(args))).unwrap();
    activations
}

fn logged(log: &Log, prefix: &str) -> usize {
    log.lock().unwrap().iter().filter(|entry| entry.starts_with(prefix)).count()
}

#[test]
fn the_server_shows_activates_and_closes_notifications() {
    let _scope = scope();
    let log: Log = Log::default();
    let server = Server { log: log.clone(), next: Arc::new(AtomicU32::new(7)) };
    let connections = TestConnections::new(SERVER_PATH, move |builder| builder.serve_at(SERVER_PATH, server));
    connections.start(SERVER_NAME);
    let notifications = DBusNotifications::with_connection(Some(connections.client.clone()), Backend::Server);
    assert_eq!(notifications.setting(), AppNotificationSetting::Enabled);
    let activations = recorded(&notifications);

    let mut notification = rich_notification();
    notification.set_tag(Some("chat".to_owned()));
    notifications.show(&notification).unwrap();
    pump_until(|| logged(&log, "Notify(") == 1);
    assert_eq!(
        log.lock().unwrap()[0],
        "Notify(0, Ada, Sent you a picture\nvia Chat, default||inline-reply|Send|ferroui-button-1|Like|ferroui-button-2|Open, -1)"
    );
    pump_until(|| notifications.state.shown.borrow().first().and_then(|shown| shown.server_id) == Some(7));
    connections.settle();

    // The body, a button, the inline reply; another application's notification is not ours.
    connections.emit(SERVER_PATH, SERVER_NAME, "ActionInvoked", &(7u32, "default"));
    connections.emit(SERVER_PATH, SERVER_NAME, "ActionInvoked", &(7u32, "ferroui-button-1"));
    connections.emit(SERVER_PATH, SERVER_NAME, "NotificationReplied", &(7u32, "On my way"));
    connections.emit(SERVER_PATH, SERVER_NAME, "ActionInvoked", &(99u32, "default"));
    pump_until(|| activations.borrow().len() == 3);
    connections.settle();
    let activations = activations.borrow();
    assert_eq!(activations.len(), 3);
    assert_eq!(activations[0].argument(), "conversation=9");
    assert_eq!(activations[1].arguments()["action"], "like");
    assert_eq!(activations[2].arguments()["action"], "reply");
    assert_eq!(activations[2].user_input()["reply"], "On my way");

    // The same tag replaces it; removing by tag closes it.
    notifications.show(&notification).unwrap();
    pump_until(|| logged(&log, "Notify(7, ") == 1);
    notifications.remove(AppNotificationRemoval::Tag("chat".to_owned())).unwrap();
    pump_until(|| logged(&log, "CloseNotification(8)") == 1);
    assert!(notifications.state.shown.borrow().is_empty());
}

/// A double of the notification portal.
struct Portal {
    log: Log,
}

#[zbus::interface(name = "org.freedesktop.portal.Notification")]
impl Portal {
    fn add_notification(&self, id: String, notification: HashMap<String, OwnedVariant>) {
        let mut keys: Vec<&String> = notification.keys().collect();
        keys.sort();
        let keys: Vec<&str> = keys.into_iter().map(String::as_str).collect();
        log(&self.log, format!("AddNotification({id}, {})", keys.join(",")));
    }

    fn remove_notification(&self, id: String) {
        log(&self.log, format!("RemoveNotification({id})"));
    }
}

#[test]
fn the_portal_adds_activates_and_removes_notifications() {
    let _scope = scope();
    let log: Log = Log::default();
    let portal = Portal { log: log.clone() };
    let connections = TestConnections::new(PORTAL_PATH, move |builder| builder.serve_at(PORTAL_PATH, portal));
    connections.start(PORTAL_NAME);
    let notifications = DBusNotifications::with_connection(Some(connections.client.clone()), Backend::Portal);
    let activations = recorded(&notifications);

    notifications.show(&rich_notification()).unwrap();
    pump_until(|| logged(&log, "AddNotification(") == 1);
    assert_eq!(log.lock().unwrap()[0], "AddNotification(ferroui-id-0, body,buttons,default-action,priority,title)");
    connections.settle();

    let interface = "org.freedesktop.portal.Notification";
    let none: Vec<Variant<'static>> = Vec::new();
    connections.emit(PORTAL_PATH, interface, "ActionInvoked", &("ferroui-id-0", "ferroui-default", none.clone()));
    connections.emit(
        PORTAL_PATH,
        interface,
        "ActionInvoked",
        &("ferroui-id-0", "ferroui-button-0", vec![Variant::from(""), Variant::from("Thanks")]),
    );
    connections.emit(PORTAL_PATH, interface, "ActionInvoked", &("another", "ferroui-default", none));
    pump_until(|| activations.borrow().len() == 2);
    connections.settle();
    assert_eq!(activations.borrow().len(), 2);
    assert_eq!(activations.borrow()[0].argument(), "conversation=9");
    assert_eq!(activations.borrow()[1].user_input()["reply"], "Thanks");

    notifications.remove(AppNotificationRemoval::All).unwrap();
    pump_until(|| logged(&log, "RemoveNotification(ferroui-id-0)") == 1);
}

#[test]
fn without_a_connection_notifications_are_not_supported() {
    let _scope = scope();
    let notifications = DBusNotifications::with_connection(None, Backend::Server);
    assert_eq!(notifications.setting(), AppNotificationSetting::Unsupported);
    assert_eq!(notifications.show(&rich_notification()), Err(AppNotificationError::NotSupported));
    assert!(notifications.register(Rc::new(|_| {})).is_err());
    assert_eq!(notifications.take_launch_activation(), None);
}
