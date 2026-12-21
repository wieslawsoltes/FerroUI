//! The code behind of the AppNotification, BadgeNotificationManager and JumpList pages (the
//! handlers of `AppNotificationPage.xaml.cs`, `BadgeNotificationManagerPage.xaml.cs` and
//! `JumpListPage.xaml.cs`) over the services FerroUI has for them.
//!
//! The notifications are those of `AppNotificationManager` (#1276): the notification center of
//! the system shows them when the app registered the platform's notification service
//! (`use_platform_app_notifications`) and the service can serve the app; otherwise a card of the
//! window's `WindowNotificationManager` shows what the notification would. The badge is that of
//! `BadgeNotificationManager` (#1276): the system shows it on the app's icon where the app
//! registered the platform's badge service (`use_platform_badge_notifications`) and the service
//! can serve the app, and an `InfoBadge` on a preview of the app's icon shows it on the page in
//! any case. The jump list is that of `JumpList` (#1276): the platform shows it where the app
//! registered the platform's jump list service (`use_platform_jump_list`) and the platform has
//! one (the jump list of the taskbar button on Windows, the dock menu on macOS, the launcher's
//! shortcuts on Android and the quick actions on iOS).
//! Everything the pages draw is ordinary controls, drawn by each backend's GPU renderer.

