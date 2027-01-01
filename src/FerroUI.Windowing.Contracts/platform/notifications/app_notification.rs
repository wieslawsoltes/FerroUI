//! What a notification shows (`AppNotification`) and its builder (`AppNotificationBuilder`).

use ferroui_platform_core::utilities::DateTime;
use std::fmt::Write;

/// The crop of an image of a notification (`AppNotificationImageCrop`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppNotificationImageCrop {
    /// The image as it is.
    #[default]
    Default,
    /// The image cropped to a circle.
    Circle,
}

/// The sound a notification plays (`AppNotificationSoundEvent`). Each platform plays the sound of
/// its own that comes closest, or its default sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppNotificationSoundEvent {
    /// The default sound of a notification.
    #[default]
    Default,
    /// An instant message.
    IM,
    /// An e-mail.
    Mail,
    /// A reminder.
    Reminder,
    /// A text message.
    SMS,
    /// An alarm.
    Alarm,
    /// An incoming call.
    Call,
}

impl AppNotificationSoundEvent {
    /// Every sound event, in the order of the enumeration.
    pub const ALL: [AppNotificationSoundEvent; 7] = [
        Self::Default,
        Self::IM,
        Self::Mail,
        Self::Reminder,
        Self::SMS,
        Self::Alarm,
        Self::Call,
    ];

    /// The name of the member (`ToString`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::IM => "IM",
            Self::Mail => "Mail",
            Self::Reminder => "Reminder",
            Self::SMS => "SMS",
            Self::Alarm => "Alarm",
            Self::Call => "Call",
        }
    }

    /// The sound event of a Windows notification (`ms-winsoundevent:`).
    pub const fn uri(self) -> &'static str {
        match self {
            Self::Default => "ms-winsoundevent:Notification.Default",
            Self::IM => "ms-winsoundevent:Notification.IM",
            Self::Mail => "ms-winsoundevent:Notification.Mail",
            Self::Reminder => "ms-winsoundevent:Notification.Reminder",
            Self::SMS => "ms-winsoundevent:Notification.SMS",
            Self::Alarm => "ms-winsoundevent:Notification.Looping.Alarm",
            Self::Call => "ms-winsoundevent:Notification.Looping.Call",
        }
    }
}

/// How the platform treats a notification (`AppNotificationScenario`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppNotificationScenario {
    /// An ordinary notification.
    #[default]
    Default,
    /// A reminder, which stays on the screen until the user acts on it.
    Reminder,
    /// An alarm, which stays on the screen and repeats its sound.
    Alarm,
    /// An incoming call.
    IncomingCall,
    /// An important notification, shown even when the user does not want to be disturbed where
    /// the platform allows it.
    Urgent,
}

impl AppNotificationScenario {
    /// The `scenario` of a Windows notification; `None` for the default.
    pub const fn toast_scenario(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::Reminder => Some("reminder"),
            Self::Alarm => Some("alarm"),
            Self::IncomingCall => Some("incomingCall"),
            Self::Urgent => Some("urgent"),
        }
    }
}

/// The look of a button of a notification (`AppNotificationButtonStyle`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppNotificationButtonStyle {
    /// The button of the platform.
    #[default]
    Default,
    /// An action that confirms: green on Windows.
    Success,
    /// An action that destroys or declines: red on Windows, a destructive action on iOS and
    /// macOS.
    Critical,
}

impl AppNotificationButtonStyle {
    /// The `hint-buttonStyle` of a Windows notification; `None` for the default.
    pub const fn toast_button_style(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::Success => Some("Success"),
            Self::Critical => Some("Critical"),
        }
    }
}

/// What a click on a button of a notification does to the application (`ToastActivationType` of
/// the Windows Community Toolkit, whose third member is
/// [`AppNotificationButton::set_invoke_uri`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppNotificationActivationType {
    /// The application comes to the front.
    #[default]
    Foreground,
    /// The application handles the click where it is, without coming to the front: a reply, a
    /// message marked as read. See
    /// [`AppNotificationActivatedEventArgs::get_deferral`](super::AppNotificationActivatedEventArgs::get_deferral)
    /// for work that outlasts the handler.
    Background,
}

impl AppNotificationActivationType {
    /// The `activationType` of a Windows notification; `None` for the default.
    pub const fn toast_activation_type(self) -> Option<&'static str> {
        match self {
            Self::Foreground => None,
            Self::Background => Some("background"),
        }
    }
}

/// The priority of a notification (`AppNotificationPriority`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppNotificationPriority {
    /// The priority of an ordinary notification.
    #[default]
    Default,
    /// Shown above the notifications of the default priority, and as a banner where the platform
    /// shows banners for important notifications only.
    High,
}

/// A button of a notification (`AppNotificationButton`): its content and the arguments the
/// application is activated with when it is clicked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppNotificationButton {
    content: String,
    arguments: Vec<(String, String)>,
    input_id: Option<String>,
    invoke_uri: Option<String>,
    icon: Option<String>,
    tool_tip: Option<String>,
    button_style: AppNotificationButtonStyle,
    activation_type: AppNotificationActivationType,
}

