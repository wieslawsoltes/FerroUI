//! The AppNotification, BadgeNotificationManager and JumpList pages: the notifications the
//! source builds, shown through a test double of the notification service or by the window's
//! notification manager; the badge of the app on the previews of its icon; and the jump list
//! saved through `JumpList`. Nothing here reaches the notification center, the badge or the jump
//! list of the system: the services of the system are test doubles.

use crate::notification_samples::{
    self, badge_count, badge_description, card_content as notification_card, current_badge,
    invoked_text, notification_host, saved_text, support_info, Badge, NotificationHost,
    BADGE_GLYPHS, DEFAULT_GLYPH, SOUND_EVENTS,
};
use ferroui_base::platform::jump_list::{register_jump_list_impl, IJumpListImpl, JumpList, JumpListError};
use ferroui_base::platform::notifications::{
    register_app_notification_manager_impl, register_badge_notification_manager_impl,
    AppNotification, AppNotificationError, AppNotificationImageCrop, AppNotificationSoundEvent,
    BadgeNotificationGlyph, IAppNotificationManagerImpl, IBadgeNotificationManagerImpl,
};
use ferroui_base::FerroLocator;
use crate::{examples, tests::start};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::{BoxedValue, ObjectType, Ref};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::shapes::Ellipse;
use ferroui_controls::{
    Button, ComboBox, Control, FontIconSource, Image, InfoBadge, InfoBar, InfoBarSeverity,
    NotificationCard, NumberBox, ProgressBar,
    TextBlock, TextBox, Window,
};

fn page(id: &str) -> Ref<Control> {
    examples::create(examples::find(id).unwrap()).unwrap_or_else(|error| panic!("{id}: {error}"))
}

fn click(root: &Control, name: &str) {
    root.get_control::<Button>(name)
        .raise_event(&RoutedEventArgs::with_event(Button::click_event()));
}

/// The element of `name` among the visual descendants of `root` (the content of a notification is
/// built in Rust, without a name scope).
fn named<T: ObjectType>(root: &Control, name: &str) -> Ref<T> {
    root.get_visual_descendants()
        .filter_map(|visual| visual.cast::<Control>())
        .find(|control| control.name().as_deref() == Some(name))
        .and_then(|control| control.cast::<T>())
        .unwrap_or_else(|| panic!("the element {name}"))
}

fn text(root: &Control, name: &str) -> String {
    named::<TextBlock>(root, name).text().unwrap_or_default()
}

fn texts(root: &Control, name: &str) -> Vec<String> {
    root.get_visual_descendants()
        .filter_map(|visual| visual.cast::<TextBlock>())
        .filter(|block| block.name().as_deref() == Some(name))
        .map(|block| block.text().unwrap_or_default())
        .collect()
}

fn string(value: Option<BoxedValue>) -> Option<String> {
    value
        .as_ref()
        .and_then(|value| value.downcast_ref::<String>())
        .cloned()
}

