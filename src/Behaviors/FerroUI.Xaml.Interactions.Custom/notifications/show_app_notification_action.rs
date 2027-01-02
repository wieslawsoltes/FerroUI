//! `ShowAppNotificationAction`: shows a system notification of the application (#1866). Not in
//! the reference, whose notification actions show the in-app notifications of a top level; this
//! one makes the system notifications (`AppNotificationManager`, code-only as in the Windows App
//! SDK) usable from markup.

use ferroui_base::collections::FerroList;
use ferroui_base::utilities::Uri;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_properties, instantiate, BoxedValue, DirectProperty, FerroObject,
    FerroObjectImpl, FerroProperty, Ref, StyledElementImpl, StyledProperty,
};
use ferroui_base::platform::notifications::{
    AppNotification, AppNotificationActivationType, AppNotificationBuilder, AppNotificationButton,
    AppNotificationButtonStyle, AppNotificationManager, AppNotificationScenario,
};
use ferroui_xaml_interactivity::{StyledElementAction, StyledElementActionImpl};
use std::cell::OnceCell;
use std::ops::Deref;
use std::rc::Rc;

/// A button of the notification a [`ShowAppNotificationAction`] shows.
#[repr(C)]
pub struct AppNotificationButtonDefinition {
    base: FerroObject,
}

ferro_class!(AppNotificationButtonDefinition: FerroObject);
ferro_class_info!(AppNotificationButtonDefinition {
    new: AppNotificationButtonDefinition::new,
    markup: {
        content: Content,
    },
});
ferroui_base::ferro_impl_classes!(AppNotificationButtonDefinition: FerroObjectImpl);

ferro_properties! {
    impl AppNotificationButtonDefinition {
        /// Identifies the `Content` property.
        pub fn content_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<AppNotificationButtonDefinition, _>("Content", None)
        }

        /// Identifies the `Arguments` property.
        pub fn arguments_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<AppNotificationButtonDefinition, _>("Arguments", None)
        }

        /// Identifies the `ButtonStyle` property.
        pub fn button_style_property() -> StyledProperty<AppNotificationButtonStyle> {
            FerroProperty::register::<AppNotificationButtonDefinition, _>(
                "ButtonStyle",
                AppNotificationButtonStyle::Default,
            )
        }

        /// Identifies the `ActivationType` property.
        pub fn activation_type_property() -> StyledProperty<AppNotificationActivationType> {
            FerroProperty::register::<AppNotificationButtonDefinition, _>(
                "ActivationType",
                AppNotificationActivationType::Foreground,
            )
        }
    }
}

impl AppNotificationButtonDefinition {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct() -> Self {
        Self { base: FerroObject::construct() }
    }

    /// Creates a button definition.
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// The text of the button.
    pub fn content(&self) -> Option<String> {
        self.get_value(Self::content_property())
    }

    pub fn set_content(&self, value: Option<String>) {
        self.set_value(Self::content_property(), value)
    }

    /// The arguments the button delivers when activated, encoded (`key=value;key=value`, with `%`,
    /// `;` and `=` escaped as `%25`, `%3B` and `%3D`).
    pub fn arguments(&self) -> Option<String> {
        self.get_value(Self::arguments_property())
    }

    pub fn set_arguments(&self, value: Option<String>) {
        self.set_value(Self::arguments_property(), value)
    }

    pub fn button_style(&self) -> AppNotificationButtonStyle {
        self.get_value(Self::button_style_property())
    }

    pub fn set_button_style(&self, value: AppNotificationButtonStyle) {
        self.set_value(Self::button_style_property(), value)
    }

    /// Whether a click brings the application to the front.
    pub fn activation_type(&self) -> AppNotificationActivationType {
        self.get_value(Self::activation_type_property())
    }

    pub fn set_activation_type(&self, value: AppNotificationActivationType) {
        self.set_value(Self::activation_type_property(), value)
    }

    fn to_button(&self) -> AppNotificationButton {
        AppNotificationButton::new(self.content().unwrap_or_default())
            .add_encoded_arguments(self.arguments().as_deref().unwrap_or_default())
            .set_button_style(self.button_style())
            .set_activation_type(self.activation_type())
    }
}

/// The buttons of a [`ShowAppNotificationAction`]: a list of [`AppNotificationButtonDefinition`].
///
/// It is a reference object: clones refer to the same collection and compare by identity.
#[derive(Clone, PartialEq)]
pub struct AppNotificationButtonDefinitions(FerroList<Ref<AppNotificationButtonDefinition>>);

