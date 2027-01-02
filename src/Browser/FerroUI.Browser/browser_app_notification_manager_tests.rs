//! What the page shows of a notification, the permission, the removals, the clicks and the click
//! that opened the page, against a double of the page: nothing reaches a browser.

use super::*;
use ferroui_platform_core::utilities::SignedDuration;
use ferroui_windowing_contracts::platform::notifications::{
    register_app_notification_manager_impl, AppNotificationBuilder, AppNotificationButton, AppNotificationImageCrop,
};
use ferroui_platform_core::IDisposable;
use ferroui_platform_core::FerroLocator;
use std::cell::Cell;
use std::task::{Context, Poll, Waker};

#[test]
fn a_notification_shows_its_first_text_as_the_title_and_the_rest_as_the_body() {
    let notification = AppNotificationBuilder::new()
        .add_argument("meeting", "42")
        .add_text("Meeting at 10:00")
        .add_text("Room 4")
        .set_attribution_text("Calendar")
        .set_app_logo_override("https://example.com/logo.png", AppNotificationImageCrop::Circle)
        .set_hero_image("images/hero.png")
        .set_time_stamp(DateTime::UNIX_EPOCH + SignedDuration::from_seconds(2.0))
        .add_button(AppNotificationButton::new("Open").add_argument("action", "open").set_icon("icons/open.png"))
        .add_button(
            AppNotificationButton::new("Agenda")
                .set_invoke_uri("https://example.com/agenda")
                .set_activation_type(AppNotificationActivationType::Background),
        )
        .set_scenario(AppNotificationScenario::Reminder)
        .mute_audio()
        .set_tag("meeting-42")
        .set_group("meetings")
        .build_notification();
    let shown = ShownNotification::of(&notification);
    assert_eq!(shown.title, "Meeting at 10:00");
    assert_eq!(shown.body, "Room 4\nCalendar");
    assert_eq!((shown.tag.as_str(), shown.group.as_str()), ("meeting-42", "meetings"));
    assert_eq!(shown.icon.as_deref(), Some("https://example.com/logo.png"));
    assert!(shown.round_icon);
    assert_eq!(shown.image.as_deref(), Some("images/hero.png"));
    assert_eq!(shown.timestamp, Some(2000.0));
    assert!(shown.silent && shown.require_interaction);
    assert_eq!(shown.argument, "meeting=42");
    assert_eq!(
        shown.buttons,
        [
            ShownButton {
                content: "Open".to_string(),
                argument: "action=open".to_string(),
                icon: Some("icons/open.png".to_string()),
                invoke_uri: None,
                background: false,
            },
            ShownButton {
                content: "Agenda".to_string(),
                argument: String::new(),
                icon: None,
                invoke_uri: Some("https://example.com/agenda".to_string()),
                background: true,
            },
        ]
    );
}

#[test]
fn an_image_the_page_cannot_load_is_left_out_and_a_plain_notification_goes_away_by_itself() {
    let notification = AppNotificationBuilder::new()
        .add_text("Done")
        .set_app_logo_override("ferres://App/Assets/logo.png", AppNotificationImageCrop::Default)
        .set_hero_image("ms-appx:///Assets/hero.png")
        .set_inline_image("data:image/png;base64,AAAA", AppNotificationImageCrop::Default)
        .build_notification();
    let shown = ShownNotification::of(&notification);
    assert_eq!(shown.icon, None);
    assert!(!shown.round_icon);
    // The hero image cannot be loaded: the inline image is the image.
    assert_eq!(shown.image.as_deref(), Some("data:image/png;base64,AAAA"));
    assert_eq!(shown.body, "");
    assert!(!shown.require_interaction && !shown.silent);
    assert_eq!(shown.timestamp, None);
    assert!(shown.buttons.is_empty());
}

#[test]
fn inputs_keep_a_notification_and_a_suppressed_display_is_silent() {
    let mut notification = AppNotificationBuilder::new()
        .add_text("Reply")
        .add_text_box("reply", "Type a reply", "Reply")
        .build_notification();
    notification.set_suppress_display(true);
    let shown = ShownNotification::of(&notification);
    assert!(shown.require_interaction && shown.silent);
}

#[test]
fn the_page_loads_web_and_relative_addresses_only() {
    for loads in ["https://example.com/a.png", "HTTP://example.com/a.png", "data:image/png;base64,AA", "blob:a"] {
        assert_eq!(web_image(loads).as_deref(), Some(loads));
    }
    for loads in ["a.png", "/assets/a.png", "images/a:b.png", "//cdn.example.com/a.png"] {
        assert_eq!(web_image(loads).as_deref(), Some(loads));
    }
    for refused in ["", "file:///tmp/a.png", "ms-appx:///a.png", "ferres://App/a.png", "C:\\images\\a.png"] {
        assert_eq!(web_image(refused), None, "{refused}");
    }
}