impl AppNotificationButton {
    /// A button that shows `content`.
    pub fn new(content: impl Into<String>) -> Self {
        Self { content: content.into(), ..Self::default() }
    }

    /// Adds an argument the application is given when the button is clicked (`AddArgument`).
    pub fn add_argument(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.arguments.push((key.into(), value.into()));
        self
    }

    /// Adds the arguments of an arguments string (`key=value;key=value`, escaped as
    /// [`argument_string`](Self::argument_string) writes them), in their order. Not in the
    /// Windows App SDK: the form markup gives them in (`ShowAppNotificationAction`).
    pub fn add_encoded_arguments(mut self, arguments: &str) -> Self {
        self.arguments.extend(parse_arguments(arguments));
        self
    }

    /// Places the button next to the text box `id` (`SetInputId`).
    pub fn set_input_id(mut self, id: impl Into<String>) -> Self {
        self.input_id = Some(id.into());
        self
    }

    /// Opens `uri` when the button is clicked, in place of activating the application
    /// (`SetInvokeUri`).
    pub fn set_invoke_uri(mut self, uri: impl Into<String>) -> Self {
        self.invoke_uri = Some(uri.into());
        self
    }

    /// Shows the image at `uri` on the button (`SetIcon`).
    pub fn set_icon(mut self, uri: impl Into<String>) -> Self {
        self.icon = Some(uri.into());
        self
    }

    /// Sets the text shown when the pointer is over the button (`SetToolTip`).
    pub fn set_tool_tip(mut self, tool_tip: impl Into<String>) -> Self {
        self.tool_tip = Some(tool_tip.into());
        self
    }

    /// Sets the look of the button (`SetButtonStyle`).
    pub fn set_button_style(mut self, style: AppNotificationButtonStyle) -> Self {
        self.button_style = style;
        self
    }

    /// Sets whether a click brings the application to the front (`ToastButton.ActivationType` of
    /// the Windows Community Toolkit; the Windows App SDK leaves it to the application, as Windows
    /// does for a desktop application).
    pub fn set_activation_type(mut self, activation_type: AppNotificationActivationType) -> Self {
        self.activation_type = activation_type;
        self
    }

    /// What the button shows.
    pub fn content(&self) -> &str {
        &self.content
    }

    /// The arguments of the button, in the order they were added.
    pub fn arguments(&self) -> &[(String, String)] {
        &self.arguments
    }

    /// The arguments as one string: `key=value` pairs separated by `;`, with `%`, `;` and `=`
    /// of the keys and values escaped (the arguments string of a Windows notification).
    pub fn argument_string(&self) -> String {
        argument_string(&self.arguments)
    }

    /// The text box the button is placed next to.
    pub fn input_id(&self) -> Option<&str> {
        self.input_id.as_deref()
    }

    /// The URI the button opens, in place of activating the application.
    pub fn invoke_uri(&self) -> Option<&str> {
        self.invoke_uri.as_deref()
    }

    /// The URI of the image on the button.
    pub fn icon(&self) -> Option<&str> {
        self.icon.as_deref()
    }

    /// The text shown when the pointer is over the button.
    pub fn tool_tip(&self) -> Option<&str> {
        self.tool_tip.as_deref()
    }

    /// The look of the button.
    pub fn button_style(&self) -> AppNotificationButtonStyle {
        self.button_style
    }

    /// Whether a click brings the application to the front.
    pub fn activation_type(&self) -> AppNotificationActivationType {
        self.activation_type
    }
}

/// The header notifications share (`ToastHeader` of the Windows Community Toolkit): the
/// notifications with the same header id are shown under it, and a click on the header activates
/// the application with its arguments.
///
/// Windows shows it in the notification center, Android as the summary of the notifications of a
/// [`group`](AppNotification::group). The other platforms group by the group alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppNotificationHeader {
    id: String,
    title: String,
    arguments: Vec<(String, String)>,
}

impl AppNotificationHeader {
    /// A header that shows `title`.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self { id: id.into(), title: title.into(), arguments: Vec::new() }
    }

    /// Adds an argument the application is given when the header is clicked.
    pub fn add_argument(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.arguments.push((key.into(), value.into()));
        self
    }

    /// The id the notifications under the header share.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// What the header shows.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The arguments of the header, in the order they were added.
    pub fn arguments(&self) -> &[(String, String)] {
        &self.arguments
    }

    /// The arguments as one string (see [`AppNotificationButton::argument_string`]).
    pub fn argument_string(&self) -> String {
        argument_string(&self.arguments)
    }
}

/// A list the user picks an item of (`AppNotificationComboBox`): the id of the input, its items
/// (id and content) and the id of the item selected at first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppNotificationComboBox {
    id: String,
    title: Option<String>,
    items: Vec<(String, String)>,
    selected_item: Option<String>,
}

