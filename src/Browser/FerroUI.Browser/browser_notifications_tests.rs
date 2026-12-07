//! What the page shows of a notification, the permission, removals and clicks, against a
//! recorder of the page.

use super::*;
use ferroui_base::utilities::UriKind;
use ferroui_controls::app_notifications::{AppNotificationBuilder, AppNotificationButton, AppNotificationImageCrop};
use std::future::Future;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

fn uri(text: &str) -> Uri {
    Uri::new(text, UriKind::RelativeOrAbsolute).unwrap()
}

#[test]
fn a_notification_shows_its_first_line_as_the_title_and_the_rest_as_the_body() {
    let notification = AppNotificationBuilder::new()
        .add_argument("meeting", "42")
        .add_text("Meeting at 10:00")
        .add_text("Room 4")
        .set_attribution_text("Calendar")
        .set_app_logo_override(uri("https://example.com/logo.png"), AppNotificationImageCrop::Circle)
        .set_hero_image(uri("images/hero.png"))
        .set_time_stamp(UNIX_EPOCH + Duration::from_secs(2))
        .add_button(AppNotificationButton::new("Open").add_argument("action", "open"))
        .set_scenario(AppNotificationScenario::Reminder)
        .mute_audio()
        .set_tag("meeting-42")
        .set_group("meetings")
        .build_notification()
        .unwrap();
    let shown = ShownNotification::of(&notification);
    assert_eq!(shown.title, "Meeting at 10:00");
    assert_eq!(shown.body, "Room 4\nCalendar");
    assert_eq!(shown.tag, "ferroui:meetings:meeting-42");
    assert_eq!(shown.app_tag.as_deref(), Some("meeting-42"));
    assert_eq!(shown.group.as_deref(), Some("meetings"));
    assert_eq!(shown.icon.as_deref(), Some("https://example.com/logo.png"));
    assert_eq!(shown.image.as_deref(), Some("images/hero.png"));
    assert_eq!(shown.timestamp, Some(2000.0));
    assert!(shown.silent && shown.require_interaction);
    assert_eq!(shown.argument, "meeting=42");
    assert_eq!(shown.actions, [("Open".to_string(), "action=open".to_string())]);
}

#[test]
fn an_image_the_browser_cannot_load_is_left_out_and_a_plain_notification_goes_away_by_itself() {
    let notification = AppNotificationBuilder::new()
        .add_text("Done")
        .set_app_logo_override(uri("avares://App/Assets/logo.png"), AppNotificationImageCrop::Default)
        .build_notification()
        .unwrap();
    let shown = ShownNotification::of(&notification);
    assert_eq!(shown.icon, None);
    assert_eq!(shown.body, "");
    assert!(!shown.require_interaction && !shown.silent);
    assert_eq!(shown.timestamp, None);
}

#[test]
fn the_tag_of_the_browser_replaces_what_the_application_replaces() {
    assert_eq!(browser_tag(7, None, None), "ferroui#7");
    assert_eq!(browser_tag(7, None, Some("g")), "ferroui#7");
    assert_eq!(browser_tag(7, Some("t"), None), "ferroui::t");
    assert_eq!(browser_tag(8, Some("t"), None), browser_tag(7, Some("t"), None));
    // A group and a tag cannot run into each other.
    assert_ne!(browser_tag(1, Some("b:c"), Some("a")), browser_tag(1, Some("c"), Some("a:b")));
}

#[test]
fn the_permission_of_the_page_is_the_setting() {
    assert_eq!(setting_of(0), AppNotificationSetting::Enabled);
    assert_eq!(setting_of(1), AppNotificationSetting::DisabledForUser);
    assert_eq!(setting_of(2), AppNotificationSetting::NotDetermined);
}

#[derive(Default)]
struct Page {
    permission: Cell<i32>,
    shown: RefCell<Vec<ShownNotification>>,
    removed: RefCell<Vec<(i32, u32, Option<String>, Option<String>)>>,
    listening: Cell<bool>,
    launch: RefCell<Option<String>>,
}