#[test]
fn app_notification_handlers_build_the_source_notifications() {
    let basic = notification_samples::basic_notification();
    assert_eq!(
        basic.texts(),
        [
            "Welcome to WinUI Gallery",
            "Explore interactive samples and discover the power of modern Windows UI."
        ]
    );
    assert!(!basic.has_inputs());

    let informational =
        notification_samples::informational_notification(AppNotificationSoundEvent::SMS);
    assert_eq!(informational.title(), "Control Highlight: PersonPicture");
    assert_eq!(
        informational.app_logo_override(),
        Some((
            "ferres://WinUIGallery/Assets/ControlImages/PersonPicture.png",
            AppNotificationImageCrop::Circle
        ))
    );
    assert_eq!(informational.audio_event(), Some(AppNotificationSoundEvent::SMS));
    assert!(informational.time_stamp().is_some());

    let visual = notification_samples::visual_notification();
    assert_eq!(
        visual.hero_image(),
        Some("ferres://WinUIGallery/Assets/SampleMedia/LandscapeImage5.jpg")
    );
    assert_eq!(visual.attribution_text(), Some("WinUI gallery assets"));

    let controls = notification_samples::controls_notification();
    assert!(controls.has_inputs());
    let satisfaction = &controls.combo_boxes()[0];
    assert_eq!(satisfaction.id(), "satisfaction");
    assert_eq!(satisfaction.items().len(), 5);
    assert_eq!(satisfaction.selected_item(), Some("3"));
    assert_eq!(controls.text_boxes()[0].id(), "comment");
    assert_eq!(controls.buttons()[0].content(), "Submit");
    assert_eq!(controls.buttons()[0].argument_string(), "action=submit_survey");

    let progress = notification_samples::progress_notification();
    let bar = progress.progress_bar().expect("the progress bar");
    assert_eq!(
        (bar.title(), bar.value(), bar.value_string_override(), bar.status()),
        (Some("Demo Progress"), 0.6, Some("60%"), "In progress...")
    );
    assert_eq!(
        SOUND_EVENTS.map(AppNotificationSoundEvent::name),
        ["Default", "IM", "Reminder", "SMS", "Alarm", "Call"]
    );
}

#[test]
fn app_notification_cards_lay_out_the_source_notifications() {
    let _application = start();

    let basic = notification_card(&notification_samples::basic_notification());
    assert!(!basic.keep_open);
    assert_eq!(
        text(&basic.content, "NotificationTitle"),
        "Welcome to WinUI Gallery"
    );
    assert_eq!(
        texts(&basic.content, "NotificationText"),
        ["Explore interactive samples and discover the power of modern Windows UI."]
    );

    let informational = notification_card(&notification_samples::informational_notification(
        AppNotificationSoundEvent::Reminder,
    ));
    assert_eq!(
        text(&informational.content, "NotificationTitle"),
        "Control Highlight: PersonPicture"
    );
    let logo = named::<Ellipse>(&informational.content, "NotificationAppLogo");
    assert_eq!(
        (logo.width(), logo.height()),
        (48.0, 48.0),
        "a circle of a notification's logo size"
    );
    assert_eq!(
        text(&informational.content, "NotificationSoundEvent"),
        "Sound: Reminder"
    );
    assert!(!text(&informational.content, "NotificationTimeStamp").is_empty());

    let visual = notification_card(&notification_samples::visual_notification());
    assert_eq!(
        named::<Image>(&visual.content, "NotificationHeroImage").height(),
        150.0
    );
    assert_eq!(
        text(&visual.content, "NotificationAttribution"),
        "WinUI gallery assets"
    );
    assert_eq!(
        text(&visual.content, "NotificationTitle"),
        "Harbor Scene with Boats"
    );

    let controls = notification_card(&notification_samples::controls_notification());
    assert!(
        controls.keep_open,
        "a notification with inputs waits for them"
    );
    let satisfaction = named::<ComboBox>(&controls.content, "satisfaction");
    assert_eq!(satisfaction.item_count(), 5);
    assert_eq!(satisfaction.selected_index(), 2);
    assert_eq!(
        string(satisfaction.selected_item()).as_deref(),
        Some("Neutral")
    );
    let comment = named::<TextBox>(&controls.content, "comment");
    assert_eq!(
        comment.placeholder_text().as_deref(),
        Some("Leave a comment here...")
    );
    assert_eq!(comment.text().unwrap_or_default(), "");
    let submit = named::<Button>(&controls.content, "NotificationButton0");
    assert_eq!(string(submit.content()).as_deref(), Some("Submit"));
    assert_eq!(
        string(submit.command_parameter()).as_deref(),
        Some("action=submit_survey")
    );

    let progress = notification_card(&notification_samples::progress_notification());
    assert!(!progress.keep_open);
    let bar = named::<ProgressBar>(&progress.content, "NotificationProgressBar");
    assert_eq!((bar.value(), bar.maximum()), (0.6, 1.0));
    assert_eq!(
        text(&progress.content, "NotificationProgressTitle"),
        "Demo Progress"
    );
    assert_eq!(
        text(&progress.content, "NotificationProgressStatus"),
        "In progress..."
    );
    assert_eq!(text(&progress.content, "NotificationProgressValue"), "60%");
}