impl AppNotificationComboBox {
    /// A combo box whose selection the application is given as the input `id`.
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into(), ..Self::default() }
    }

    /// Adds an item (`AddItem`).
    pub fn add_item(mut self, id: impl Into<String>, content: impl Into<String>) -> Self {
        self.items.push((id.into(), content.into()));
        self
    }

    /// Selects the item `id` (`SetSelectedItem`).
    pub fn set_selected_item(mut self, id: impl Into<String>) -> Self {
        self.selected_item = Some(id.into());
        self
    }

    /// Sets the title shown above the combo box (`SetTitle`).
    pub fn set_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The id of the input.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The title shown above the combo box.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The items: their ids and what they show.
    pub fn items(&self) -> &[(String, String)] {
        &self.items
    }

    /// The id of the item selected at first.
    pub fn selected_item(&self) -> Option<&str> {
        self.selected_item.as_deref()
    }
}

/// A text box of a notification (`AddTextBox`): the id of the input, the text shown while it is
/// empty and the title shown above it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppNotificationTextBox {
    id: String,
    placeholder_text: String,
    title: String,
}

impl AppNotificationTextBox {
    /// A text box whose text the application is given as the input `id`.
    pub fn new(
        id: impl Into<String>,
        placeholder_text: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        Self { id: id.into(), placeholder_text: placeholder_text.into(), title: title.into() }
    }

    /// The id of the input.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The text shown while the text box is empty.
    pub fn placeholder_text(&self) -> &str {
        &self.placeholder_text
    }

    /// The title shown above the text box.
    pub fn title(&self) -> &str {
        &self.title
    }
}

/// The progress bar of a notification (`AppNotificationProgressBar`): its title, its value from 0
/// to 1, the text shown for the value and its status.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppNotificationProgressBar {
    title: Option<String>,
    value: f64,
    value_string_override: Option<String>,
    status: String,
}

impl AppNotificationProgressBar {
    /// A progress bar at 0.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the title shown above the bar.
    pub fn set_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Sets the value, from 0 to 1 (clamped).
    pub fn set_value(mut self, value: f64) -> Self {
        self.value = if value.is_nan() { 0.0 } else { value.clamp(0.0, 1.0) };
        self
    }

    /// Sets the text shown for the value, in place of the percentage.
    pub fn set_value_string_override(mut self, text: impl Into<String>) -> Self {
        self.value_string_override = Some(text.into());
        self
    }

    /// Sets the status shown below the bar.
    pub fn set_status(mut self, status: impl Into<String>) -> Self {
        self.status = status.into();
        self
    }

    /// The title shown above the bar.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The value, from 0 to 1.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// The text shown for the value, in place of the percentage.
    pub fn value_string_override(&self) -> Option<&str> {
        self.value_string_override.as_deref()
    }

    /// The status shown below the bar.
    pub fn status(&self) -> &str {
        &self.status
    }
}

/// Someone who wrote a message of a conversation (`Person` of Android, `INPerson` of iOS and
/// macOS): an id the application knows the person by, the name and the picture.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct AppNotificationPerson {
    id: String,
    name: String,
    image: Option<String>,
}

impl AppNotificationPerson {
    /// A person without a picture.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self { id: id.into(), name: name.into(), image: None }
    }

    /// Sets the picture, which the platform shows as a circle: the URI of a file the platform can
    /// read (`file:`, on Android `content:` too).
    pub fn set_image(mut self, uri: impl Into<String>) -> Self {
        self.image = Some(uri.into());
        self
    }

    /// The id the application knows the person by.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The URI of the picture.
    pub fn image(&self) -> Option<&str> {
        self.image.as_deref()
    }
}

/// A message of a conversation (`Notification.MessagingStyle.Message` of Android).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppNotificationMessage {
    text: String,
    time_stamp: Option<DateTime>,
    sender: Option<AppNotificationPerson>,
}

impl AppNotificationMessage {
    /// A message of the user of the device, until [`set_sender`](Self::set_sender) names someone
    /// else.
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    /// Sets when the message was written.
    pub fn set_time_stamp(mut self, time: DateTime) -> Self {
        self.time_stamp = Some(time);
        self
    }

    /// Sets who wrote the message.
    pub fn set_sender(mut self, sender: AppNotificationPerson) -> Self {
        self.sender = Some(sender);
        self
    }

    /// The text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// When the message was written.
    pub fn time_stamp(&self) -> Option<DateTime> {
        self.time_stamp
    }

    /// Who wrote the message; `None` for the user of the device.
    pub fn sender(&self) -> Option<&AppNotificationPerson> {
        self.sender.as_ref()
    }
}

/// The conversation a notification is about, for the platforms that show messages in a way of
/// their own. Not in the Windows App SDK.
///
/// Android shows the messages with their senders and pictures (`Notification.MessagingStyle`) and
/// the notification among the conversations (Android 11 and later); iOS 15, macOS 12 and later
/// show the sender of the last message with the picture (a communication notification, which needs
/// the entitlement of the application). Everywhere else, and there without the entitlement, the
/// notification shows its texts and its images: give it both.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppNotificationConversation {
    id: String,
    title: Option<String>,
    group_conversation: bool,
    user_name: Option<String>,
    image: Option<String>,
    messages: Vec<AppNotificationMessage>,
}

