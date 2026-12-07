//! `AppNotification` and the parts of its content (Windows App SDK
//! `Microsoft.Windows.AppNotifications` and `Microsoft.Windows.AppNotifications.Builder`).

use ferroui_base::ferro_markup_enum;
use ferroui_base::utilities::Uri;
use std::cell::Cell;
use std::collections::HashMap;
use std::time::SystemTime;

/// The priority of a notification.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppNotificationPriority {
    #[default]
    Default,
    /// Shown above the notifications of the default priority, and as a banner where the platform
    /// shows banners for important notifications only.
    High,
}

/// What a notification is for; the platform may show it differently and keep it on screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AppNotificationScenario {
    #[default]
    Default = 0,
    /// Stays on screen until the user dismisses it.
    Reminder = 1,
    /// Stays on screen until the user dismisses it, with the alarm sound.
    Alarm = 2,
    /// Stays on screen until the user dismisses it, with the ringtone.
    IncomingCall = 3,
    /// Shown even when the user turned notifications off for focus, where the platform allows it.
    Urgent = 4,
}

ferro_markup_enum!(
    AppNotificationScenario { Default, Reminder, Alarm, IncomingCall, Urgent },
    { namespace: "FerroUI.Controls" }
);

/// How an image of a notification is cropped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppNotificationImageCrop {
    #[default]
    Default,
    Circle,
}

/// An image of a notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppNotificationImage {
    uri: Uri,
    crop: AppNotificationImageCrop,
    alternate_text: Option<String>,
}

impl AppNotificationImage {
    /// The image at `uri`: a `file:` URI or an asset of the application.
    pub fn new(uri: Uri) -> Self {
        Self { uri, crop: AppNotificationImageCrop::Default, alternate_text: None }
    }

    pub fn uri(&self) -> &Uri {
        &self.uri
    }

    pub fn crop(&self) -> AppNotificationImageCrop {
        self.crop
    }

    /// The text read for the image by a screen reader.
    pub fn alternate_text(&self) -> Option<&str> {
        self.alternate_text.as_deref()
    }

    pub fn with_crop(mut self, crop: AppNotificationImageCrop) -> Self {
        self.crop = crop;
        self
    }

    pub fn with_alternate_text(mut self, text: impl Into<String>) -> Self {
        self.alternate_text = Some(text.into());
        self
    }
}

/// The look of a button of a notification.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AppNotificationButtonStyle {
    #[default]
    Default = 0,
    /// An action that confirms (green on Windows).
    Success = 1,
    /// An action that destroys or declines (red on Windows, destructive on iOS).
    Critical = 2,
}

ferro_markup_enum!(AppNotificationButtonStyle { Default, Success, Critical }, { namespace: "FerroUI.Controls" });

/// A button of a notification. Activating it delivers its arguments to
/// `AppNotificationManager::notification_invoked`, or opens its `invoke_uri`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppNotificationButton {
    content: String,
    arguments: Vec<(String, String)>,
    invoke_uri: Option<Uri>,
    icon: Option<Uri>,
    tool_tip: Option<String>,
    button_style: AppNotificationButtonStyle,
    input_id: Option<String>,
}