#[test]
fn app_notification_page_keeps_the_source_options_and_says_where_it_shows() {
    let _application = start();
    let root = page("AppNotification");
    let sound_events = root.get_control::<ComboBox>("AppNotificationSoundEventsCombo");
    assert_eq!(sound_events.item_count(), SOUND_EVENTS.len() as i32);
    assert_eq!(sound_events.selected_index(), 0);
    // Without a notification service the cards of the window show the notifications.
    assert_eq!(notification_host(), NotificationHost::Window);
    assert!(root.get_control::<InfoBar>("NotificationHostInfoBar").is_open());
    assert!(!root.get_control::<InfoBar>("NotificationCenterInfoBar").is_open());
    // A page that is not in a window has no notification manager: the buttons show nothing.
    click(&root, "ShowNotificationButton");
    assert!(notification_samples::notification_manager(&root).is_none());
}

/// The cards of the window's notification manager, in the order they were shown.
fn cards(window: &Ref<Window>) -> Vec<Ref<NotificationCard>> {
    window.update_layout();
    window
        .get_visual_descendants()
        .filter_map(|visual| visual.cast::<NotificationCard>())
        .collect()
}

fn card_content(card: &NotificationCard) -> Ref<Control> {
    card.content()
        .as_ref()
        .and_then(Control::from_boxed)
        .expect("the content of the card")
}

/// The clock of the cards' closing animation: it never pulses, so a closing card stays closing.
#[derive(Default)]
struct IdleClock {
    ticks: ferroui_base::reactive::LightweightSubject<ferroui_base::animation::SignedDuration>,
    state: std::cell::Cell<ferroui_base::animation::PlayState>,
}

impl ferroui_base::reactive::IObservable<ferroui_base::animation::SignedDuration> for IdleClock {
    fn subscribe(
        &self,
        observer: std::rc::Rc<
            dyn ferroui_base::reactive::IObserver<ferroui_base::animation::SignedDuration>,
        >,
    ) -> std::rc::Rc<dyn ferroui_base::reactive::IDisposable> {
        self.ticks.subscribe(observer)
    }
}

impl ferroui_base::animation::IClock for IdleClock {
    fn play_state(&self) -> ferroui_base::animation::PlayState {
        self.state.get()
    }

    fn set_play_state(&self, value: ferroui_base::animation::PlayState) {
        self.state.set(value);
    }
}

impl ferroui_base::animation::IGlobalClock for IdleClock {}

/// [`start`] with a global clock, which the closing card's animation needs.
fn start_with_clock() -> ferroui_controls::testing::UnitTestApplicationScope {
    ferroui_markup_xaml::register_types();
    let services = ferroui_controls::testing::TestServices::styled_window()
        .with_global_clock(std::rc::Rc::new(IdleClock::default()));
    ferroui_controls::testing::UnitTestApplication::start(services)
}

