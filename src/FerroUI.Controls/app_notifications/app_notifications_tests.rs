//! Tests of the system notifications with a fake notification service of the platform.

use super::app_notification::{encode_arguments, parse_arguments};
use super::*;
use crate::platform::{AppNotificationRemoval, INotificationImpl};
use crate::Application;
use ferroui_base::utilities::Uri;
use ferroui_base::FerroLocator;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// A notification service that records what it is asked and activates on request.
struct FakeNotifications {
    invoked: RefCell<Option<Rc<dyn Fn(AppNotificationActivatedEventArgs)>>>,
    launch: RefCell<Option<AppNotificationActivatedEventArgs>>,
    shown: RefCell<Vec<AppNotification>>,
    removals: RefCell<Vec<AppNotificationRemoval>>,
    setting: Cell<AppNotificationSetting>,
    grants: Cell<bool>,
    permission_requests: Cell<u32>,
    registrations: Cell<u32>,
    unregistrations: Cell<u32>,
    unregistrations_all: Cell<u32>,
    refuses_show: Cell<bool>,
}

impl FakeNotifications {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            invoked: RefCell::new(None),
            launch: RefCell::new(None),
            shown: RefCell::new(Vec::new()),
            removals: RefCell::new(Vec::new()),
            setting: Cell::new(AppNotificationSetting::NotDetermined),
            grants: Cell::new(true),
            permission_requests: Cell::new(0),
            registrations: Cell::new(0),
            unregistrations: Cell::new(0),
            unregistrations_all: Cell::new(0),
            refuses_show: Cell::new(false),
        })
    }

    /// The user activates what has `argument`, with `input`; false when nothing is registered.
    fn activate(&self, argument: &str, input: &[(&str, &str)]) -> bool {
        let invoked = self.invoked.borrow().clone();
        let Some(invoked) = invoked else { return false };
        let input = input.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        invoked(AppNotificationActivatedEventArgs::new(argument, input));
        true
    }
}

impl INotificationImpl for FakeNotifications {
    fn register(&self, invoked: Rc<dyn Fn(AppNotificationActivatedEventArgs)>) -> Result<(), AppNotificationError> {
        self.registrations.set(self.registrations.get() + 1);
        *self.invoked.borrow_mut() = Some(invoked);
        Ok(())
    }

    fn unregister(&self) {
        self.unregistrations.set(self.unregistrations.get() + 1);
        *self.invoked.borrow_mut() = None;
    }

    fn unregister_all(&self) {
        self.unregistrations_all.set(self.unregistrations_all.get() + 1);
        *self.invoked.borrow_mut() = None;
    }

    fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
        self.launch.borrow_mut().take()
    }

    fn setting(&self) -> AppNotificationSetting {
        self.setting.get()
    }

    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
        self.permission_requests.set(self.permission_requests.get() + 1);
        let granted = self.grants.get();
        self.setting.set(if granted { AppNotificationSetting::Enabled } else { AppNotificationSetting::DisabledForUser });
        Box::pin(std::future::ready(granted))
    }

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        if self.refuses_show.get() {
            return Err(AppNotificationError::Platform("refused".into()));
        }
        self.shown.borrow_mut().push(notification.clone());
        Ok(())
    }

    fn remove(&self, removal: AppNotificationRemoval) -> Result<(), AppNotificationError> {
        self.removals.borrow_mut().push(removal);
        Ok(())
    }
}

/// A locator scope with the fake service bound, the fake and a new manager.
fn with_fake() -> (Rc<dyn ferroui_base::reactive::IDisposable>, Rc<FakeNotifications>, Rc<AppNotificationManager>) {
    let scope = FerroLocator::enter_scope();
    let fake = FakeNotifications::new();
    let service: Rc<dyn INotificationImpl> = fake.clone();
    FerroLocator::current_mutable().bind::<dyn INotificationImpl>().to_constant(service);
    (scope, fake, AppNotificationManager::new())
}

fn ready<T>(mut future: Pin<Box<dyn Future<Output = T>>>) -> T {
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the future is pending"),
    }
}

fn sample() -> AppNotification {
    AppNotificationBuilder::new()
        .add_argument("conversation", "9813")
        .add_text("Andrew sent you a picture")
        .add_text("Check this out")
        .set_hero_image(Uri::absolute("file:///pictures/hero.png").unwrap())
        .add_text_box("reply", Some("Type a reply".into()), None)
        .add_button(AppNotificationButton::new("Reply").add_argument("action", "reply").set_input_id("reply"))
        .add_button(
            AppNotificationButton::new("Delete")
                .add_argument("action", "delete")
                .set_button_style(AppNotificationButtonStyle::Critical),
        )
        .set_tag("t1")
        .set_group("g1")
        .build_notification()
        .unwrap()
}