impl AppNotificationButtonDefinitions {
    /// Creates an empty collection.
    pub fn new() -> Self {
        Self(FerroList::new())
    }

    /// The list of the collection.
    pub fn list(&self) -> &FerroList<Ref<AppNotificationButtonDefinition>> {
        &self.0
    }
}

impl Default for AppNotificationButtonDefinitions {
    fn default() -> Self {
        Self::new()
    }
}

impl Deref for AppNotificationButtonDefinitions {
    type Target = FerroList<Ref<AppNotificationButtonDefinition>>;

    fn deref(&self) -> &FerroList<Ref<AppNotificationButtonDefinition>> {
        &self.0
    }
}

impl std::fmt::Debug for AppNotificationButtonDefinitions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AppNotificationButtonDefinitions({})", self.0.count())
    }
}

ferroui_base::ferro_markup_type!(class AppNotificationButtonDefinitions {
    handles: [AppNotificationButtonDefinitions, Option<AppNotificationButtonDefinitions>],
    constructors: [() => AppNotificationButtonDefinitions::new],
    properties: [
        Count: i32 { get: |list: &AppNotificationButtonDefinitions| list.count() as i32 },
    ],
    methods: [
        fn Add(Ref<AppNotificationButtonDefinition>) =>
            |list: &AppNotificationButtonDefinitions, item: Ref<AppNotificationButtonDefinition>| list.add(item)
    ],
});

/// Shows a system notification of the application through [`AppNotificationManager`]: a title, a line of text and an optional second one, an
/// optional hero image, the arguments delivered when the notification is activated, a tag, a
/// group, a channel, a sound, a scenario and the buttons (the content of the action in markup).
///
/// The action returns `false` where notifications are not supported or the platform refuses the
/// notification. The clicks arrive at `AppNotificationManager::notification_invoked` once the
/// application registered.
#[repr(C)]
pub struct ShowAppNotificationAction {
    base: StyledElementAction,
    buttons: OnceCell<AppNotificationButtonDefinitions>,
}

ferro_class!(ShowAppNotificationAction: StyledElementAction);
ferro_class_info!(ShowAppNotificationAction {
    new: ShowAppNotificationAction::new,
    markup: {
        content: Buttons,
    },
});
ferroui_base::ferro_impl_classes!(ShowAppNotificationAction: FerroObjectImpl, StyledElementImpl);

ferro_properties! {
    impl ShowAppNotificationAction {
        /// Identifies the `Title` property.
        pub fn title_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<ShowAppNotificationAction, _>("Title", None)
        }

        /// Identifies the `Text` property.
        pub fn text_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<ShowAppNotificationAction, _>("Text", None)
        }

        /// Identifies the `AdditionalText` property.
        pub fn additional_text_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<ShowAppNotificationAction, _>("AdditionalText", None)
        }

        /// Identifies the `HeroImage` property.
        pub fn hero_image_property() -> StyledProperty<Option<Uri>> {
            FerroProperty::register::<ShowAppNotificationAction, _>("HeroImage", None)
        }

        /// Identifies the `Arguments` property.
        pub fn arguments_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<ShowAppNotificationAction, _>("Arguments", None)
        }

        /// Identifies the `Tag` property.
        pub fn tag_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<ShowAppNotificationAction, _>("Tag", None)
        }

        /// Identifies the `Group` property.
        pub fn group_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<ShowAppNotificationAction, _>("Group", None)
        }

        /// Identifies the `ChannelId` property.
        pub fn channel_id_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<ShowAppNotificationAction, _>("ChannelId", None)
        }

        /// Identifies the `AudioUri` property.
        pub fn audio_uri_property() -> StyledProperty<Option<Uri>> {
            FerroProperty::register::<ShowAppNotificationAction, _>("AudioUri", None)
        }

        /// Identifies the `Scenario` property.
        pub fn scenario_property() -> StyledProperty<AppNotificationScenario> {
            FerroProperty::register::<ShowAppNotificationAction, _>("Scenario", AppNotificationScenario::Default)
        }

        /// Identifies the `Buttons` property.
        pub fn buttons_property() -> DirectProperty<ShowAppNotificationAction, AppNotificationButtonDefinitions> {
            FerroProperty::register_direct::<ShowAppNotificationAction, _>(
                "Buttons",
                |action| action.buttons(),
                None,
                AppNotificationButtonDefinitions::new(),
            )
        }
    }
}