#[test]
fn app_notification_buttons_show_the_source_notifications_in_the_window() {
    let _application = start_with_clock();
    let root = page("AppNotification");
    let window = Window::new();
    window.set_content(Some(Control::boxed(root.clone())));
    window.show();
    window.update_layout();

    click(&root, "ShowNotificationButton");
    let manager = notification_samples::notification_manager(&root)
        .expect("the window's notification manager");
    let shown = cards(&window);
    assert_eq!(shown.len(), 1);
    assert_eq!(
        text(&card_content(&shown[0]), "NotificationTitle"),
        "Welcome to WinUI Gallery"
    );

    // The selected sound event (Reminder) is the one the card names.
    root.get_control::<ComboBox>("AppNotificationSoundEventsCombo")
        .set_selected_index(2);
    click(&root, "ShowInformationalNotificationWithLogoButton");
    let shown = cards(&window);
    assert_eq!(shown.len(), 2);
    assert_eq!(
        text(&card_content(&shown[1]), "NotificationSoundEvent"),
        "Sound: Reminder"
    );
    assert!(
        notification_samples::notification_manager(&root).is_some_and(|again| again == manager),
        "one manager per window"
    );

    click(&root, "ShowNotificationWithControlsButton");
    let shown = cards(&window);
    assert_eq!(shown.len(), 3);
    let survey = shown[2].clone();
    assert!(!survey.is_closing());
    named::<Button>(&card_content(&survey), "NotificationButton0")
        .raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    assert!(survey.is_closing(), "Submit dismisses the notification");
    window.close();
}

/// A notification service that records what the page shows, in place of the system's.
#[derive(Default)]
struct RecordingNotifications {
    registered: std::cell::Cell<u32>,
    shown: std::cell::RefCell<Vec<AppNotification>>,
}

impl IAppNotificationManagerImpl for RecordingNotifications {
    fn is_supported(&self) -> bool {
        true
    }

    fn register(&self) {
        self.registered.set(self.registered.get() + 1);
    }

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        self.shown.borrow_mut().push(notification.clone());
        Ok(())
    }

    fn remove_by_id(&self, _: u32) {}
    fn remove_by_tag(&self, _: &str, _: Option<&str>) {}
    fn remove_by_group(&self, _: &str) {}
    fn remove_all(&self) {}
}

#[test]
fn app_notification_buttons_show_through_the_notification_service_when_there_is_one() {
    let _application = start_with_clock();
    notification_samples::reset();
    let scope = FerroLocator::enter_scope();
    let service = std::rc::Rc::new(RecordingNotifications::default());
    register_app_notification_manager_impl(service.clone());
    assert_eq!(notification_host(), NotificationHost::System);

    let root = page("AppNotification");
    assert!(root.get_control::<InfoBar>("NotificationCenterInfoBar").is_open());
    assert!(!root.get_control::<InfoBar>("NotificationHostInfoBar").is_open());
    let window = Window::new();
    window.set_content(Some(Control::boxed(root.clone())));
    window.show();
    window.update_layout();

    click(&root, "ShowNotificationButton");
    root.get_control::<ComboBox>("AppNotificationSoundEventsCombo")
        .set_selected_index(4);
    click(&root, "ShowInformationalNotificationWithLogoButton");
    click(&root, "ShowNotificationWithControlsButton");
    assert_eq!(service.registered.get(), 1, "the app registers once");
    let shown = service.shown.borrow();
    assert_eq!(
        shown.iter().map(AppNotification::title).collect::<Vec<_>>(),
        ["Welcome to WinUI Gallery", "Control Highlight: PersonPicture", "Survey"]
    );
    assert_eq!(shown[1].audio_event(), Some(AppNotificationSoundEvent::Alarm));
    assert!(shown.iter().all(|notification| notification.id() != 0));
    // Nothing is shown in the window.
    assert!(cards(&window).is_empty());
    drop(shown);
    window.close();
    scope.dispose();
}