use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{FontFamily, FontWeight, IBrush, ImageBrush, Stretch, TextWrapping};
use ferroui_base::platform::jump_list::{JumpList, JumpListItem, JumpListItemInvokedEventArgs};
use ferroui_base::platform::notifications::{
    AppNotification, AppNotificationBuilder, AppNotificationButton, AppNotificationComboBox,
    AppNotificationImageCrop, AppNotificationManager, AppNotificationProgressBar,
    AppNotificationSoundEvent, BadgeNotificationGlyph, BadgeNotificationManager,
};
use ferroui_base::utilities::{CultureInfo, DateTime};
use ferroui_base::reactive::Subscription;
use ferroui_base::{BoxedValue, Ref, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::SelectingItemsControl;
use ferroui_controls::shapes::Ellipse;
use ferroui_controls::{
    Button, ColumnDefinitions, ComboBox, Control, FontIconSource, Grid, Image,
    InfoBadge, InfoBar, InfoBarSeverity, NotificationCard, NotificationPosition, NotificationType, NumberBox,
    ProgressBar, StackPanel, TextBlock, TextBox, TopLevel, WindowNotificationManager,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

pub(crate) fn wire(page_id: &str, root: &Ref<Control>) {
    match page_id {
        "AppNotification" => wire_app_notification(root),
        "BadgeNotificationManager" => wire_badge_notification_manager(root),
        "JumpList" => wire_jump_list(root),
        _ => {}
    }
}

// --- AppNotification ---

/// The source's `appNotificationSoundEvents`: the members of `AppNotificationSoundEvent` the
/// ComboBox lists, `Default` selected.
pub(crate) const SOUND_EVENTS: [AppNotificationSoundEvent; 6] = [
    AppNotificationSoundEvent::Default,
    AppNotificationSoundEvent::IM,
    AppNotificationSoundEvent::Reminder,
    AppNotificationSoundEvent::SMS,
    AppNotificationSoundEvent::Alarm,
    AppNotificationSoundEvent::Call,
];

/// The card of a notification in the window: its content, and whether it stays until it is
/// closed.
pub(crate) struct NotificationCardContent {
    pub content: Ref<StackPanel>,
    pub keep_open: bool,
}

/// The content of the card that shows `notification` in the window, where the platform has no
/// notification service. A notification with inputs stays until it is closed or a button is
/// clicked, as a Windows notification with inputs waits for them; the others close after the
/// manager's time.
pub(crate) fn card_content(notification: &AppNotification) -> NotificationCardContent {
    let content = StackPanel::new();
    content.set_spacing(8.0);
    content.set_name(Some("NotificationContent".into()));

    if let Some(uri) = notification.hero_image() {
        let hero = Image::new();
        hero.set_name(Some("NotificationHeroImage".into()));
        hero.set_height(150.0);
        hero.set_stretch(Stretch::UniformToFill);
        if let Ok(bitmap) = crate::assets::load_bitmap(uri) {
            hero.set_source(Some(Rc::new(bitmap)));
        }
        content.children().add(hero);
    }

    let header = Grid::new();
    header.set_column_definitions(
        ColumnDefinitions::parse("Auto,*").expect("the columns of the header"),
    );
    header.set_column_spacing(12.0);
    let texts = StackPanel::new();
    texts.set_spacing(2.0);
    if let Some((uri, crop)) = notification.app_logo_override() {
        let logo = app_logo(uri, crop);
        logo.set_vertical_alignment(VerticalAlignment::Top);
        header.children().add(logo);
        Grid::set_column(&texts, 1);
    } else {
        Grid::set_column_span(&texts, 2);
    }
    for (index, text) in notification.texts().iter().enumerate() {
        let block = text_block(
            text,
            if index == 0 {
                "NotificationTitle"
            } else {
                "NotificationText"
            },
        );
        if index == 0 {
            block.set_font_weight(FontWeight::SemiBold);
        }
        texts.children().add(block);
    }
    if let Some(attribution) = notification.attribution_text() {
        let block = caption(attribution, "NotificationAttribution");
        texts.children().add(block);
    }
    if let Some(time) = notification.time_stamp() {
        let block = caption(
            &time.to_string_format("t", &CultureInfo::current_formatting()),
            "NotificationTimeStamp",
        );
        texts.children().add(block);
    }
    if let Some(event) = notification.audio_event() {
        texts.children().add(caption(
            &format!("Sound: {}", event.name()),
            "NotificationSoundEvent",
        ));
    }
    header.children().add(texts);
    content.children().add(header);

    for input in notification.combo_boxes() {
        let combo = ComboBox::new();
        combo.set_name(Some(input.id().into()));
        combo.set_horizontal_alignment(HorizontalAlignment::Stretch);
        for (_, item) in input.items() {
            combo
                .items()
                .add(Some(Rc::new(item.to_string()) as BoxedValue));
        }
        if let Some(selected) = input.selected_item() {
            if let Some(index) = input.items().iter().position(|(id, _)| id == selected) {
                combo.set_selected_index(index as i32);
            }
        }
        content.children().add(combo);
    }
    for input in notification.text_boxes() {
        let text_box = TextBox::new();
        text_box.set_name(Some(input.id().to_string()));
        text_box.set_placeholder_text(Some(input.placeholder_text()));
        text_box.set_text(Some(input.title()));
        content.children().add(text_box);
    }

    if let Some(progress) = notification.progress_bar() {
        content.children().add(progress_bar(progress));
    }

    if !notification.buttons().is_empty() {
        let row = Grid::new();
        let columns = vec!["*"; notification.buttons().len()].join(",");
        row.set_column_definitions(
            ColumnDefinitions::parse(&columns).expect("the columns of the buttons"),
        );
        row.set_column_spacing(8.0);
        let weak_content = content.downgrade();
        for (index, source) in notification.buttons().iter().enumerate() {
            let button = Button::new();
            button.set_name(Some(format!("NotificationButton{index}")));
            button.set_content(Some(Rc::new(source.content().to_string()) as BoxedValue));
            button.set_horizontal_alignment(HorizontalAlignment::Stretch);
            button.set_command_parameter(Some(Rc::new(source.argument_string()) as BoxedValue));
            Grid::set_column(&button, index as i32);
            let weak_content = weak_content.clone();
            button.click(move |_, _| {
                // A click on a button of a Windows notification dismisses it and activates the
                // app with the button's arguments, which the source's app does not handle.
                if let Some(card) = weak_content.upgrade().and_then(|content| {
                    content.find_ancestor_of_type::<NotificationCard>(false)
                }) {
                    card.close();
                }
            });
            row.children().add(button);
        }
        content.children().add(row);
    }

    NotificationCardContent {
        content,
        keep_open: notification.has_inputs(),
    }
}

fn text_block(text: &str, name: &str) -> Ref<TextBlock> {
    let block = TextBlock::new();
    block.set_name(Some(name.into()));
    block.set_text(Some(text));
    block.set_text_wrapping(TextWrapping::Wrap);
    block
}

fn caption(text: &str, name: &str) -> Ref<TextBlock> {
    let block = text_block(text, name);
    block.set_font_size(12.0);
    block.set_opacity(0.8);
    block
}

/// `SetAppLogoOverride`: the logo at the size of a Windows notification's logo (48), a circle
/// with `AppNotificationImageCrop.Circle`.
fn app_logo(uri: &str, crop: AppNotificationImageCrop) -> Ref<Control> {
    let bitmap = crate::assets::load_bitmap(uri).ok().map(Rc::new);
    let logo: Ref<Control> = match crop {
        AppNotificationImageCrop::Circle => {
            let ellipse = Ellipse::new();
            if let Some(bitmap) = bitmap {
                let brush = ImageBrush::new();
                brush.set_stretch(Stretch::UniformToFill);
                brush.set_source(Some(bitmap));
                let brush: Rc<dyn IBrush> = brush.into();
                ellipse.set_fill(Some(brush));
            }
            ellipse.upcast()
        }
        AppNotificationImageCrop::Default => {
            let image = Image::new();
            image.set_stretch(Stretch::Uniform);
            if let Some(bitmap) = bitmap {
                image.set_source(Some(bitmap));
            }
            image.upcast()
        }
    };
    logo.set_name(Some("NotificationAppLogo".into()));
    logo.set_width(48.0);
    logo.set_height(48.0);
    logo
}

/// `AddProgressBar`: the title above the bar, the status below it on the left and the value's
/// text on the right, as a Windows notification lays them out.
fn progress_bar(progress: &AppNotificationProgressBar) -> Ref<Control> {
    let panel = StackPanel::new();
    panel.set_spacing(4.0);
    if let Some(title) = progress.title() {
        panel
            .children()
            .add(text_block(title, "NotificationProgressTitle"));
    }
    let bar = ProgressBar::new();
    bar.set_name(Some("NotificationProgressBar".into()));
    bar.set_minimum(0.0);
    bar.set_maximum(1.0);
    bar.set_range_value(progress.value());
    panel.children().add(bar);
    let row = Grid::new();
    row.set_column_definitions(
        ColumnDefinitions::parse("*,Auto").expect("the columns of the status"),
    );
    row.children()
        .add(caption(progress.status(), "NotificationProgressStatus"));
    let percent = format!("{}%", (progress.value() * 100.0).round());
    let value = caption(
        progress.value_string_override().unwrap_or(&percent),
        "NotificationProgressValue",
    );
    Grid::set_column(&value, 1);
    row.children().add(value);
    panel.children().add(row);
    panel.upcast()
}

ferroui_base::ferro_thread_local! {
    /// The notification manager of each window the page showed a notification in: the source's
    /// `AppNotificationManager.Default` of the app is the manager of the page's window.
    static MANAGERS: RefCell<Vec<(WeakRef<TopLevel>, Ref<WindowNotificationManager>)>> =
        const { RefCell::new(Vec::new()) };
}

/// The notification manager of the window of `root`, created when the page shows its first
/// notification there; `None` for a page that is not in a window.
pub(crate) fn notification_manager(root: &Control) -> Option<Ref<WindowNotificationManager>> {
    let top_level = TopLevel::get_top_level(Some(root))?;
    MANAGERS.with(|managers| {
        let mut managers = managers.borrow_mut();
        managers.retain(|(window, _)| window.upgrade().is_some());
        if let Some((_, manager)) = managers
            .iter()
            .find(|(window, _)| window.upgrade().as_ref() == Some(&top_level))
        {
            return Some(manager.clone());
        }
        let manager = WindowNotificationManager::with_host(Some(&top_level));
        // The corner of the screen where Windows shows its notifications.
        manager.set_position(NotificationPosition::BottomRight);
        // The cards of the first notification go to the items panel of the manager's template.
        manager.apply_template();
        managers.push((top_level.downgrade(), manager.clone()));
        Some(manager)
    })
}

ferroui_base::ferro_thread_local! {
    /// Whether the page registered the app with the notification service
    /// (`AppNotificationManager.Default.Register`, which the source's app calls at start).
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
}

/// Where the page's notifications are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotificationHost {
    /// The notification center of the system, through `AppNotificationManager`.
    System,
    /// Cards of the window's notification manager.
    Window,
}

/// The notification center of the system when the app registered a notification service that
/// can show its notifications, the window otherwise.
pub(crate) fn notification_host() -> NotificationHost {
    if AppNotificationManager::is_supported() {
        NotificationHost::System
    } else {
        NotificationHost::Window
    }
}

/// `AppNotificationManager.Default.Show(notification)`: the notification center of the system,
/// or the card in the window of `root`.
pub(crate) fn show(root: &Control, mut notification: AppNotification) {
    if notification_host() == NotificationHost::System {
        let manager = AppNotificationManager::default();
        if !REGISTERED.with(|registered| registered.replace(true)) {
            manager.register();
        }
        if manager.show(&mut notification).is_ok() {
            return;
        }
    }
    let Some(manager) = notification_manager(root) else {
        return;
    };
    let card = card_content(&notification);
    let expiration = card.keep_open.then_some(Duration::ZERO);
    manager.show_with(
        Control::boxed(card.content),
        NotificationType::Information,
        expiration,
        None,
        None,
        None,
    );
}

/// `ShowNotificationButton_Click`.
pub(crate) fn basic_notification() -> AppNotification {
    AppNotificationBuilder::new()
        .add_text("Welcome to WinUI Gallery")
        .add_text("Explore interactive samples and discover the power of modern Windows UI.")
        .build_notification()
}

/// `ShowInformationalNotificationWithLogoButton_Click` with the selected sound event.
pub(crate) fn informational_notification(sound_event: AppNotificationSoundEvent) -> AppNotification {
    AppNotificationBuilder::new()
        .add_text("Control Highlight: PersonPicture")
        .add_text("Use the PersonPicture control to display user avatars with initials or images.")
        .set_app_logo_override(
            "ferres://WinUIGallery/Assets/ControlImages/PersonPicture.png",
            AppNotificationImageCrop::Circle,
        )
        .set_audio_event(sound_event)
        .set_time_stamp(DateTime::now())
        .build_notification()
}

/// `ShowVisualNotificationWithHeroImageButton_Click`.
pub(crate) fn visual_notification() -> AppNotification {
    AppNotificationBuilder::new()
        .add_text("Harbor Scene with Boats")
        .add_text("A quiet harbor with boats gently anchored in view.")
        .set_hero_image("ferres://WinUIGallery/Assets/SampleMedia/LandscapeImage5.jpg")
        .set_attribution_text("WinUI gallery assets")
        .build_notification()
}

/// `ShowNotificationWithControlsButton_Click`.
pub(crate) fn controls_notification() -> AppNotification {
    AppNotificationBuilder::new()
        .add_text("Survey")
        .add_text("Please select your satisfaction level and leave a comment.")
        .add_combo_box(
            AppNotificationComboBox::new("satisfaction")
                .add_item("1", "Very Bad")
                .add_item("2", "Bad")
                .add_item("3", "Neutral")
                .add_item("4", "Good")
                .add_item("5", "Excellent")
                .set_selected_item("3"),
        )
        .add_text_box("comment", "Leave a comment here...", "")
        .add_button(AppNotificationButton::new("Submit").add_argument("action", "submit_survey"))
        .build_notification()
}

/// `ShowNotificationWithProgressBarButton_Click`.
pub(crate) fn progress_notification() -> AppNotification {
    AppNotificationBuilder::new()
        .add_text("Progress Bar Example")
        .add_text("This is a sample notification showing how to use a progress bar.")
        .add_progress_bar(
            AppNotificationProgressBar::new()
                .set_title("Demo Progress")
                .set_value(0.6)
                .set_value_string_override("60%")
                .set_status("In progress..."),
        )
        .build_notification()
}

fn wire_app_notification(root: &Ref<Control>) {
    let sound_events = root.get_control::<ComboBox>("AppNotificationSoundEventsCombo");
    let weak_sound_events = sound_events.downgrade();
    let selected_sound_event = move || {
        weak_sound_events
            .upgrade()
            .and_then(|combo| usize::try_from(combo.selected_index()).ok())
            .and_then(|index| SOUND_EVENTS.get(index).copied())
            .unwrap_or(SOUND_EVENTS[0])
    };
    let selected_sound_event = Rc::new(selected_sound_event);
    // The InfoBar of where the notifications are shown.
    let system = notification_host() == NotificationHost::System;
    root.get_control::<InfoBar>("NotificationCenterInfoBar")
        .set_is_open(system);
    root.get_control::<InfoBar>("NotificationHostInfoBar")
        .set_is_open(!system);
    let buttons: [(&str, Rc<dyn Fn() -> AppNotification>); 5] = [
        ("ShowNotificationButton", Rc::new(basic_notification)),
        ("ShowInformationalNotificationWithLogoButton", {
            let selected_sound_event = selected_sound_event.clone();
            Rc::new(move || informational_notification(selected_sound_event()))
        }),
        (
            "ShowVisualNotificationWithHeroImageButton",
            Rc::new(visual_notification),
        ),
        (
            "ShowNotificationWithControlsButton",
            Rc::new(controls_notification),
        ),
        (
            "ShowNotificationWithProgressBarButton",
            Rc::new(progress_notification),
        ),
    ];
    for (name, build) in buttons {
        let weak_root = root.downgrade();
        root.get_control::<Button>(name).click(move |_, _| {
            if let Some(root) = weak_root.upgrade() {
                show(&root, build());
            }
        });
    }
}

// --- BadgeNotificationManager ---

/// The members of `BadgeNotificationGlyph` in the order of `Enum.GetValues`, with the Segoe Fluent
/// Icons glyph of the same meaning that the preview shows (`None` shows no badge).
pub(crate) const BADGE_GLYPHS: [(BadgeNotificationGlyph, Option<&str>); 13] = [
    (BadgeNotificationGlyph::None, None),
    (BadgeNotificationGlyph::Activity, Some("\u{E895}")),
    (BadgeNotificationGlyph::Alarm, Some("\u{EA8F}")),
    (BadgeNotificationGlyph::Alert, Some("\u{E7BA}")),
    (BadgeNotificationGlyph::Attention, Some("\u{E8C9}")),
    (BadgeNotificationGlyph::Available, Some("\u{E73E}")),
    (BadgeNotificationGlyph::Away, Some("\u{E823}")),
    (BadgeNotificationGlyph::Busy, Some("\u{E733}")),
    (BadgeNotificationGlyph::Error, Some("\u{E783}")),
    (BadgeNotificationGlyph::NewMessage, Some("\u{E715}")),
    (BadgeNotificationGlyph::Paused, Some("\u{E769}")),
    (BadgeNotificationGlyph::Playing, Some("\u{E768}")),
    (BadgeNotificationGlyph::Unavailable, Some("\u{E711}")),
];

/// The source's `selectedGlyph`: `BadgeNotificationGlyph.Activity`.
pub(crate) const DEFAULT_GLYPH: usize = 1;

/// The badge of the app: a count, or a glyph (an index of [`BADGE_GLYPHS`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Badge {
    Count(u32),
    Glyph(usize),
}