/// What the double of the page records.
#[derive(Default)]
struct Page {
    api: Cell<bool>,
    permission: Cell<Option<NotificationPermission>>,
    requests: Cell<u32>,
    error: RefCell<Option<String>>,
    shown: RefCell<Vec<ShownNotification>>,
    removed: RefCell<Vec<Removal>>,
    on_activated: RefCell<Option<ActivatedHandler>>,
    listens: Cell<u32>,
    launch: RefCell<Option<String>>,
}

impl Page {
    fn permission(&self) -> NotificationPermission {
        self.permission.get().unwrap_or(NotificationPermission::Default)
    }

    /// The user clicks a notification whose arguments string is `argument`.
    fn click(&self, argument: &str) {
        let on_activated = self.on_activated.borrow().clone();
        if let Some(on_activated) = on_activated {
            on_activated(argument.to_string());
        }
    }
}

/// The double of the page: the user allows notifications when asked.
struct SharedPage(Rc<Page>);

impl INotificationPage for SharedPage {
    fn has_notification_api(&self) -> bool {
        self.0.api.get()
    }

    fn permission(&self) -> NotificationPermission {
        self.0.permission()
    }

    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
        self.0.requests.set(self.0.requests.get() + 1);
        if self.0.permission() == NotificationPermission::Default {
            self.0.permission.set(Some(NotificationPermission::Granted));
        }
        Box::pin(std::future::ready(self.0.permission() == NotificationPermission::Granted))
    }

    fn show(&self, notification: &ShownNotification) -> Result<(), String> {
        if let Some(error) = self.0.error.borrow().clone() {
            return Err(error);
        }
        self.0.shown.borrow_mut().push(notification.clone());
        Ok(())
    }

    fn remove(&self, removal: &Removal) {
        self.0.removed.borrow_mut().push(removal.clone());
    }

    fn listen(&self, on_activated: ActivatedHandler) {
        self.0.listens.set(self.0.listens.get() + 1);
        *self.0.on_activated.borrow_mut() = Some(on_activated);
    }

    fn take_launch_argument(&self) -> Option<String> {
        self.0.launch.borrow_mut().take()
    }
}

/// The service over a double of a page with the Notifications API, whose user was not asked.
fn service() -> (BrowserAppNotificationManager, Rc<Page>) {
    let page = Rc::new(Page::default());
    page.api.set(true);
    (BrowserAppNotificationManager::with_page(Box::new(SharedPage(page.clone()))), page)
}

/// The service registered with the locator, as `use_platform_app_notifications()` registers it.
fn registered() -> (Rc<Page>, Rc<dyn IDisposable>) {
    let (service, page) = service();
    let scope = FerroLocator::enter_scope();
    register_app_notification_manager_impl(Rc::new(service));
    (page, scope)
}

fn run<T>(future: Pin<Box<dyn Future<Output = T>>>) -> T {
    let mut future = future;
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the future waits"),
    }
}

fn simple() -> AppNotification {
    AppNotificationBuilder::new().add_text("Hello").build_notification()
}

/// The arguments strings `notification_invoked` reports.
fn received() -> (Rc<RefCell<Vec<String>>>, ferroui_platform_core::Subscription) {
    let received = Rc::new(RefCell::new(Vec::new()));
    let sink = received.clone();
    let subscription =
        AppNotificationManager.notification_invoked(move |args| sink.borrow_mut().push(args.argument().to_string()));
    (received, subscription)
}

#[test]
fn the_permission_of_the_page_is_the_setting() {
    let (service, page) = service();
    assert_eq!(service.setting(), AppNotificationSetting::NotDetermined);
    assert!(service.is_supported());
    page.permission.set(Some(NotificationPermission::Granted));
    assert_eq!(service.setting(), AppNotificationSetting::Enabled);
    page.permission.set(Some(NotificationPermission::Denied));
    assert_eq!(service.setting(), AppNotificationSetting::DisabledForUser);
    // A user who blocked the notifications is not asked again.
    assert!(!service.is_supported());
    page.api.set(false);
    assert_eq!(service.setting(), AppNotificationSetting::Unsupported);
}

#[test]
fn nothing_is_shown_before_the_user_allows_it() {
    let (service, page) = service();
    assert_eq!(service.show(&simple()), Err(AppNotificationError::Disabled));
    page.permission.set(Some(NotificationPermission::Denied));
    assert_eq!(service.show(&simple()), Err(AppNotificationError::Disabled));
    page.permission.set(Some(NotificationPermission::Default));
    assert!(page.shown.borrow().is_empty());

    assert!(run(service.request_permission()));
    assert_eq!(service.setting(), AppNotificationSetting::Enabled);
    assert_eq!(service.show(&simple()), Ok(()));
    assert_eq!(page.shown.borrow()[0].title, "Hello");

    *page.error.borrow_mut() = Some("TypeError: Illegal constructor".to_string());
    let refused = AppNotificationError::Failed("TypeError: Illegal constructor".to_string());
    assert_eq!(service.show(&simple()), Err(refused));
}