impl AppNotificationButton {
    /// A button with the text `content`.
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            arguments: Vec::new(),
            invoke_uri: None,
            icon: None,
            tool_tip: None,
            button_style: AppNotificationButtonStyle::Default,
            input_id: None,
        }
    }

    /// Adds the argument `key` with `value` to what the button delivers when activated.
    pub fn add_argument(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.arguments.push((key.into(), value.into()));
        self
    }

    /// Adds the arguments of `argument`, encoded as `argument` gives them (`key=value;key=value`):
    /// the form markup states them in.
    pub fn add_encoded_arguments(mut self, argument: &str) -> Self {
        self.arguments.extend(parse_argument_pairs(argument));
        self
    }

    /// Opens `uri` instead of activating the application.
    pub fn set_invoke_uri(mut self, uri: Uri) -> Self {
        self.invoke_uri = Some(uri);
        self
    }

    pub fn set_icon(mut self, uri: Uri) -> Self {
        self.icon = Some(uri);
        self
    }

    pub fn set_tool_tip(mut self, tool_tip: impl Into<String>) -> Self {
        self.tool_tip = Some(tool_tip.into());
        self
    }

    pub fn set_button_style(mut self, style: AppNotificationButtonStyle) -> Self {
        self.button_style = style;
        self
    }

    /// Places the button beside the text box `id` (a quick reply); activating it delivers the
    /// text of the box in `user_input`.
    pub fn set_input_id(mut self, id: impl Into<String>) -> Self {
        self.input_id = Some(id.into());
        self
    }

    pub fn content(&self) -> &str {
        &self.content
    }

    /// The arguments as pairs, in the order they were added.
    pub fn arguments(&self) -> &[(String, String)] {
        &self.arguments
    }

    /// The arguments encoded as one string (`key=value;key=value`), what the platform keeps with
    /// the notification and gives back when the button is activated.
    pub fn argument(&self) -> String {
        encode_arguments(&self.arguments)
    }

    pub fn invoke_uri(&self) -> Option<&Uri> {
        self.invoke_uri.as_ref()
    }

    pub fn icon(&self) -> Option<&Uri> {
        self.icon.as_ref()
    }

    pub fn tool_tip(&self) -> Option<&str> {
        self.tool_tip.as_deref()
    }

    pub fn button_style(&self) -> AppNotificationButtonStyle {
        self.button_style
    }

    pub fn input_id(&self) -> Option<&str> {
        self.input_id.as_deref()
    }
}

/// A text box of a notification; its text is delivered in `user_input` under its `id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppNotificationTextBox {
    pub id: String,
    pub place_holder_text: Option<String>,
    pub title: Option<String>,
}

/// A notification of the application, built with `AppNotificationBuilder` and shown with
/// `AppNotificationManager::show`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppNotification {
    pub(super) id: Cell<u32>,
    pub(super) text: Vec<String>,
    pub(super) attribution_text: Option<String>,
    pub(super) arguments: Vec<(String, String)>,
    pub(super) time_stamp: Option<SystemTime>,
    pub(super) app_logo_override: Option<AppNotificationImage>,
    pub(super) hero_image: Option<AppNotificationImage>,
    pub(super) inline_image: Option<AppNotificationImage>,
    pub(super) buttons: Vec<AppNotificationButton>,
    pub(super) text_boxes: Vec<AppNotificationTextBox>,
    pub(super) scenario: AppNotificationScenario,
    pub(super) is_audio_muted: bool,
    tag: Option<String>,
    group: Option<String>,
    priority: AppNotificationPriority,
    expiration: Option<SystemTime>,
    expires_on_reboot: bool,
    suppress_display: bool,
}

impl AppNotification {
    pub(super) fn empty() -> Self {
        Self {
            id: Cell::new(0),
            text: Vec::new(),
            attribution_text: None,
            arguments: Vec::new(),
            time_stamp: None,
            app_logo_override: None,
            hero_image: None,
            inline_image: None,
            buttons: Vec::new(),
            text_boxes: Vec::new(),
            scenario: AppNotificationScenario::Default,
            is_audio_muted: false,
            tag: None,
            group: None,
            priority: AppNotificationPriority::Default,
            expiration: None,
            expires_on_reboot: false,
            suppress_display: false,
        }
    }

    /// The identifier `AppNotificationManager::show` assigned; 0 before it is shown.
    pub fn id(&self) -> u32 {
        self.id.get()
    }

    /// The lines of text: the title first, then up to two lines of body.
    pub fn text(&self) -> &[String] {
        &self.text
    }

    /// The line naming where the notification comes from, below the text.
    pub fn attribution_text(&self) -> Option<&str> {
        self.attribution_text.as_deref()
    }

    /// The arguments delivered when the notification itself is activated, as pairs.
    pub fn arguments(&self) -> &[(String, String)] {
        &self.arguments
    }

    /// The arguments encoded as one string (`key=value;key=value`), what the platform keeps with
    /// the notification and gives back when it is activated.
    pub fn argument(&self) -> String {
        encode_arguments(&self.arguments)
    }

    /// The time shown on the notification instead of the time it was shown.
    pub fn time_stamp(&self) -> Option<SystemTime> {
        self.time_stamp
    }

    /// The image shown in place of the icon of the application.
    pub fn app_logo_override(&self) -> Option<&AppNotificationImage> {
        self.app_logo_override.as_ref()
    }