ferroui_base::ferro_thread_local! {
    /// The badge the page set, which the previews show: kept when the page is opened again.
    static CURRENT_BADGE: Cell<Option<Badge>> = const { Cell::new(None) };
}

/// The badge the app shows.
pub(crate) fn current_badge() -> Option<Badge> {
    CURRENT_BADGE.with(Cell::get)
}

/// Whether the system shows the app's badge: the app registered a badge service that can show
/// it (`use_platform_badge_notifications`).
pub(crate) fn is_system_badge() -> bool {
    BadgeNotificationManager::is_supported()
}

/// `BadgeNotificationManager.Current.SetBadgeAsCount`: a count of 0 shows no badge, as on
/// Windows.
pub(crate) fn set_badge_as_count(count: u32) {
    BadgeNotificationManager::current().set_badge_as_count(count);
    CURRENT_BADGE.with(|badge| badge.set((count > 0).then_some(Badge::Count(count))));
}

/// `BadgeNotificationManager.Current.SetBadgeAsGlyph`: `BadgeNotificationGlyph.None` shows no
/// badge.
pub(crate) fn set_badge_as_glyph(glyph: usize) {
    let entry = BADGE_GLYPHS.get(glyph);
    BadgeNotificationManager::current()
        .set_badge_as_glyph(entry.map_or(BadgeNotificationGlyph::None, |(glyph, _)| *glyph));
    let badge = entry.and_then(|(_, code)| code.map(|_| Badge::Glyph(glyph)));
    CURRENT_BADGE.with(|current| current.set(badge));
}