impl AppNotificationConversation {
    /// The conversation the application knows as `id`.
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into(), ..Self::default() }
    }

    /// Sets the title of the conversation (`SetConversationTitle`): the name of a group. A
    /// conversation with one person has the name of the person and needs none.
    pub fn set_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Sets whether more than one other person takes part (`SetGroupConversation`).
    pub fn set_group_conversation(mut self, value: bool) -> Self {
        self.group_conversation = value;
        self
    }

    /// Sets the picture of the conversation: of the group; that of the sender is the default.
    pub fn set_image(mut self, uri: impl Into<String>) -> Self {
        self.image = Some(uri.into());
        self
    }

    /// Sets the name the messages of the user of the device are shown under, such as "You" in the
    /// language of the application.
    pub fn set_user_name(mut self, name: impl Into<String>) -> Self {
        self.user_name = Some(name.into());
        self
    }

    /// Adds a message (`AddMessage`), the oldest first.
    pub fn add_message(mut self, message: AppNotificationMessage) -> Self {
        self.messages.push(message);
        self
    }

    /// The id the application knows the conversation by.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The title of the conversation.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Whether more than one other person takes part.
    pub fn is_group_conversation(&self) -> bool {
        self.group_conversation
    }

    /// The URI of the picture of the conversation.
    pub fn image(&self) -> Option<&str> {
        self.image.as_deref()
    }

    /// The name the messages of the user of the device are shown under.
    pub fn user_name(&self) -> Option<&str> {
        self.user_name.as_deref()
    }

    /// The messages, the oldest first.
    pub fn messages(&self) -> &[AppNotificationMessage] {
        &self.messages
    }
}

/// What a notification shows, built by an [`AppNotificationBuilder`] (`AppNotification`).
///
/// The first text is the title, the others are the body. Each platform shows what its
/// notification center can: see the platform crates for what they leave out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppNotification {
    pub(super) id: u32,
    tag: String,
    group: String,
    texts: Vec<String>,
    attribution_text: Option<String>,
    app_logo: Option<(String, AppNotificationImageCrop)>,
    hero_image: Option<String>,
    inline_image: Option<(String, AppNotificationImageCrop)>,
    app_logo_alternate_text: Option<String>,
    hero_image_alternate_text: Option<String>,
    inline_image_alternate_text: Option<String>,
    time_stamp: Option<DateTime>,
    audio_event: Option<AppNotificationSoundEvent>,
    mute_audio: bool,
    scenario: AppNotificationScenario,
    arguments: Vec<(String, String)>,
    buttons: Vec<AppNotificationButton>,
    text_boxes: Vec<AppNotificationTextBox>,
    combo_boxes: Vec<AppNotificationComboBox>,
    progress: Option<AppNotificationProgressBar>,
    priority: AppNotificationPriority,
    expiration: Option<DateTime>,
    expires_on_reboot: bool,
    suppress_display: bool,
    audio_uri: Option<String>,
    header: Option<AppNotificationHeader>,
    channel_id: Option<String>,
    conversation: Option<AppNotificationConversation>,
}

impl AppNotification {
    /// The id the manager gave the notification when it showed it; 0 before.
    pub fn id(&self) -> u32 {
        self.id
    }

    /// The tag of the notification: a notification shown with the tag (and group) of one that
    /// is shown replaces it.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// Sets the tag.
    pub fn set_tag(&mut self, tag: impl Into<String>) {
        self.tag = tag.into();
    }

    /// The group of the notification.
    pub fn group(&self) -> &str {
        &self.group
    }

    /// Sets the group.
    pub fn set_group(&mut self, group: impl Into<String>) {
        self.group = group.into();
    }

    /// The texts: the title first, then the lines of the body.
    pub fn texts(&self) -> &[String] {
        &self.texts
    }

    /// The title: the first text.
    pub fn title(&self) -> &str {
        self.texts.first().map_or("", String::as_str)
    }

    /// The body: the texts after the first, one per line.
    pub fn body(&self) -> String {
        self.texts.get(1..).unwrap_or_default().join("\n")
    }

    /// The text that says where the notification comes from, below the texts.
    pub fn attribution_text(&self) -> Option<&str> {
        self.attribution_text.as_deref()
    }

    /// The URI of the logo that replaces the app's, and its crop.
    pub fn app_logo_override(&self) -> Option<(&str, AppNotificationImageCrop)> {
        self.app_logo.as_ref().map(|(uri, crop)| (uri.as_str(), *crop))
    }

    /// The URI of the image shown above the texts.
    pub fn hero_image(&self) -> Option<&str> {
        self.hero_image.as_deref()
    }

    /// The URI of the image shown among the texts, and its crop.
    pub fn inline_image(&self) -> Option<(&str, AppNotificationImageCrop)> {
        self.inline_image.as_ref().map(|(uri, crop)| (uri.as_str(), *crop))
    }

    /// The text that describes the logo that replaces the app's, for a screen reader.
    pub fn app_logo_override_alternate_text(&self) -> Option<&str> {
        self.app_logo_alternate_text.as_deref()
    }

    /// The text that describes the image shown above the texts, for a screen reader.
    pub fn hero_image_alternate_text(&self) -> Option<&str> {
        self.hero_image_alternate_text.as_deref()
    }

    /// The text that describes the image shown among the texts, for a screen reader.
    pub fn inline_image_alternate_text(&self) -> Option<&str> {
        self.inline_image_alternate_text.as_deref()
    }