#[test]
fn the_builder_keeps_the_content() {
    let notification = sample();
    assert_eq!(notification.id(), 0);
    assert_eq!(notification.text(), ["Andrew sent you a picture", "Check this out"]);
    assert_eq!(notification.argument(), "conversation=9813");
    assert_eq!(notification.hero_image().unwrap().uri().original_string(), "file:///pictures/hero.png");
    assert!(notification.app_logo_override().is_none());
    assert_eq!(notification.buttons().len(), 2);
    assert_eq!(notification.buttons()[0].argument(), "action=reply");
    assert_eq!(notification.buttons()[0].input_id(), Some("reply"));
    assert_eq!(notification.buttons()[1].button_style(), AppNotificationButtonStyle::Critical);
    assert_eq!(notification.text_boxes()[0].id, "reply");
    assert_eq!(notification.tag(), Some("t1"));
    assert_eq!(notification.group(), Some("g1"));
    assert_eq!(notification.scenario(), AppNotificationScenario::Default);
    assert!(!notification.is_audio_muted());

    let image = AppNotificationImage::new(Uri::absolute("file:///a.png").unwrap())
        .with_crop(AppNotificationImageCrop::Circle)
        .with_alternate_text("Andrew");
    let notification = AppNotificationBuilder::new()
        .set_image(AppNotificationImagePlacement::AppLogoOverride, image.clone())
        .set_scenario(AppNotificationScenario::Reminder)
        .mute_audio()
        .build_notification()
        .unwrap();
    assert_eq!(notification.app_logo_override(), Some(&image));
    assert_eq!(notification.scenario(), AppNotificationScenario::Reminder);
    assert!(notification.is_audio_muted());
}

#[test]
fn the_builder_refuses_more_than_a_notification_holds() {
    let mut builder = AppNotificationBuilder::new();
    for line in 0..AppNotificationBuilder::MAX_TEXT_LINES {
        builder = builder.add_text(format!("line {line}"));
    }
    assert!(builder.clone().build_notification().is_ok());
    assert_eq!(
        builder.add_text("one too many").build_notification(),
        Err(AppNotificationError::TooMany { what: "text lines", limit: 3 })
    );

    let mut builder = AppNotificationBuilder::new();
    for index in 0..=AppNotificationBuilder::MAX_BUTTONS {
        builder = builder.add_button(AppNotificationButton::new(format!("{index}")));
    }
    assert_eq!(builder.build_notification(), Err(AppNotificationError::TooMany { what: "buttons", limit: 5 }));
}

#[test]
fn arguments_round_trip_with_escapes() {
    let arguments = vec![
        ("a;b".to_string(), "c=d".to_string()),
        ("percent".to_string(), "100%3B".to_string()),
        ("empty".to_string(), String::new()),
    ];
    let encoded = encode_arguments(&arguments);
    assert_eq!(encoded, "a%3Bb=c%3Dd;percent=100%253B;empty=");
    let parsed = parse_arguments(&encoded);
    assert_eq!(parsed.len(), 3);
    assert_eq!(parsed["a;b"], "c=d");
    assert_eq!(parsed["percent"], "100%3B");
    assert_eq!(parsed["empty"], "");
    // A key without a value, and a stray percent sign.
    let parsed = parse_arguments("flag;x=5%;y=%3d");
    assert_eq!(parsed["flag"], "");
    assert_eq!(parsed["x"], "5%");
    assert_eq!(parsed["y"], "=");
}

#[test]
fn without_a_platform_service_nothing_is_supported() {
    let _scope = FerroLocator::enter_scope();
    let manager = AppNotificationManager::new();
    assert!(!manager.is_supported());
    assert_eq!(manager.setting(), AppNotificationSetting::Unsupported);
    assert_eq!(manager.register(), Err(AppNotificationError::NotSupported));
    assert!(!manager.is_registered());
    assert!(!ready(manager.request_permission()));
    let notification = sample();
    assert_eq!(manager.show(&notification), Err(AppNotificationError::NotSupported));
    assert_eq!(notification.id(), 0);
    assert_eq!(manager.remove_all(), Err(AppNotificationError::NotSupported));
    manager.unregister();
    manager.unregister_all();
}

#[test]
fn request_permission_asks_the_platform() {
    let (_scope, fake, manager) = with_fake();
    assert!(manager.is_supported());
    assert_eq!(manager.setting(), AppNotificationSetting::NotDetermined);
    assert!(ready(manager.request_permission()));
    assert_eq!(manager.setting(), AppNotificationSetting::Enabled);

    fake.grants.set(false);
    assert!(!ready(manager.request_permission()));
    assert_eq!(manager.setting(), AppNotificationSetting::DisabledForUser);
    assert_eq!(fake.permission_requests.get(), 2);
}