/// `BadgeNotificationManager.Current.ClearBadge`.
pub(crate) fn clear_badge() {
    BadgeNotificationManager::current().clear_badge();
    CURRENT_BADGE.with(|badge| badge.set(None));
}

/// The source's `(uint)BadgeCountBox.Value`: a value that is not a number, or below 0, is 0.
pub(crate) fn badge_count(value: f64) -> u32 {
    if value.is_finite() && value >= 0.0 {
        value.trunc().min(f64::from(u32::MAX)) as u32
    } else {
        0
    }
}

/// The text of the preview's automation name for a badge.
pub(crate) fn badge_description(badge: Option<Badge>) -> String {
    match badge {
        None => "App icon".to_string(),
        Some(Badge::Count(count)) => format!("App icon, badge {count}"),
        Some(Badge::Glyph(glyph)) => format!("App icon, badge {}", BADGE_GLYPHS[glyph].0.name()),
    }
}

/// Shows the app's badge on the previews of the page.
fn show_badge(root: &Control) {
    let badge = current_badge();
    for (preview, info_badge) in [
        ("BadgeCountPreview", "BadgeCountInfoBadge"),
        ("BadgeGlyphPreview", "BadgeGlyphInfoBadge"),
    ] {
        let info_badge = root.get_control::<InfoBadge>(info_badge);
        match badge {
            None => {
                info_badge.set_is_visible(false);
                info_badge.set_icon_source(None);
                info_badge.set_numeric_value(-1);
            }
            Some(Badge::Count(count)) => {
                info_badge.set_icon_source(None);
                info_badge.set_numeric_value(i32::try_from(count).unwrap_or(i32::MAX));
                info_badge.set_is_visible(true);
            }
            Some(Badge::Glyph(glyph)) => {
                let icon = FontIconSource::new();
                icon.set_font_family(FontFamily::new("Segoe Fluent Icons"));
                icon.set_glyph(BADGE_GLYPHS[glyph].1.unwrap_or_default());
                info_badge.set_numeric_value(-1);
                info_badge.set_icon_source(Some(icon.upcast()));
                info_badge.set_is_visible(true);
            }
        }
        AutomationProperties::set_name(
            &root.get_control::<Control>(preview),
            Some(&badge_description(badge)),
        );
    }
}