#[test]
fn a_page_without_the_notifications_api_supports_nothing_and_is_not_called() {
    let (service, page) = service();
    page.api.set(false);
    assert!(!service.is_supported());
    assert_eq!(service.show(&simple()), Err(AppNotificationError::NotSupported));
    assert!(!run(service.request_permission()));
    service.register();
    service.unregister_all();
    service.remove_all();
    assert_eq!(service.take_launch_activation(), None);
    assert_eq!(page.requests.get(), 0);
    assert!(page.on_activated.borrow().is_none());
    assert!(page.removed.borrow().is_empty());
}

#[test]
fn register_asks_a_user_who_was_not_asked_and_reports_clicks() {
    let (service, page) = service();
    service.register();
    assert_eq!(page.requests.get(), 1);
    assert_eq!(service.setting(), AppNotificationSetting::Enabled);
    assert!(page.on_activated.borrow().is_some());
    // The user was asked: registering again asks nothing.
    service.register();
    assert_eq!(page.requests.get(), 1);
}

#[test]
fn removals_reach_the_page_by_their_kind() {
    let (service, page) = service();
    service.remove_by_id(3);
    service.remove_by_tag("t", None);
    service.remove_by_tag("t", Some("g"));
    service.remove_by_group("g");
    service.remove_all();
    assert_eq!(
        *page.removed.borrow(),
        [
            Removal::Id(3),
            Removal::Tag("t".to_string()),
            Removal::TagAndGroup("t".to_string(), "g".to_string()),
            Removal::Group("g".to_string()),
            Removal::All,
        ]
    );
}

#[test]
fn clicks_raise_notification_invoked_from_the_first_show_without_register_as_in_1276() {
    let (page, _scope) = registered();
    page.permission.set(Some(NotificationPermission::Granted));
    let (clicks, _subscription) = received();
    let manager = AppNotificationManager;

    // Nothing is set up before the first show or register.
    page.click("before=show");
    assert!(clicks.borrow().is_empty());
    assert_eq!(page.listens.get(), 0);

    manager.show(&mut simple()).unwrap();
    page.click("action=open");
    assert_eq!(*clicks.borrow(), ["action=open"]);

    // `unregister` does not stop them, and the page is given the function once.
    manager.unregister();
    page.click("late=1");
    manager.register();
    manager.show(&mut simple()).unwrap();
    assert_eq!(*clicks.borrow(), ["action=open", "late=1"]);
    assert_eq!(page.listens.get(), 1);
    assert_eq!(manager.launch_activated_event_args(), None);
}

#[test]
fn register_reports_the_clicks_before_the_first_show() {
    let (page, _scope) = registered();
    page.permission.set(Some(NotificationPermission::Granted));
    let (clicks, _subscription) = received();
    let manager = AppNotificationManager;

    manager.register();
    page.click("action=open");
    assert_eq!(*clicks.borrow(), ["action=open"]);
    assert_eq!(page.listens.get(), 1);
}

#[test]
fn a_notification_the_user_does_not_allow_sets_up_nothing() {
    let (service, page) = service();
    assert_eq!(service.show(&simple()), Err(AppNotificationError::Disabled));
    assert_eq!(page.listens.get(), 0);
}

#[test]
fn the_click_that_opened_the_page_is_given_once_by_register() {
    let (page, _scope) = registered();
    page.permission.set(Some(NotificationPermission::Granted));
    *page.launch.borrow_mut() = Some("meeting=42".to_string());
    let (clicks, _subscription) = received();
    let manager = AppNotificationManager;

    manager.register();
    assert_eq!(*clicks.borrow(), ["meeting=42"]);
    let launch = manager.launch_activated_event_args().expect("the click that opened the page");
    assert_eq!(launch.arguments(), [("meeting".to_string(), "42".to_string())]);
    assert!(launch.user_input().is_empty());

    // The page removed the arguments from its address: a second registration gives nothing new.
    manager.register();
    assert_eq!(clicks.borrow().len(), 1);
}

#[test]
fn unregister_all_removes_every_notification() {
    let (page, _scope) = registered();
    page.permission.set(Some(NotificationPermission::Granted));
    let manager = AppNotificationManager;
    manager.register();

    manager.unregister_all();
    assert_eq!(*page.removed.borrow(), [Removal::All]);
}