struct SharedPage(Rc<Page>);

impl INotificationPage for SharedPage {
    fn permission(&self) -> i32 {
        self.0.permission.get()
    }

    fn request_permission(&self) -> LocalBoxFuture<bool> {
        self.0.permission.set(0);
        Box::pin(std::future::ready(true))
    }

    fn show(&self, notification: &ShownNotification) -> Result<(), String> {
        self.0.shown.borrow_mut().push(notification.clone());
        Ok(())
    }

    fn remove(&self, kind: i32, id: u32, tag: Option<&str>, group: Option<&str>) {
        self.0.removed.borrow_mut().push((kind, id, tag.map(str::to_string), group.map(str::to_string)));
    }

    fn listen(&self, listen: bool) {
        self.0.listening.set(listen);
    }

    fn take_launch_argument(&self) -> Option<String> {
        self.0.launch.borrow_mut().take()
    }
}

fn service() -> (BrowserNotifications, Rc<Page>) {
    let page = Rc::new(Page { permission: Cell::new(2), ..Default::default() });
    (BrowserNotifications::with_page(Box::new(SharedPage(page.clone()))), page)
}

fn run<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the future waits"),
    }
}

fn simple() -> AppNotification {
    AppNotificationBuilder::new().add_text("Hello").build_notification().unwrap()
}

#[test]
fn nothing_is_shown_before_the_user_allows_it() {
    let (service, page) = service();
    assert_eq!(service.setting(), AppNotificationSetting::NotDetermined);
    assert!(matches!(service.show(&simple()), Err(AppNotificationError::Platform(_))));
    page.permission.set(1);
    assert!(matches!(service.show(&simple()), Err(AppNotificationError::Platform(_))));
    assert!(page.shown.borrow().is_empty());

    assert!(run(service.request_permission()));
    assert_eq!(service.setting(), AppNotificationSetting::Enabled);
    assert_eq!(service.show(&simple()), Ok(()));
    assert_eq!(page.shown.borrow()[0].title, "Hello");
}

#[test]
fn removals_reach_the_page_by_their_kind() {
    let (service, page) = service();
    for removal in [
        AppNotificationRemoval::Id(3),
        AppNotificationRemoval::Tag("t".to_string()),
        AppNotificationRemoval::TagAndGroup { tag: "t".to_string(), group: "g".to_string() },
        AppNotificationRemoval::Group("g".to_string()),
        AppNotificationRemoval::All,
    ] {
        assert_eq!(service.remove(removal), Ok(()));
    }
    let some = |text: &str| Some(text.to_string());
    assert_eq!(
        *page.removed.borrow(),
        [
            (0, 3, None, None),
            (1, 0, some("t"), None),
            (2, 0, some("t"), some("g")),
            (3, 0, None, some("g")),
            (4, 0, None, None),
        ]
    );
}

#[test]
fn clicks_reach_the_registered_handler_and_the_launch_click_is_given_once() {
    let (service, page) = service();
    *page.launch.borrow_mut() = Some("meeting=42".to_string());
    let clicks = Rc::new(RefCell::new(Vec::new()));
    let sink = clicks.clone();
    service
        .register(Rc::new(move |args: AppNotificationActivatedEventArgs| {
            sink.borrow_mut().push(args.argument().to_string())
        }))
        .unwrap();
    assert!(page.listening.get());

    service.on_activated("action=open".to_string());
    assert_eq!(*clicks.borrow(), ["action=open"]);

    let launch = service.take_launch_activation().expect("the click that opened the page");
    assert_eq!(launch.argument(), "meeting=42");
    assert_eq!(launch.arguments().get("meeting").map(String::as_str), Some("42"));
    assert!(service.take_launch_activation().is_none());

    service.unregister();
    assert!(!page.listening.get());
    service.on_activated("late".to_string());
    assert_eq!(clicks.borrow().len(), 1);
}