#[ferroui_base::ferro_override]
impl StyledElementActionImpl for ShowAppNotificationAction {
    fn execute(this: &Self, _sender: Option<&BoxedValue>, _parameter: Option<&BoxedValue>) -> Option<BoxedValue> {
        if !this.is_enabled() {
            return Some(Rc::new(false));
        }
        let mut notification = this.build_notification();
        let shown = AppNotificationManager.show(&mut notification);
        Some(Rc::new(shown.is_ok()))
    }
}

impl ShowAppNotificationAction {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: StyledElementAction::construct(), buttons: OnceCell::new() }
    }

    /// Creates an action.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The notification the action shows, built from its properties.
    pub fn build_notification(&self) -> AppNotification {
        let mut builder = AppNotificationBuilder::new().add_text(self.title().unwrap_or_default());
        if let Some(text) = self.text() {
            builder = builder.add_text(text);
        }
        if let Some(text) = self.additional_text() {
            builder = builder.add_text(text);
        }
        if let Some(image) = self.hero_image() {
            builder = builder.set_hero_image(image.to_string());
        }
        if let Some(arguments) = self.arguments() {
            builder = builder.add_encoded_arguments(&arguments);
        }
        if let Some(tag) = self.tag() {
            builder = builder.set_tag(tag);
        }
        if let Some(group) = self.group() {
            builder = builder.set_group(group);
        }
        if let Some(channel_id) = self.channel_id() {
            builder = builder.set_channel_id(channel_id);
        }
        if let Some(audio) = self.audio_uri() {
            builder = builder.set_audio_uri(audio.to_string());
        }
        builder = builder.set_scenario(self.scenario());
        for button in self.buttons().to_vec() {
            builder = builder.add_button(button.to_button());
        }
        builder.build_notification()
    }

    /// The first line of the notification.
    pub fn title(&self) -> Option<String> {
        self.get_value(Self::title_property())
    }

    pub fn set_title(&self, value: Option<String>) {
        self.set_value(Self::title_property(), value)
    }

    /// The line of text below the title.
    pub fn text(&self) -> Option<String> {
        self.get_value(Self::text_property())
    }

    pub fn set_text(&self, value: Option<String>) {
        self.set_value(Self::text_property(), value)
    }

    /// A second line of text.
    pub fn additional_text(&self) -> Option<String> {
        self.get_value(Self::additional_text_property())
    }

    pub fn set_additional_text(&self, value: Option<String>) {
        self.set_value(Self::additional_text_property(), value)
    }

    /// The image shown across the notification.
    pub fn hero_image(&self) -> Option<Uri> {
        self.get_value(Self::hero_image_property())
    }

    pub fn set_hero_image(&self, value: Option<Uri>) {
        self.set_value(Self::hero_image_property(), value)
    }

    /// The arguments delivered when the notification is activated, encoded (`key=value;key=value`,
    /// with `%`, `;` and `=` escaped as `%25`, `%3B` and `%3D`).
    pub fn arguments(&self) -> Option<String> {
        self.get_value(Self::arguments_property())
    }

    pub fn set_arguments(&self, value: Option<String>) {
        self.set_value(Self::arguments_property(), value)
    }

    /// The tag: a notification with the tag and group of one that is shown replaces it.
    pub fn tag(&self) -> Option<String> {
        self.get_value(Self::tag_property())
    }

    pub fn set_tag(&self, value: Option<String>) {
        self.set_value(Self::tag_property(), value)
    }

    pub fn group(&self) -> Option<String> {
        self.get_value(Self::group_property())
    }

    pub fn set_group(&self, value: Option<String>) {
        self.set_value(Self::group_property(), value)
    }

    /// The id of the channel the notification is posted to, where the platform has channels
    /// (Android).
    pub fn channel_id(&self) -> Option<String> {
        self.get_value(Self::channel_id_property())
    }

    pub fn set_channel_id(&self, value: Option<String>) {
        self.set_value(Self::channel_id_property(), value)
    }

    /// The sound the notification plays in place of the platform's (see
    /// `AppNotificationBuilder::set_audio_uri` for the URIs each platform plays).
    pub fn audio_uri(&self) -> Option<Uri> {
        self.get_value(Self::audio_uri_property())
    }

    pub fn set_audio_uri(&self, value: Option<Uri>) {
        self.set_value(Self::audio_uri_property(), value)
    }

    pub fn scenario(&self) -> AppNotificationScenario {
        self.get_value(Self::scenario_property())
    }

    pub fn set_scenario(&self, value: AppNotificationScenario) {
        self.set_value(Self::scenario_property(), value)
    }

    /// The buttons of the notification, in order.
    pub fn buttons(&self) -> AppNotificationButtonDefinitions {
        self.buttons.get_or_init(AppNotificationButtonDefinitions::new).clone()
    }
}
