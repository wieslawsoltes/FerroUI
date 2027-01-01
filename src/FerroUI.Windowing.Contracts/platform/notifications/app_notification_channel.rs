//! A channel notifications are posted to (`NotificationChannel` of Android).

/// How much a channel interrupts the user (`NotificationImportance` of Android).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AppNotificationChannelImportance {
    /// In the list of notifications only, below the others.
    Min,
    /// No sound.
    Low,
    /// A sound.
    #[default]
    Default,
    /// A sound and a banner over the application in front.
    High,
}

/// A kind of notifications the user can set apart from the others in the settings of the system
/// (`NotificationChannel` of Android, the only platform with channels). Not in the Windows App SDK.
///
/// An application with one kind of notifications needs none: without a channel, a notification
/// goes to one of the channels [`register`](super::AppNotificationManager::register) makes. An
/// application with more than one kind makes its channels with
/// [`AppNotificationManager::create_channel`](super::AppNotificationManager::create_channel) in
/// every run, before it shows notifications, and names the channel of a notification with
/// [`AppNotificationBuilder::set_channel_id`](super::AppNotificationBuilder::set_channel_id).
///
/// Android takes the importance, the sound, the vibration and the badge from the first time a
/// channel is made and leaves them to the user after that; the name and the description follow the
/// application. A channel with another sound is another channel, with another id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppNotificationChannel {
    id: String,
    name: String,
    description: Option<String>,
    importance: AppNotificationChannelImportance,
    sound: Option<String>,
    vibration: bool,
    shows_badge: bool,
}

impl AppNotificationChannel {
    /// A channel the user finds as `name` in the settings of the system.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        importance: AppNotificationChannelImportance,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: None,
            importance,
            sound: None,
            vibration: false,
            shows_badge: true,
        }
    }

    /// Sets the text the settings of the system show below the name (`Description`).
    pub fn set_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Plays the sound at `uri` in place of the system's (`SetSound`): a `content:` or an
    /// `android.resource:` URI, which the system can read.
    pub fn set_sound(mut self, uri: impl Into<String>) -> Self {
        self.sound = Some(uri.into());
        self
    }

    /// Sets whether the device vibrates (`EnableVibration`).
    pub fn set_vibration(mut self, value: bool) -> Self {
        self.vibration = value;
        self
    }

    /// Sets whether the icon of the application shows a dot for the notifications of the channel
    /// (`SetShowBadge`); it does unless this says otherwise.
    pub fn set_shows_badge(mut self, value: bool) -> Self {
        self.shows_badge = value;
        self
    }

    /// The id notifications name the channel by.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The name of the channel in the settings of the system.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The text the settings of the system show below the name.
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// How much the channel interrupts the user.
    pub fn importance(&self) -> AppNotificationChannelImportance {
        self.importance
    }

    /// The URI of the sound in place of the system's.
    pub fn sound(&self) -> Option<&str> {
        self.sound.as_deref()
    }

    /// Whether the device vibrates.
    pub fn vibration(&self) -> bool {
        self.vibration
    }

    /// Whether the icon of the application shows a dot for the notifications of the channel.
    pub fn shows_badge(&self) -> bool {
        self.shows_badge
    }
}