    /// The time the notification shows in place of the time it was shown.
    pub fn time_stamp(&self) -> Option<DateTime> {
        self.time_stamp
    }

    /// The sound the notification plays; `None` for the default.
    pub fn audio_event(&self) -> Option<AppNotificationSoundEvent> {
        self.audio_event
    }

    /// The URI of the sound the notification plays in place of the platform's.
    pub fn audio_uri(&self) -> Option<&str> {
        self.audio_uri.as_deref()
    }

    /// Whether the notification plays no sound.
    pub fn is_audio_muted(&self) -> bool {
        self.mute_audio
    }

    /// How the platform treats the notification.
    pub fn scenario(&self) -> AppNotificationScenario {
        self.scenario
    }

    /// The arguments the application is given when the notification itself is clicked.
    pub fn arguments(&self) -> &[(String, String)] {
        &self.arguments
    }

    /// The arguments as one string (see [`AppNotificationButton::argument_string`]).
    pub fn argument_string(&self) -> String {
        argument_string(&self.arguments)
    }

    /// The header the notification is shown under.
    pub fn header(&self) -> Option<&AppNotificationHeader> {
        self.header.as_ref()
    }

    /// The id of the channel the notification is posted to (`ChannelId` of Android).
    pub fn channel_id(&self) -> Option<&str> {
        self.channel_id.as_deref()
    }

    /// The conversation the notification is about.
    pub fn conversation(&self) -> Option<&AppNotificationConversation> {
        self.conversation.as_ref()
    }

    /// The buttons.
    pub fn buttons(&self) -> &[AppNotificationButton] {
        &self.buttons
    }

    /// The text boxes.
    pub fn text_boxes(&self) -> &[AppNotificationTextBox] {
        &self.text_boxes
    }

    /// The combo boxes.
    pub fn combo_boxes(&self) -> &[AppNotificationComboBox] {
        &self.combo_boxes
    }

    /// The progress bar.
    pub fn progress_bar(&self) -> Option<&AppNotificationProgressBar> {
        self.progress.as_ref()
    }

    /// The priority of the notification (`Priority`).
    pub fn priority(&self) -> AppNotificationPriority {
        self.priority
    }

    /// Sets the priority (`Priority`).
    pub fn set_priority(&mut self, priority: AppNotificationPriority) {
        self.priority = priority;
    }

    /// When the platform removes the notification; `None` for the platform's own time
    /// (`Expiration`).
    pub fn expiration(&self) -> Option<DateTime> {
        self.expiration
    }

    /// Sets when the platform removes the notification (`Expiration`).
    pub fn set_expiration(&mut self, expiration: Option<DateTime>) {
        self.expiration = expiration;
    }

    /// Whether the notification is removed when the device restarts (`ExpiresOnReboot`).
    pub fn expires_on_reboot(&self) -> bool {
        self.expires_on_reboot
    }

    /// Sets whether the notification is removed when the device restarts (`ExpiresOnReboot`).
    pub fn set_expires_on_reboot(&mut self, value: bool) {
        self.expires_on_reboot = value;
    }

    /// Whether the notification goes to the notification center without a banner or a sound
    /// (`SuppressDisplay`).
    pub fn suppress_display(&self) -> bool {
        self.suppress_display
    }

    /// Sets whether the notification goes to the notification center without a banner or a
    /// sound (`SuppressDisplay`).
    pub fn set_suppress_display(&mut self, value: bool) {
        self.suppress_display = value;
    }

    /// Whether the notification has inputs, which keep it until the user acts on it.
    pub fn has_inputs(&self) -> bool {
        !self.text_boxes.is_empty() || !self.combo_boxes.is_empty()
    }