fn wire_badge_notification_manager(root: &Ref<Control>) {
    // The InfoBar of where the badge is shown.
    let system = is_system_badge();
    root.get_control::<InfoBar>("BadgeSystemInfoBar")
        .set_is_open(system);
    root.get_control::<InfoBar>("BadgeServiceInfoBar")
        .set_is_open(!system);
    // The source's `isBadgeSetted`: the options change the badge once a button of the page set it.
    let is_badge_set = Rc::new(Cell::new(false));
    let count_box = root.get_control::<NumberBox>("BadgeCountBox");
    let glyphs = root.get_control::<ComboBox>("BadgeNotificationGlyphsCombo");
    let weak_count_box = count_box.downgrade();
    let count = move || {
        weak_count_box
            .upgrade()
            .map_or(0, |count_box| badge_count(count_box.value()))
    };
    let weak_glyphs = glyphs.downgrade();
    let glyph = move || {
        weak_glyphs
            .upgrade()
            .and_then(|glyphs| usize::try_from(glyphs.selected_index()).ok())
            .filter(|index| *index < BADGE_GLYPHS.len())
            .unwrap_or(DEFAULT_GLYPH)
    };
    let count: Rc<dyn Fn() -> u32> = Rc::new(count);
    let glyph: Rc<dyn Fn() -> usize> = Rc::new(glyph);

    let on_click = |name: &str, handler: Rc<dyn Fn()>| {
        let weak_root = root.downgrade();
        root.get_control::<Button>(name).click(move |_, _| {
            handler();
            if let Some(root) = weak_root.upgrade() {
                show_badge(&root);
            }
        });
    };
    // SetBadgeCountButton_Click.
    on_click("SetBadgeCountButton", {
        let (count, is_badge_set) = (count.clone(), is_badge_set.clone());
        Rc::new(move || {
            set_badge_as_count(count());
            is_badge_set.set(true);
        })
    });
    // SetBadgeGlyphButton_Click.
    on_click("SetBadgeGlyphButton", {
        let (glyph, is_badge_set) = (glyph.clone(), is_badge_set.clone());
        Rc::new(move || {
            set_badge_as_glyph(glyph());
            is_badge_set.set(true);
        })
    });
    // ClearBadgeButton_Click, the handler of both examples' Clear badge buttons.
    on_click("ClearBadgeCountButton", Rc::new(clear_badge));
    on_click("ClearBadgeGlyphButton", Rc::new(clear_badge));

    // BadgeCountBox_ValueChanged.
    let weak_root = root.downgrade();
    let set = is_badge_set.clone();
    count_box
        .value_changed(move |_| {
            if set.get() {
                set_badge_as_count(count());
                if let Some(root) = weak_root.upgrade() {
                    show_badge(&root);
                }
            }
        })
        .detach();
    // BadgeNotificationGlyphsCombo_SelectionChanged.
    let weak_root = root.downgrade();
    glyphs.property_changed(move |change| {
        if change.property() != SelectingItemsControl::selected_index_property().as_property() {
            return;
        }
        if is_badge_set.get() {
            set_badge_as_glyph(glyph());
            if let Some(root) = weak_root.upgrade() {
                show_badge(&root);
            }
        }
    })
    .detach();
    show_badge(root);
}

