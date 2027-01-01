//! Tests of `ShowAppNotificationAction` (#1866), with a fake notification service of the
//! platform. Not in the reference.

use super::support::{as_bool, start_app};
use crate::{AppNotificationButtonDefinition, ShowAppNotificationAction, ASSEMBLY};
use ferroui_base::metadata::from_markup_value;
use ferroui_base::utilities::Uri;
use ferroui_base::Ref;
use ferroui_base::platform::notifications::{
    register_app_notification_manager_impl, AppNotification, AppNotificationActivationType,
    AppNotificationButtonStyle, AppNotificationError, AppNotificationScenario, IAppNotificationManagerImpl,
};
use ferroui_markup_xaml::{RuntimeXamlLoaderConfiguration, RuntimeXamlLoaderDocument};
use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
use std::cell::RefCell;
use std::rc::Rc;

/// A notification service that records the notifications it shows.
#[derive(Default)]
struct FakeNotifications {
    shown: RefCell<Vec<AppNotification>>,
}

impl IAppNotificationManagerImpl for FakeNotifications {
    fn is_supported(&self) -> bool {
        true
    }

    fn register(&self) {}

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        self.shown.borrow_mut().push(notification.clone());
        Ok(())
    }

    fn remove_by_id(&self, _id: u32) {}

    fn remove_by_tag(&self, _tag: &str, _group: Option<&str>) {}

    fn remove_by_group(&self, _group: &str) {}

    fn remove_all(&self) {}
}

fn bind_fake() -> Rc<FakeNotifications> {
    let fake = Rc::new(FakeNotifications::default());
    register_app_notification_manager_impl(fake.clone());
    fake
}

fn button(content: &str, arguments: &str, style: AppNotificationButtonStyle) -> Ref<AppNotificationButtonDefinition> {
    let button = AppNotificationButtonDefinition::new();
    button.set_content(Some(content.into()));
    button.set_arguments(Some(arguments.into()));
    button.set_button_style(style);
    button
}

#[test]
fn the_action_builds_the_notification_from_its_properties() {
    let _app = start_app();
    let action = ShowAppNotificationAction::new();
    action.set_title(Some("Andrew sent you a picture".into()));
    action.set_text(Some("Check this out".into()));
    action.set_additional_text(Some("The Enchantments".into()));
    action.set_hero_image(Some(Uri::absolute("file:///pictures/hero.png").unwrap()));
    action.set_arguments(Some("conversation=9813;kind=picture".into()));
    action.set_tag(Some("t1".into()));
    action.set_group(Some("g1".into()));
    action.set_channel_id(Some("pictures".into()));
    action.set_audio_uri(Some(Uri::absolute("ms-appx:///Sounds/picture.wav").unwrap()));
    action.set_scenario(AppNotificationScenario::Reminder);
    action.buttons().add(button("Open", "action=open", AppNotificationButtonStyle::Success));
    let delete = button("Delete", "action=delete", AppNotificationButtonStyle::Critical);
    delete.set_activation_type(AppNotificationActivationType::Background);
    action.buttons().add(delete);

    let notification = action.build_notification();

    assert_eq!(notification.texts(), ["Andrew sent you a picture", "Check this out", "The Enchantments"]);
    assert_eq!(notification.hero_image(), Some("file:///pictures/hero.png"));
    assert_eq!(notification.argument_string(), "conversation=9813;kind=picture");
    assert_eq!(notification.tag(), "t1");
    assert_eq!(notification.group(), "g1");
    assert_eq!(notification.channel_id(), Some("pictures"));
    assert_eq!(notification.audio_uri(), Some("ms-appx:///Sounds/picture.wav"));
    assert_eq!(notification.scenario(), AppNotificationScenario::Reminder);
    assert_eq!(notification.buttons().len(), 2);
    assert_eq!(notification.buttons()[0].content(), "Open");
    assert_eq!(notification.buttons()[0].argument_string(), "action=open");
    assert_eq!(notification.buttons()[0].button_style(), AppNotificationButtonStyle::Success);
    assert_eq!(notification.buttons()[1].button_style(), AppNotificationButtonStyle::Critical);
    assert_eq!(notification.buttons()[0].activation_type(), AppNotificationActivationType::Foreground);
    assert_eq!(notification.buttons()[1].activation_type(), AppNotificationActivationType::Background);
}