    /// The XML of the notification as Windows shows it (`Payload`): the generic template with
    /// the texts, the images and their alternate texts, the progress bar, the inputs, the
    /// buttons and the sound. The control characters XML does not allow are left out of the
    /// texts.
    ///
    /// An image is in the XML only when Windows can load its URI (`file:`, `http:`, `https:`,
    /// `ms-appx:` and `ms-appdata:`): Windows shows no notification whose image it cannot load.
    /// So is a sound (`ms-winsoundevent:`, `ms-appx:`, `ms-appdata:`): with another URI the
    /// notification plays the default one.
    pub fn payload(&self) -> String {
        let mut xml = String::from("<toast");
        let launch = self.argument_string();
        if !launch.is_empty() {
            attribute(&mut xml, "launch", &launch);
        }
        if let Some(scenario) = self.scenario.toast_scenario() {
            attribute(&mut xml, "scenario", scenario);
        }
        if let Some(time) = self.time_stamp {
            attribute(&mut xml, "displayTimestamp", &iso_8601_utc(time));
        }
        if self.buttons.iter().any(|button| button.button_style.toast_button_style().is_some()) {
            xml.push_str(" useButtonStyle=\"true\"");
        }
        xml.push('>');
        if let Some(header) = &self.header {
            xml.push_str("<header");
            attribute(&mut xml, "id", &header.id);
            attribute(&mut xml, "title", &header.title);
            attribute(&mut xml, "arguments", &header.argument_string());
            xml.push_str("/>");
        }
        xml.push_str("<visual><binding template=\"ToastGeneric\">");
        for text in &self.texts {
            element_text(&mut xml, "text", "", text);
        }
        if let Some(attribution) = &self.attribution_text {
            element_text(&mut xml, "text", " placement=\"attribution\"", attribution);
        }
        if let Some((uri, crop)) = self.app_logo.as_ref().filter(|(uri, _)| is_toast_image_uri(uri)) {
            xml.push_str("<image placement=\"appLogoOverride\"");
            attribute(&mut xml, "src", uri);
            if *crop == AppNotificationImageCrop::Circle {
                xml.push_str(" hint-crop=\"circle\"");
            }
            alternate_text_attribute(&mut xml, self.app_logo_alternate_text.as_deref());
            xml.push_str("/>");
        }
        if let Some(uri) = self.hero_image.as_deref().filter(|uri| is_toast_image_uri(uri)) {
            xml.push_str("<image placement=\"hero\"");
            attribute(&mut xml, "src", uri);
            alternate_text_attribute(&mut xml, self.hero_image_alternate_text.as_deref());
            xml.push_str("/>");
        }
        if let Some((uri, crop)) = self.inline_image.as_ref().filter(|(uri, _)| is_toast_image_uri(uri)) {
            xml.push_str("<image");
            attribute(&mut xml, "src", uri);
            if *crop == AppNotificationImageCrop::Circle {
                xml.push_str(" hint-crop=\"circle\"");
            }
            alternate_text_attribute(&mut xml, self.inline_image_alternate_text.as_deref());
            xml.push_str("/>");
        }
        if let Some(progress) = &self.progress {
            xml.push_str("<progress");
            if let Some(title) = &progress.title {
                attribute(&mut xml, "title", title);
            }
            attribute(&mut xml, "value", &progress.value.to_string());
            if let Some(text) = &progress.value_string_override {
                attribute(&mut xml, "valueStringOverride", text);
            }
            attribute(&mut xml, "status", &progress.status);
            xml.push_str("/>");
        }
        xml.push_str("</binding></visual>");
        if self.has_inputs() || !self.buttons.is_empty() {
            xml.push_str("<actions>");
            for text_box in &self.text_boxes {
                xml.push_str("<input type=\"text\"");
                attribute(&mut xml, "id", &text_box.id);
                if !text_box.placeholder_text.is_empty() {
                    attribute(&mut xml, "placeHolderContent", &text_box.placeholder_text);
                }
                if !text_box.title.is_empty() {
                    attribute(&mut xml, "title", &text_box.title);
                }
                xml.push_str("/>");
            }
            for combo_box in &self.combo_boxes {
                xml.push_str("<input type=\"selection\"");
                attribute(&mut xml, "id", &combo_box.id);
                if let Some(title) = &combo_box.title {
                    attribute(&mut xml, "title", title);
                }
                if let Some(selected) = &combo_box.selected_item {
                    attribute(&mut xml, "defaultInput", selected);
                }
                xml.push('>');
                for (id, content) in &combo_box.items {
                    xml.push_str("<selection");
                    attribute(&mut xml, "id", id);
                    attribute(&mut xml, "content", content);
                    xml.push_str("/>");
                }
                xml.push_str("</input>");
            }
            for button in &self.buttons {
                xml.push_str("<action");
                attribute(&mut xml, "content", &button.content);
                match &button.invoke_uri {
                    Some(uri) => {
                        attribute(&mut xml, "arguments", uri);
                        xml.push_str(" activationType=\"protocol\"");
                    }
                    None => {
                        attribute(&mut xml, "arguments", &button.argument_string());
                        if let Some(activation_type) = button.activation_type.toast_activation_type() {
                            attribute(&mut xml, "activationType", activation_type);
                        }
                    }
                }
                if let Some(input_id) = &button.input_id {
                    attribute(&mut xml, "hint-inputId", input_id);
                }
                if let Some(icon) = button.icon.as_deref().filter(|uri| is_toast_image_uri(uri)) {
                    attribute(&mut xml, "imageUri", icon);
                }
                if let Some(tool_tip) = &button.tool_tip {
                    attribute(&mut xml, "hint-toolTip", tool_tip);
                }
                if let Some(style) = button.button_style.toast_button_style() {
                    attribute(&mut xml, "hint-buttonStyle", style);
                }
                xml.push_str("/>");
            }
            xml.push_str("</actions>");
        }
        if self.mute_audio {
            xml.push_str("<audio silent=\"true\"/>");
        } else if let Some(source) =
            self.audio_event.map(AppNotificationSoundEvent::uri).or(self.audio_uri.as_deref().filter(|uri| is_toast_audio_uri(uri)))
        {
            xml.push_str("<audio");
            attribute(&mut xml, "src", source);
            xml.push_str("/>");
        }
        xml.push_str("</toast>");
        xml
    }
}

/// Builds an [`AppNotification`] (`AppNotificationBuilder`).
#[derive(Clone, Debug, Default)]
pub struct AppNotificationBuilder {
    notification: AppNotification,
}

