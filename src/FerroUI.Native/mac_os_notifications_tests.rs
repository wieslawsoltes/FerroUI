//! The notifications of macOS (#1868): the requests built from notifications of the framework,
//! and the service with a fake notification center.

use super::*;
use ferroui_base::utilities::Uri;
use ferroui_controls::app_notifications::{AppNotificationBuilder, AppNotificationButton, AppNotificationImageCrop};
use std::cell::Cell;
use std::sync::Arc;
use std::task::Wake;

fn build(builder: AppNotificationBuilder) -> AppNotification {
    builder.build_notification().expect("a notification")
}

#[test]
fn the_lines_are_the_title_and_the_body_and_the_attribution_the_subtitle() {
    let notification = build(
        AppNotificationBuilder::new()
            .add_argument("conversation", "42")
            .add_text("Ana")
            .add_text("Lunch at noon?")
            .add_text("Reply soon")
            .set_attribution_text("Via SMS")
            .set_group("chats"),
    );
    let request = native_notification(&notification, "s1");
    assert_eq!(request.identifier, "ferroui.s1.0");
    assert_eq!(request.title, "Ana");
    assert_eq!(request.body, "Lunch at noon?\nReply soon");
    assert_eq!(request.subtitle.as_deref(), Some("Via SMS"));
    assert_eq!(request.argument, "conversation=42");
    assert_eq!(request.group.as_deref(), Some("chats"));
    assert_eq!(request.tag, None);
    assert_eq!(request.flags, 0);
    assert!(request.buttons.is_empty());
}

#[test]
fn a_tagged_notification_is_identified_by_its_tag_and_group() {
    let tagged = build(AppNotificationBuilder::new().add_text("A").set_tag("meeting/42").set_group("work"));
    assert_eq!(request_identifier(&tagged, "s1"), "ferroui.tag/work/meeting%2F42");
    let untagged_group = build(AppNotificationBuilder::new().add_text("A").set_tag("x"));
    assert_eq!(request_identifier(&untagged_group, "s2"), "ferroui.tag//x");
}

#[test]
fn the_flags_follow_the_scenario_the_audio_and_the_display() {
    let urgent = build(
        AppNotificationBuilder::new().add_text("Alarm").set_scenario(AppNotificationScenario::Alarm).mute_audio(),
    );
    assert_eq!(native_notification(&urgent, "s").flags, 1 | 2);
    let mut quiet = build(AppNotificationBuilder::new().add_text("Later").set_scenario(AppNotificationScenario::Reminder));
    quiet.set_suppress_display(true);
    assert_eq!(native_notification(&quiet, "s").flags, 4);
    assert_eq!(FrnNotificationFlags::FrnNotificationFlagsMuted.0, 1);
    assert_eq!(FrnNotificationFlags::FrnNotificationFlagsTimeSensitive.0, 2);
    assert_eq!(FrnNotificationFlags::FrnNotificationFlagsPassive.0, 4);
}

#[test]
fn buttons_keep_their_arguments_and_a_text_box_makes_a_reply_button() {
    let notification = build(
        AppNotificationBuilder::new()
            .add_text("Ana")
            .add_text_box("reply", Some("Type a reply".into()), None)
            .add_button(AppNotificationButton::new("Send").add_argument("action", "reply").set_input_id("reply"))
            .add_button(
                AppNotificationButton::new("Delete")
                    .add_argument("action", "delete")
                    .set_button_style(AppNotificationButtonStyle::Critical),
            ),
    );
    let request = native_notification(&notification, "s");
    assert_eq!(
        request.buttons,
        [
            NativeNotificationButton {
                title: "Send".into(),
                argument: "action=reply".into(),
                flags: 2,
                input: Some(("reply".into(), Some("Type a reply".into()))),
            },
            NativeNotificationButton { title: "Delete".into(), argument: "action=delete".into(), flags: 1, input: None },
        ]
    );
}

#[test]
fn only_images_of_the_local_file_system_are_attached() {
    let notification = build(
        AppNotificationBuilder::new()
            .add_text("Photo")
            .set_hero_image(Uri::absolute("file:///images/hero.png").expect("a uri"))
            .set_inline_image(Uri::absolute("https://example.com/a.png").expect("a uri"), AppNotificationImageCrop::Default),
    );
    assert_eq!(native_notification(&notification, "s").attachments, ["/images/hero.png"]);
}

#[test]
fn the_authorization_status_is_the_setting() {
    assert_eq!(setting_of(-1), AppNotificationSetting::Unsupported);
    assert_eq!(setting_of(0), AppNotificationSetting::NotDetermined);
    assert_eq!(setting_of(1), AppNotificationSetting::DisabledForUser);
    for status in 2..=4 {
        assert_eq!(setting_of(status), AppNotificationSetting::Enabled);
    }
    assert_eq!(setting_of(9), AppNotificationSetting::Unsupported);
}

type Log = Rc<RefCell<Vec<String>>>;