#[test]
fn execute_shows_the_notification_through_the_default_manager() {
    let _app = start_app();
    let fake = bind_fake();
    let action = ShowAppNotificationAction::new();
    action.set_title(Some("Title".into()));
    action.set_text(Some("Text".into()));

    assert!(as_bool(action.execute(None, None)));

    let shown = fake.shown.borrow();
    assert_eq!(shown.len(), 1);
    assert_ne!(shown[0].id(), 0);
    assert_eq!(shown[0].texts(), ["Title", "Text"]);
}

#[test]
fn execute_returns_false_without_a_platform_service_or_when_disabled() {
    let _app = start_app();
    let action = ShowAppNotificationAction::new();
    action.set_title(Some("Title".into()));
    assert!(!as_bool(action.execute(None, None)));

    let fake = bind_fake();
    action.set_is_enabled(false);
    assert!(!as_bool(action.execute(None, None)));
    assert!(fake.shown.borrow().is_empty());
}

#[test]
fn markup_names_the_action_its_buttons_and_the_enumerations_without_a_prefix() {
    let _app = start_app();
    const XAML: &str = r#"
        <ShowAppNotificationAction
            xmlns="https://github.com/ferroui"
            Title="Andrew sent you a picture"
            Text="Check this out"
            Arguments="conversation=9813"
            Tag="t1"
            Group="g1"
            ChannelId="pictures"
            AudioUri="ms-appx:///Sounds/picture.wav"
            Scenario="Reminder">
          <AppNotificationButtonDefinition Content="Open" Arguments="action=open" ButtonStyle="Success" />
          <AppNotificationButtonDefinition Content="Delete" Arguments="action=delete" ButtonStyle="Critical"
                                           ActivationType="Background" />
        </ShowAppNotificationAction>
        "#;

    let mut configuration = RuntimeXamlLoaderConfiguration::new();
    configuration.local_assembly = Some(&ASSEMBLY);
    let result = FerroRuntimeXamlLoader::load_document(RuntimeXamlLoaderDocument::new(XAML), Some(configuration))
        .unwrap_or_else(|error| match error.inner_exception() {
            Some(inner) => panic!("the document failed to load: {}\n ---> {inner}", error.message()),
            None => panic!("the document failed to load: {}", error.message()),
        });
    let action = from_markup_value::<Ref<ShowAppNotificationAction>>(&Some(result)).expect("the action");

    assert_eq!(action.title().as_deref(), Some("Andrew sent you a picture"));
    assert_eq!(action.scenario(), AppNotificationScenario::Reminder);
    let notification = action.build_notification();
    assert_eq!(notification.texts(), ["Andrew sent you a picture", "Check this out"]);
    assert_eq!(notification.argument_string(), "conversation=9813");
    assert_eq!(notification.tag(), "t1");
    assert_eq!(notification.buttons().len(), 2);
    assert_eq!(notification.buttons()[0].content(), "Open");
    assert_eq!(notification.buttons()[0].button_style(), AppNotificationButtonStyle::Success);
    assert_eq!(notification.buttons()[1].argument_string(), "action=delete");
    assert_eq!(notification.buttons()[1].button_style(), AppNotificationButtonStyle::Critical);
    assert_eq!(notification.buttons()[1].activation_type(), AppNotificationActivationType::Background);
    assert_eq!(notification.channel_id(), Some("pictures"));
    assert_eq!(notification.audio_uri(), Some("ms-appx:///Sounds/picture.wav"));
}