impl AppNotificationBuilder {
    /// A builder of a notification that shows nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a text (`AddText`): the first is the title, the others the lines of the body.
    pub fn add_text(mut self, text: impl Into<String>) -> Self {
        self.notification.texts.push(text.into());
        self
    }

    /// Sets the text that says where the notification comes from (`SetAttributionText`).
    pub fn set_attribution_text(mut self, text: impl Into<String>) -> Self {
        self.notification.attribution_text = Some(text.into());
        self
    }

    /// Replaces the app's logo with the image at `uri` (`SetAppLogoOverride`).
    pub fn set_app_logo_override(mut self, uri: impl Into<String>, crop: AppNotificationImageCrop) -> Self {
        self.notification.app_logo = Some((uri.into(), crop));
        self.notification.app_logo_alternate_text = None;
        self
    }

    /// Replaces the app's logo with the image at `uri`, described by `alternate_text` for a
    /// screen reader (`SetAppLogoOverride(Uri, AppNotificationImageCrop, String)`).
    pub fn set_app_logo_override_with_alternate_text(
        self,
        uri: impl Into<String>,
        crop: AppNotificationImageCrop,
        alternate_text: impl Into<String>,
    ) -> Self {
        let mut builder = self.set_app_logo_override(uri, crop);
        builder.notification.app_logo_alternate_text = Some(alternate_text.into());
        builder
    }

    /// Shows the image at `uri` above the texts (`SetHeroImage`).
    pub fn set_hero_image(mut self, uri: impl Into<String>) -> Self {
        self.notification.hero_image = Some(uri.into());
        self.notification.hero_image_alternate_text = None;
        self
    }

    /// Shows the image at `uri` above the texts, described by `alternate_text` for a screen
    /// reader (`SetHeroImage(Uri, String)`).
    pub fn set_hero_image_with_alternate_text(self, uri: impl Into<String>, alternate_text: impl Into<String>) -> Self {
        let mut builder = self.set_hero_image(uri);
        builder.notification.hero_image_alternate_text = Some(alternate_text.into());
        builder
    }

    /// Shows the image at `uri` among the texts (`SetInlineImage`).
    pub fn set_inline_image(mut self, uri: impl Into<String>, crop: AppNotificationImageCrop) -> Self {
        self.notification.inline_image = Some((uri.into(), crop));
        self.notification.inline_image_alternate_text = None;
        self
    }

    /// Shows the image at `uri` among the texts, described by `alternate_text` for a screen
    /// reader (`SetInlineImage(Uri, AppNotificationImageCrop, String)`).
    pub fn set_inline_image_with_alternate_text(
        self,
        uri: impl Into<String>,
        crop: AppNotificationImageCrop,
        alternate_text: impl Into<String>,
    ) -> Self {
        let mut builder = self.set_inline_image(uri, crop);
        builder.notification.inline_image_alternate_text = Some(alternate_text.into());
        builder
    }

    /// Shows `time` in place of the time the notification is shown (`SetTimeStamp`).
    pub fn set_time_stamp(mut self, time: DateTime) -> Self {
        self.notification.time_stamp = Some(time);
        self
    }

    /// Sets the sound the notification plays (`SetAudioEvent`).
    pub fn set_audio_event(mut self, event: AppNotificationSoundEvent) -> Self {
        self.notification.audio_event = Some(event);
        self.notification.audio_uri = None;
        self.notification.mute_audio = false;
        self
    }

    /// Plays the sound at `uri` in place of the platform's (`SetAudioUri`): on iOS and macOS a
    /// sound file of the application's bundle, or another one (`file:`, at most 30 seconds), on
    /// Linux a file, on Windows a sound of the system or of the application's package
    /// (`ms-winsoundevent:`, `ms-appx:`, `ms-appdata:`). On Android the sound belongs to the
    /// [channel](super::AppNotificationChannel::set_sound), and a browser plays the system's:
    /// both ignore this.
    pub fn set_audio_uri(mut self, uri: impl Into<String>) -> Self {
        self.notification.audio_uri = Some(uri.into());
        self.notification.audio_event = None;
        self.notification.mute_audio = false;
        self
    }

    /// Plays no sound (`MuteAudio`).
    pub fn mute_audio(mut self) -> Self {
        self.notification.mute_audio = true;
        self
    }

    /// Sets how the platform treats the notification (`SetScenario`).
    pub fn set_scenario(mut self, scenario: AppNotificationScenario) -> Self {
        self.notification.scenario = scenario;
        self
    }

    /// Adds an argument the application is given when the notification is clicked
    /// (`AddArgument`).
    pub fn add_argument(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.notification.arguments.push((key.into(), value.into()));
        self
    }

    /// Adds the arguments of an arguments string (see
    /// [`AppNotificationButton::add_encoded_arguments`]).
    pub fn add_encoded_arguments(mut self, arguments: &str) -> Self {
        self.notification.arguments.extend(parse_arguments(arguments));
        self
    }

    /// Shows the notification under `header`, with the other notifications of the header
    /// (`AddHeader` of the Windows Community Toolkit).
    pub fn add_header(mut self, header: AppNotificationHeader) -> Self {
        self.notification.header = Some(header);
        self
    }