#[test]
fn badge_buttons_set_the_count_and_clear_it_on_the_preview() {
    let _application = start();
    notification_samples::reset();
    assert_eq!(
        (badge_count(f64::NAN), badge_count(-1.0), badge_count(3.7)),
        (0, 0, 3)
    );

    let root = page("BadgeNotificationManager");
    // Without a badge service only the preview shows the badge, and the InfoBar says so.
    assert!(!notification_samples::is_system_badge());
    assert!(root.get_control::<InfoBar>("BadgeServiceInfoBar").is_open());
    assert!(!root.get_control::<InfoBar>("BadgeSystemInfoBar").is_open());
    let badge = root.get_control::<InfoBadge>("BadgeCountInfoBadge");
    let count_box = root.get_control::<NumberBox>("BadgeCountBox");
    assert!(!badge.is_visible());
    // BadgeCountBox_ValueChanged changes nothing before a button set the badge.
    count_box.set_numeric_value(9.0);
    assert_eq!(current_badge(), None);
    count_box.set_numeric_value(5.0);

    click(&root, "SetBadgeCountButton");
    assert_eq!(current_badge(), Some(Badge::Count(5)));
    assert!(badge.is_visible());
    assert_eq!(badge.value(), 5);
    let glyph_preview = root.get_control::<InfoBadge>("BadgeGlyphInfoBadge");
    assert_eq!(
        glyph_preview.value(),
        5,
        "both previews show the app's badge"
    );
    assert_eq!(
        AutomationProperties::get_name(&root.get_control::<Control>("BadgeCountPreview"))
            .as_deref(),
        Some("App icon, badge 5")
    );

    count_box.set_numeric_value(7.0);
    assert_eq!(current_badge(), Some(Badge::Count(7)));
    assert_eq!(badge.value(), 7);

    // The badge of the app is kept when the page is opened again.
    let again = page("BadgeNotificationManager");
    assert_eq!(
        again
            .get_control::<InfoBadge>("BadgeCountInfoBadge")
            .value(),
        7
    );

    click(&root, "ClearBadgeCountButton");
    assert_eq!(current_badge(), None);
    assert!(!badge.is_visible());
    assert_eq!(badge_description(None), "App icon");
}

#[test]
fn badge_buttons_set_the_glyph_and_the_selection_follows_once_set() {
    let _application = start();
    notification_samples::reset();
    let root = page("BadgeNotificationManager");
    let glyphs = root.get_control::<ComboBox>("BadgeNotificationGlyphsCombo");
    assert_eq!(glyphs.item_count(), BADGE_GLYPHS.len() as i32);
    assert_eq!(glyphs.selected_index(), DEFAULT_GLYPH as i32);
    assert_eq!(BADGE_GLYPHS[DEFAULT_GLYPH].0, BadgeNotificationGlyph::Activity);
    assert_eq!(
        BADGE_GLYPHS.map(|(glyph, _)| glyph),
        BadgeNotificationGlyph::VALUES,
        "the ComboBox lists the glyphs in the order of their values"
    );
    // BadgeNotificationGlyphsCombo_SelectionChanged changes nothing before a button set the badge.
    glyphs.set_selected_index(8);
    assert_eq!(current_badge(), None);
    glyphs.set_selected_index(DEFAULT_GLYPH as i32);

    click(&root, "SetBadgeGlyphButton");
    assert_eq!(current_badge(), Some(Badge::Glyph(DEFAULT_GLYPH)));
    let badge = root.get_control::<InfoBadge>("BadgeGlyphInfoBadge");
    assert!(badge.is_visible());
    assert_eq!(badge.value(), -1, "a glyph badge shows its icon");
    let glyph = |badge: &InfoBadge| {
        badge
            .icon_source()
            .and_then(|icon| icon.cast::<FontIconSource>())
            .map(|icon| icon.glyph())
    };
    assert_eq!(glyph(&badge).as_deref(), BADGE_GLYPHS[DEFAULT_GLYPH].1);

    glyphs.set_selected_index(8);
    assert_eq!(current_badge(), Some(Badge::Glyph(8)));
    assert_eq!(BADGE_GLYPHS[8].0, BadgeNotificationGlyph::Error);
    assert_eq!(glyph(&badge).as_deref(), BADGE_GLYPHS[8].1);
    assert_eq!(badge_description(current_badge()), "App icon, badge Error");

    // BadgeNotificationGlyph.None shows no badge.
    glyphs.set_selected_index(0);
    assert_eq!(current_badge(), None);
    assert!(!badge.is_visible());

    glyphs.set_selected_index(9);
    assert_eq!(current_badge(), Some(Badge::Glyph(9)));
    click(&root, "ClearBadgeGlyphButton");
    assert_eq!(current_badge(), None);
}