// --- JumpList ---

ferroui_base::ferro_thread_local! {
    /// The status line of the page that is open, where an invoked item's arguments are reported.
    static JUMP_LIST_STATUS: RefCell<Option<WeakRef<TextBlock>>> = const { RefCell::new(None) };
    /// The gallery's handler of the items chosen in the jump list, subscribed when the page first
    /// opens (an item that started the app is reported then).
    static JUMP_LIST_INVOKED: RefCell<Option<Subscription>> = const { RefCell::new(None) };
}

/// `JumpList.IsSupported`: the app registered the jump list service of a platform that has one.
pub(crate) fn is_supported() -> bool {
    JumpList::is_supported()
}

/// Where the platform shows the jump list of the app.
pub(crate) const JUMP_LIST_PLACE: &str = if cfg!(target_os = "macos") {
    "the dock menu of WinUI Gallery"
} else if cfg!(windows) {
    "the jump list of WinUI Gallery's taskbar button"
} else if cfg!(target_os = "android") {
    "the shortcuts of WinUI Gallery's launcher icon"
} else if cfg!(target_os = "ios") {
    "the quick actions of WinUI Gallery's home screen icon"
} else {
    "the shortcuts of WinUI Gallery's icon"
};

/// The text of the status line when the item with `arguments` is chosen in the jump list.
pub(crate) fn invoked_text(arguments: &str) -> String {
    format!("The app was activated from its jump list with the arguments {arguments}.")
}