#[test]
fn show_assigns_identifiers_and_refuses_a_second_show() {
    let (_scope, fake, manager) = with_fake();
    let first = sample();
    let second = sample();
    manager.show(&first).unwrap();
    manager.show(&second).unwrap();
    assert_eq!(first.id(), 1);
    assert_eq!(second.id(), 2);
    assert_eq!(manager.show(&first), Err(AppNotificationError::AlreadyShown));
    let shown = fake.shown.borrow();
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[0].id(), 1);
    assert_eq!(shown[1].text()[0], "Andrew sent you a picture");
    drop(shown);

    // A refusal of the platform leaves the notification unshown.
    fake.refuses_show.set(true);
    let third = sample();
    assert_eq!(manager.show(&third), Err(AppNotificationError::Platform("refused".into())));
    assert_eq!(third.id(), 0);
}

#[test]
fn remove_passes_the_filter_to_the_platform() {
    let (_scope, fake, manager) = with_fake();
    manager.remove_by_id(7).unwrap();
    manager.remove_by_tag("t1").unwrap();
    manager.remove_by_tag_and_group("t1", "g1").unwrap();
    manager.remove_by_group("g1").unwrap();
    manager.remove_all().unwrap();
    assert_eq!(
        *fake.removals.borrow(),
        [
            AppNotificationRemoval::Id(7),
            AppNotificationRemoval::Tag("t1".into()),
            AppNotificationRemoval::TagAndGroup { tag: "t1".into(), group: "g1".into() },
            AppNotificationRemoval::Group("g1".into()),
            AppNotificationRemoval::All,
        ]
    );
}

#[test]
fn activations_reach_the_handlers_while_registered() {
    let (_scope, fake, manager) = with_fake();
    let received: Rc<RefCell<Vec<AppNotificationActivatedEventArgs>>> = Rc::default();
    let sink = received.clone();
    let subscription = manager.notification_invoked(move |args| sink.borrow_mut().push(args.clone()));

    // Nothing is delivered before `register`.
    assert!(!fake.activate("action=reply", &[]));
    manager.register().unwrap();
    manager.register().unwrap();
    assert_eq!(fake.registrations.get(), 1);
    assert!(manager.is_registered());

    let notification = sample();
    manager.show(&notification).unwrap();
    assert!(fake.activate(&notification.buttons()[0].argument(), &[("reply", "On my way")]));
    assert!(fake.activate(&notification.argument(), &[]));
    {
        let received = received.borrow();
        assert_eq!(received.len(), 2);
        assert_eq!(received[0].argument(), "action=reply");
        assert_eq!(received[0].arguments()["action"], "reply");
        assert_eq!(received[0].user_input()["reply"], "On my way");
        assert_eq!(received[1].arguments()["conversation"], "9813");
        assert!(received[1].user_input().is_empty());
    }

    // Dropping the guard removes the handler.
    drop(subscription);
    assert!(fake.activate("action=delete", &[]));
    assert_eq!(received.borrow().len(), 2);

    manager.unregister();
    assert!(!manager.is_registered());
    assert_eq!(fake.unregistrations.get(), 1);
    assert!(!fake.activate("action=reply", &[]));
}

#[test]
fn register_delivers_the_activation_that_started_the_application() {
    let (_scope, fake, manager) = with_fake();
    *fake.launch.borrow_mut() = Some(AppNotificationActivatedEventArgs::new(
        "action=reply;conversation=9813",
        HashMap::from([("reply".to_string(), "Later".to_string())]),
    ));
    let received: Rc<RefCell<Vec<AppNotificationActivatedEventArgs>>> = Rc::default();
    let sink = received.clone();
    let _subscription = manager.notification_invoked(move |args| sink.borrow_mut().push(args.clone()));
    assert!(manager.launch_activated_event_args().is_none());

    manager.register().unwrap();
    assert_eq!(received.borrow().len(), 1);
    assert_eq!(received.borrow()[0].arguments()["conversation"], "9813");
    assert_eq!(received.borrow()[0].user_input()["reply"], "Later");
    let launch = manager.launch_activated_event_args().unwrap();
    assert_eq!(launch.arguments()["action"], "reply");

    // Given once: registering again after unregistering does not repeat it.
    manager.unregister();
    manager.register().unwrap();
    assert_eq!(received.borrow().len(), 1);
    manager.unregister_all();
    assert_eq!(fake.unregistrations_all.get(), 1);
}

#[test]
fn the_default_manager_is_one_per_thread() {
    let first = AppNotificationManager::default();
    let second = AppNotificationManager::default();
    assert!(Rc::ptr_eq(&first, &second));
}

#[test]
fn the_service_is_a_feature_of_the_application() {
    let _app = crate::testing::UnitTestApplication::start(crate::testing::TestServices::default());
    let application = Application::current().unwrap();
    assert!(application.try_get::<dyn INotificationImpl>().is_none());

    let service: Rc<dyn INotificationImpl> = FakeNotifications::new();
    FerroLocator::current_mutable().bind::<dyn INotificationImpl>().to_constant(service.clone());
    let feature = application.try_get::<dyn INotificationImpl>().unwrap();
    assert!(Rc::ptr_eq(&feature, &service));
}