/// A badge service that records what the page sets, in place of the system's.
#[derive(Default)]
struct RecordingBadge {
    calls: std::cell::RefCell<Vec<String>>,
}

impl IBadgeNotificationManagerImpl for RecordingBadge {
    fn is_supported(&self) -> bool {
        true
    }

    fn set_count(&self, count: u32) {
        self.calls.borrow_mut().push(format!("count {count}"));
    }

    fn set_glyph(&self, glyph: BadgeNotificationGlyph) {
        self.calls.borrow_mut().push(format!("glyph {}", glyph.name()));
    }

    fn clear(&self) {
        self.calls.borrow_mut().push("clear".into());
    }
}

#[test]
fn badge_buttons_set_the_badge_of_the_system_when_there_is_a_badge_service() {
    let _application = start();
    notification_samples::reset();
    let scope = FerroLocator::enter_scope();
    let service = std::rc::Rc::new(RecordingBadge::default());
    register_badge_notification_manager_impl(service.clone());
    assert!(notification_samples::is_system_badge());

    let root = page("BadgeNotificationManager");
    assert!(root.get_control::<InfoBar>("BadgeSystemInfoBar").is_open());
    assert!(!root.get_control::<InfoBar>("BadgeServiceInfoBar").is_open());
    root.get_control::<NumberBox>("BadgeCountBox").set_numeric_value(4.0);
    click(&root, "SetBadgeCountButton");
    // The preview shows the badge the system shows.
    assert_eq!(current_badge(), Some(Badge::Count(4)));
    assert_eq!(root.get_control::<InfoBadge>("BadgeCountInfoBadge").value(), 4);
    click(&root, "ClearBadgeCountButton");
    let glyphs = root.get_control::<ComboBox>("BadgeNotificationGlyphsCombo");
    // Once a button set the badge, the selection sets the glyph (and None clears the badge).
    glyphs.set_selected_index(9);
    click(&root, "SetBadgeGlyphButton");
    glyphs.set_selected_index(0);
    click(&root, "ClearBadgeGlyphButton");
    assert_eq!(
        *service.calls.borrow(),
        ["count 4", "clear", "glyph NewMessage", "glyph NewMessage", "clear", "clear"]
    );
    scope.dispose();
}

/// A jump list service that records the lists it is given.
#[derive(Default)]
struct RecordingJumpList {
    saved: std::cell::RefCell<Vec<JumpList>>,
}

impl IJumpListImpl for RecordingJumpList {
    fn is_supported(&self) -> bool {
        true
    }

    fn save(&self, list: &JumpList) -> Result<(), JumpListError> {
        self.saved.borrow_mut().push(list.clone());
        Ok(())
    }
}

/// The items of a saved list: the display names, a group's in brackets before them.
fn shown(list: &JumpList) -> Vec<String> {
    list.items()
        .iter()
        .map(|item| match item.group_name() {
            "" => item.display_name().to_string(),
            group => format!("[{group}] {}", item.display_name()),
        })
        .collect()
}

fn with_jump_list(test: impl FnOnce(&RecordingJumpList)) {
    let _application = start();
    notification_samples::reset();
    let scope = FerroLocator::enter_scope();
    let service = std::rc::Rc::new(RecordingJumpList::default());
    register_jump_list_impl(service.clone());
    test(&service);
    notification_samples::reset();
    scope.dispose();
}