/// Reports a chosen item on the open page.
fn invoked(args: &JumpListItemInvokedEventArgs) {
    let status =
        JUMP_LIST_STATUS.with(|status| status.borrow().as_ref().and_then(WeakRef::upgrade));
    if let Some(status) = status {
        status.set_text(Some(&invoked_text(args.arguments())));
    }
}

/// The text of the status line after the list is saved.
pub(crate) fn saved_text(count: usize) -> String {
    let items = if count == 1 {
        "1 item".to_string()
    } else {
        format!("{count} items")
    };
    format!("The jump list has {items}: they are in {JUMP_LIST_PLACE}.")
}

/// The InfoBar of the page: where the jump list is shown, or why it is not.
pub(crate) fn support_info() -> (InfoBarSeverity, String, &'static str) {
    if is_supported() {
        let message = if cfg!(target_os = "macos") {
            "Right-click the icon of WinUI Gallery in the Dock, or click and hold it, to see the items \
             the examples add."
        } else if cfg!(windows) {
            "Right-click the button of WinUI Gallery on the taskbar to see the items the examples \
             add; an item starts WinUI Gallery with its arguments."
        } else {
            "Touch and hold the icon of WinUI Gallery to see the items the examples add."
        };
        (
            InfoBarSeverity::Informational,
            format!("The jump list is {JUMP_LIST_PLACE}."),
            message,
        )
    } else {
        let message = if cfg!(target_os = "linux") || cfg!(target_family = "wasm") {
            "This platform has no jump list an app changes while it runs: the actions of a desktop \
             entry and the shortcuts of a web app manifest are static."
        } else {
            "WinUI Gallery did not register the jump list service of this platform."
        };
        (
            InfoBarSeverity::Warning,
            "JumpList is not available on this platform.".to_string(),
            message,
        )
    }
}