    /// Posts the notification to the channel `id` the application made with
    /// [`AppNotificationManager::create_channel`](super::AppNotificationManager::create_channel)
    /// (`SetChannelId` of Android); the other platforms have no channels and ignore it.
    pub fn set_channel_id(mut self, id: impl Into<String>) -> Self {
        self.notification.channel_id = Some(id.into());
        self
    }

    /// Shows the notification as one of a conversation, where the platform has a way of its own
    /// for messages (see [`AppNotificationConversation`]).
    pub fn set_conversation(mut self, conversation: AppNotificationConversation) -> Self {
        self.notification.conversation = Some(conversation);
        self
    }

    /// Adds a button (`AddButton`).
    pub fn add_button(mut self, button: AppNotificationButton) -> Self {
        self.notification.buttons.push(button);
        self
    }

    /// Adds a text box (`AddTextBox`).
    pub fn add_text_box(
        mut self,
        id: impl Into<String>,
        placeholder_text: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        self.notification.text_boxes.push(AppNotificationTextBox::new(id, placeholder_text, title));
        self
    }

    /// Adds a combo box (`AddComboBox`).
    pub fn add_combo_box(mut self, combo_box: AppNotificationComboBox) -> Self {
        self.notification.combo_boxes.push(combo_box);
        self
    }

    /// Adds the progress bar (`AddProgressBar`); a notification has one.
    pub fn add_progress_bar(mut self, progress_bar: AppNotificationProgressBar) -> Self {
        self.notification.progress = Some(progress_bar);
        self
    }

    /// Sets the tag of the notification (`SetTag`).
    pub fn set_tag(mut self, tag: impl Into<String>) -> Self {
        self.notification.tag = tag.into();
        self
    }

    /// Sets the group of the notification (`SetGroup`).
    pub fn set_group(mut self, group: impl Into<String>) -> Self {
        self.notification.group = group.into();
        self
    }

    /// The notification (`BuildNotification`).
    pub fn build_notification(self) -> AppNotification {
        self.notification
    }
}

/// `key=value` pairs separated by `;`, escaped.
fn argument_string(arguments: &[(String, String)]) -> String {
    let mut text = String::new();
    for (index, (key, value)) in arguments.iter().enumerate() {
        if index > 0 {
            text.push(';');
        }
        escape_argument(&mut text, key);
        if !value.is_empty() {
            text.push('=');
            escape_argument(&mut text, value);
        }
    }
    text
}

fn escape_argument(text: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            '%' => text.push_str("%25"),
            ';' => text.push_str("%3B"),
            '=' => text.push_str("%3D"),
            c => text.push(c),
        }
    }
}

/// The arguments of an arguments string, unescaped (the inverse of the strings above).
pub(super) fn parse_arguments(text: &str) -> Vec<(String, String)> {
    text.split(';')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) => (unescape_argument(key), unescape_argument(value)),
            None => (unescape_argument(pair), String::new()),
        })
        .collect()
}

fn unescape_argument(value: &str) -> String {
    value.replace("%3B", ";").replace("%3D", "=").replace("%25", "%")
}

fn is_toast_image_uri(uri: &str) -> bool {
    has_scheme(uri, &["file", "http", "https", "ms-appx", "ms-appdata"])
}

fn is_toast_audio_uri(uri: &str) -> bool {
    has_scheme(uri, &["ms-winsoundevent", "ms-appx", "ms-appdata"])
}

fn has_scheme(uri: &str, schemes: &[&str]) -> bool {
    let scheme = uri.split_once(':').map_or("", |(scheme, _)| scheme);
    schemes.iter().any(|known| scheme.eq_ignore_ascii_case(known))
}

/// The time in UTC as ISO 8601 (`2026-11-27T10:30:00Z`).
fn iso_8601_utc(time: DateTime) -> String {
    let utc = time.to_universal_time();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        utc.year(),
        utc.month(),
        utc.day(),
        utc.hour(),
        utc.minute(),
        utc.second()
    )
}

/// The `alt` attribute of an image that has an alternate text.
fn alternate_text_attribute(xml: &mut String, alternate_text: Option<&str>) {
    if let Some(text) = alternate_text {
        attribute(xml, "alt", text);
    }
}

fn attribute(xml: &mut String, name: &str, value: &str) {
    let _ = write!(xml, " {name}=\"");
    escape_xml(xml, value);
    xml.push('"');
}

fn element_text(xml: &mut String, name: &str, attributes: &str, text: &str) {
    let _ = write!(xml, "<{name}{attributes}>");
    escape_xml(xml, text);
    let _ = write!(xml, "</{name}>");
}

fn escape_xml(xml: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => xml.push_str("&amp;"),
            '<' => xml.push_str("&lt;"),
            '>' => xml.push_str("&gt;"),
            '"' => xml.push_str("&quot;"),
            '\'' => xml.push_str("&apos;"),
            // The control characters XML 1.0 does not allow are left out: Windows shows no
            // notification whose XML does not load.
            c if c < ' ' && !matches!(c, '\t' | '\n' | '\r') => {}
            c => xml.push(c),
        }
    }
}