#[test]
fn jump_list_tasks_are_saved_and_clear_empties_the_list() {
    with_jump_list(|service| {
        let root = page("JumpList");
        click(&root, "AddTasksButton");
        let saved = service.saved.borrow().last().cloned().unwrap();
        assert_eq!(shown(&saved), ["New Message", "Search"]);
        assert_eq!(saved.items()[0].arguments(), "/compose");
        assert_eq!(saved.items()[0].description(), "Compose a new message");
        assert_eq!(JumpList::load_current(), saved);
        assert_eq!(
            root.get_control::<TextBlock>("JumpListStatus").text().as_deref(),
            Some(saved_text(2).as_str())
        );

        // The source's handler adds its tasks again on each click.
        click(&root, "AddTasksButton");
        assert_eq!(
            shown(&JumpList::load_current()),
            ["New Message", "Search", "New Message", "Search"]
        );

        click(&root, "ClearTasksButton");
        assert!(JumpList::load_current().items().is_empty());
        assert!(service.saved.borrow().last().unwrap().items().is_empty());
        assert_eq!(service.saved.borrow().len(), 3);
        assert_eq!(
            root.get_control::<TextBlock>("JumpListStatus").text().as_deref(),
            Some(saved_text(0).as_str())
        );
    });
}

#[test]
fn jump_list_group_items_are_in_their_group() {
    with_jump_list(|_| {
        let root = page("JumpList");
        click(&root, "AddTasksButton");
        click(&root, "AddCustomGroupButton");
        let list = JumpList::load_current();
        assert_eq!(
            shown(&list),
            ["New Message", "Search", "[Projects] Project Alpha", "[Projects] Project Beta"]
        );
        assert_eq!(list.items()[2].arguments(), "/project-alpha");
        assert_eq!(list.items()[3].description(), "Open Project Beta");
        // The platforms show the group before the tasks.
        let groups = list.groups();
        assert_eq!(
            groups.iter().map(|group| group.name).collect::<Vec<_>>(),
            [Some("Projects"), None]
        );
    });
}

#[test]
fn jump_list_item_reports_its_arguments_when_invoked() {
    with_jump_list(|_| {
        let root = page("JumpList");
        click(&root, "AddTasksButton");
        JumpList::raise_item_invoked("/search");
        assert_eq!(
            root.get_control::<TextBlock>("JumpListStatus").text().as_deref(),
            Some(invoked_text("/search").as_str())
        );
    });
}

#[test]
fn jump_list_item_that_started_the_app_is_reported_when_the_page_opens() {
    with_jump_list(|_| {
        JumpList::raise_item_invoked("/compose");
        let root = page("JumpList");
        assert_eq!(
            root.get_control::<TextBlock>("JumpListStatus").text().as_deref(),
            Some(invoked_text("/compose").as_str())
        );
    });
}

#[test]
fn jump_list_page_says_where_the_jump_list_is_shown() {
    with_jump_list(|_| {
        let root = page("JumpList");
        let info_bar = root.get_control::<InfoBar>("JumpListSupportInfoBar");
        let (severity, title, message) = support_info();
        assert_eq!(severity, InfoBarSeverity::Informational);
        assert_eq!(
            (info_bar.severity(), info_bar.title(), info_bar.message()),
            (severity, title, message.into())
        );
    });
}

#[test]
fn jump_list_buttons_do_nothing_without_a_jump_list_service() {
    let _application = start();
    notification_samples::reset();
    let scope = FerroLocator::enter_scope();
    assert!(!notification_samples::is_supported());
    let root = page("JumpList");
    let info_bar = root.get_control::<InfoBar>("JumpListSupportInfoBar");
    assert_eq!(info_bar.severity(), InfoBarSeverity::Warning);
    assert_eq!(info_bar.title(), "JumpList is not available on this platform.");
    click(&root, "AddTasksButton");
    assert!(JumpList::load_current().items().is_empty());
    assert_eq!(root.get_control::<TextBlock>("JumpListStatus").text(), None);
    notification_samples::reset();
    scope.dispose();
}