#[derive(Default)]
struct Fake {
    log: Log,
    available: Cell<bool>,
    activated: RefCell<Option<Rc<dyn Fn(String, Option<String>, Option<String>)>>>,
    permission: RefCell<Option<Box<dyn FnOnce(bool)>>>,
}

struct Native(Rc<Fake>);

impl INativeNotifications for Native {
    fn is_available(&self) -> bool {
        self.0.available.get()
    }
    fn register(&self, activated: Rc<dyn Fn(String, Option<String>, Option<String>)>) -> bool {
        *self.0.activated.borrow_mut() = Some(activated);
        true
    }
    fn unregister(&self) {
        self.0.log.borrow_mut().push("unregister".into());
    }
    fn authorization(&self) -> i32 {
        2
    }
    fn request_permission(&self, completed: Box<dyn FnOnce(bool)>) -> bool {
        *self.0.permission.borrow_mut() = Some(completed);
        true
    }
    fn show(&self, notification: &NativeNotification) -> Result<(), String> {
        self.0.log.borrow_mut().push(format!("show {}", notification.identifier));
        Ok(())
    }
    fn remove(&self, identifier: Option<&str>, tag: Option<&str>, group: Option<&str>, all: bool) -> bool {
        self.0.log.borrow_mut().push(format!("remove {identifier:?} {tag:?} {group:?} {all}"));
        true
    }
}

fn service(available: bool) -> (MacNotifications, Rc<Fake>) {
    let fake = Rc::new(Fake::default());
    fake.available.set(available);
    (MacNotifications::new(Box::new(Native(fake.clone())), "s".into()), fake)
}

struct NoWake;

impl Wake for NoWake {
    fn wake(self: Arc<Self>) {}
}

fn poll(future: &mut Pin<Box<dyn Future<Output = bool>>>) -> Option<bool> {
    let waker = Waker::from(Arc::new(NoWake));
    match future.as_mut().poll(&mut Context::from_waker(&waker)) {
        Poll::Ready(granted) => Some(granted),
        Poll::Pending => None,
    }
}

#[test]
fn without_a_notification_center_nothing_is_supported() {
    let (target, fake) = service(false);
    assert_eq!(target.setting(), AppNotificationSetting::Unsupported);
    assert_eq!(target.register(Rc::new(|_| {})), Err(AppNotificationError::NotSupported));
    let notification = build(AppNotificationBuilder::new().add_text("A"));
    assert_eq!(target.show(&notification), Err(AppNotificationError::NotSupported));
    assert_eq!(target.remove(AppNotificationRemoval::All), Err(AppNotificationError::NotSupported));
    assert_eq!(poll(&mut target.request_permission()), Some(false));
    assert!(fake.log.borrow().is_empty());
}

#[test]
fn activations_carry_the_arguments_and_the_reply() {
    let (target, fake) = service(true);
    assert_eq!(target.setting(), AppNotificationSetting::Enabled);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    target
        .register(Rc::new(move |args: AppNotificationActivatedEventArgs| {
            sink.borrow_mut().push((args.argument().to_owned(), args.user_input().get("reply").cloned()));
        }))
        .expect("registered");
    let activated = fake.activated.borrow().clone().expect("the callback");
    activated("action=reply".into(), Some("reply".into()), Some("On my way".into()));
    activated("conversation=42".into(), None, None);
    assert_eq!(
        *seen.borrow(),
        [("action=reply".to_owned(), Some("On my way".to_owned())), ("conversation=42".to_owned(), None)]
    );
    assert!(target.take_launch_activation().is_none());
}

#[test]
fn shown_notifications_are_removed_by_their_request() {
    let (target, fake) = service(true);
    let tagged = build(AppNotificationBuilder::new().add_text("A").set_tag("t").set_group("g"));
    target.show(&tagged).expect("shown");
    target.remove(AppNotificationRemoval::Id(tagged.id())).expect("removed");
    target.remove(AppNotificationRemoval::Id(7)).expect("removed");
    target.remove(AppNotificationRemoval::Tag("t".into())).expect("removed");
    target.remove(AppNotificationRemoval::TagAndGroup { tag: "t".into(), group: "g".into() }).expect("removed");
    target.remove(AppNotificationRemoval::Group("g".into())).expect("removed");
    target.remove(AppNotificationRemoval::All).expect("removed");
    assert_eq!(
        *fake.log.borrow(),
        [
            "show ferroui.tag/g/t",
            "remove Some(\"ferroui.tag/g/t\") None None false",
            "remove Some(\"ferroui.s.7\") None None false",
            "remove None Some(\"t\") None false",
            "remove None Some(\"t\") Some(\"g\") false",
            "remove None None Some(\"g\") false",
            "remove None None None true",
        ]
    );
}

#[test]
fn the_permission_resolves_with_the_answer() {
    let (target, fake) = service(true);
    let mut asked = target.request_permission();
    assert_eq!(poll(&mut asked), None);
    let completed = fake.permission.borrow_mut().take().expect("asked");
    completed(true);
    assert_eq!(poll(&mut asked), Some(true));
}