    /// The large image shown across the notification.
    pub fn hero_image(&self) -> Option<&AppNotificationImage> {
        self.hero_image.as_ref()
    }

    /// The image shown below the text.
    pub fn inline_image(&self) -> Option<&AppNotificationImage> {
        self.inline_image.as_ref()
    }

    pub fn buttons(&self) -> &[AppNotificationButton] {
        &self.buttons
    }

    pub fn text_boxes(&self) -> &[AppNotificationTextBox] {
        &self.text_boxes
    }

    pub fn scenario(&self) -> AppNotificationScenario {
        self.scenario
    }

    /// Whether the notification is shown without a sound.
    pub fn is_audio_muted(&self) -> bool {
        self.is_audio_muted
    }

    /// The tag: a notification shown with the tag and group of one that is shown replaces it.
    pub fn tag(&self) -> Option<&str> {
        self.tag.as_deref()
    }

    pub fn set_tag(&mut self, tag: Option<String>) {
        self.tag = tag;
    }

    pub fn group(&self) -> Option<&str> {
        self.group.as_deref()
    }

    pub fn set_group(&mut self, group: Option<String>) {
        self.group = group;
    }

    pub fn priority(&self) -> AppNotificationPriority {
        self.priority
    }

    pub fn set_priority(&mut self, priority: AppNotificationPriority) {
        self.priority = priority;
    }

    /// When the platform removes the notification.
    pub fn expiration(&self) -> Option<SystemTime> {
        self.expiration
    }

    pub fn set_expiration(&mut self, expiration: Option<SystemTime>) {
        self.expiration = expiration;
    }

    /// Whether the platform removes the notification when the device restarts.
    pub fn expires_on_reboot(&self) -> bool {
        self.expires_on_reboot
    }

    pub fn set_expires_on_reboot(&mut self, value: bool) {
        self.expires_on_reboot = value;
    }

    /// Whether the notification goes to the notification center without a banner.
    pub fn suppress_display(&self) -> bool {
        self.suppress_display
    }

    pub fn set_suppress_display(&mut self, value: bool) {
        self.suppress_display = value;
    }
}

/// Encodes arguments as the Windows App SDK does: `key=value` pairs joined by `;`, with `%`, `;`
/// and `=` in keys and values escaped as `%25`, `%3B` and `%3D`.
pub(super) fn encode_arguments(arguments: &[(String, String)]) -> String {
    let mut encoded = String::new();
    for (index, (key, value)) in arguments.iter().enumerate() {
        if index > 0 {
            encoded.push(';');
        }
        escape_into(&mut encoded, key);
        encoded.push('=');
        escape_into(&mut encoded, value);
    }
    encoded
}

fn escape_into(target: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '%' => target.push_str("%25"),
            ';' => target.push_str("%3B"),
            '=' => target.push_str("%3D"),
            c => target.push(c),
        }
    }
}

/// Decodes arguments encoded by `encode_arguments`; a pair without `=` is a key with an empty
/// value, and a later pair with the same key wins.
pub(super) fn parse_arguments(argument: &str) -> HashMap<String, String> {
    parse_argument_pairs(argument).collect()
}

/// The pairs of encoded arguments, in order.
pub(super) fn parse_argument_pairs(argument: &str) -> impl Iterator<Item = (String, String)> + '_ {
    argument.split(';').filter(|pair| !pair.is_empty()).map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (unescape(key), unescape(value))
    })
}

fn unescape(text: &str) -> String {
    let mut unescaped = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('%') {
        unescaped.push_str(&rest[..index]);
        rest = &rest[index..];
        let decoded = match rest.get(..3) {
            Some(escape) if escape.eq_ignore_ascii_case("%25") => Some('%'),
            Some(escape) if escape.eq_ignore_ascii_case("%3B") => Some(';'),
            Some(escape) if escape.eq_ignore_ascii_case("%3D") => Some('='),
            _ => None,
        };
        match decoded {
            Some(c) => {
                unescaped.push(c);
                rest = &rest[3..];
            }
            None => {
                unescaped.push('%');
                rest = &rest[1..];
            }
        }
    }
    unescaped.push_str(rest);
    unescaped
}