fn wire_jump_list(root: &Ref<Control>) {
    let (severity, title, message) = support_info();
    let info_bar = root.get_control::<InfoBar>("JumpListSupportInfoBar");
    info_bar.set_severity(severity);
    info_bar.set_title(&title);
    info_bar.set_message(message);
    let status = root.get_control::<TextBlock>("JumpListStatus");
    JUMP_LIST_STATUS.with(|current| *current.borrow_mut() = Some(status.downgrade()));
    JUMP_LIST_INVOKED.with(|subscription| {
        subscription.borrow_mut().get_or_insert_with(|| JumpList::item_invoked(invoked));
    });

    let on_click = |name: &str, handler: fn(&mut Vec<JumpListItem>)| {
        let weak_status = status.downgrade();
        root.get_control::<Button>(name).click(move |_, _| {
            // The source's handlers return when the app has no jump list.
            if !is_supported() {
                return;
            }
            let mut list = JumpList::load_current();
            handler(list.items_mut());
            let text = match list.save() {
                Ok(()) => saved_text(list.items().len()),
                Err(error) => error.to_string(),
            };
            if let Some(status) = weak_status.upgrade() {
                status.set_text(Some(&text));
            }
        });
    };
    on_click("AddTasksButton", add_tasks);
    on_click("ClearTasksButton", Vec::clear);
    on_click("AddCustomGroupButton", add_custom_group);
}

/// `AddTasksButton_Click`. The source's logo (`AppList.targetsize-48.png`) is not in the gallery's
/// assets, and `JumpListItem` has no logo: the items show the app's icon.
pub(crate) fn add_tasks(items: &mut Vec<JumpListItem>) {
    items.push(
        JumpListItem::create_with_arguments("/compose", "New Message")
            .with_description("Compose a new message"),
    );
    items.push(
        JumpListItem::create_with_arguments("/search", "Search")
            .with_description("Search for items"),
    );
}

/// `AddCustomGroupButton_Click`.
pub(crate) fn add_custom_group(items: &mut Vec<JumpListItem>) {
    items.push(
        JumpListItem::create_with_arguments("/project-alpha", "Project Alpha")
            .with_group_name("Projects")
            .with_description("Open Project Alpha"),
    );
    items.push(
        JumpListItem::create_with_arguments("/project-beta", "Project Beta")
            .with_group_name("Projects")
            .with_description("Open Project Beta"),
    );
}

/// Clears the app's notifications, badge and jump list (for the tests).
#[cfg(test)]
pub(crate) fn reset() {
    REGISTERED.with(|registered| registered.set(false));
    JumpList::reset_for_tests();
    JUMP_LIST_INVOKED.with(|subscription| subscription.borrow_mut().take());
    clear_badge();
    MANAGERS.with(|managers| managers.borrow_mut().clear());
}
