//! `AppNotificationBuilder` (Windows App SDK `Microsoft.Windows.AppNotifications.Builder`).

use super::{
    AppNotification, AppNotificationButton, AppNotificationError, AppNotificationImage, AppNotificationImageCrop,
    AppNotificationScenario, AppNotificationTextBox,
};
use super::app_notification::parse_argument_pairs;
use ferroui_base::utilities::Uri;
use std::time::SystemTime;

/// Builds an `AppNotification`: its text, images, buttons, text boxes and arguments.
///
/// ```
/// use ferroui_controls::app_notifications::{AppNotificationBuilder, AppNotificationButton};
///
/// let notification = AppNotificationBuilder::new()
///     .add_argument("conversation", "9813")
///     .add_text("Andrew sent you a picture")
///     .add_text("Check this out, The Enchantments!")
///     .add_button(AppNotificationButton::new("Open").add_argument("action", "open"))
///     .build_notification()
///     .unwrap();
/// assert_eq!(notification.argument(), "conversation=9813");
/// ```
#[derive(Clone, Debug)]
pub struct AppNotificationBuilder {
    notification: AppNotification,
}

impl Default for AppNotificationBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl AppNotificationBuilder {
    /// The most lines of text a notification has.
    pub const MAX_TEXT_LINES: usize = 3;
    /// The most buttons a notification has.
    pub const MAX_BUTTONS: usize = 5;
    /// The most text boxes a notification has.
    pub const MAX_TEXT_BOXES: usize = 5;

    pub fn new() -> Self {
        Self { notification: AppNotification::empty() }
    }

    /// Adds the argument `key` with `value` to what activating the notification delivers.
    pub fn add_argument(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.notification.arguments.push((key.into(), value.into()));
        self
    }

    /// Adds the arguments of `argument`, encoded as `AppNotification::argument` gives them
    /// (`key=value;key=value`): the form markup states them in.
    pub fn add_encoded_arguments(mut self, argument: &str) -> Self {
        self.notification.arguments.extend(parse_argument_pairs(argument));
        self
    }

    /// Adds a line of text: the first is the title, the next two the body.
    pub fn add_text(mut self, text: impl Into<String>) -> Self {
        self.notification.text.push(text.into());
        self
    }

    /// Sets the line naming where the notification comes from.
    pub fn set_attribution_text(mut self, text: impl Into<String>) -> Self {
        self.notification.attribution_text = Some(text.into());
        self
    }

    /// Sets the time shown on the notification.
    pub fn set_time_stamp(mut self, time_stamp: SystemTime) -> Self {
        self.notification.time_stamp = Some(time_stamp);
        self
    }

    /// Shows the image at `uri` in place of the icon of the application.
    pub fn set_app_logo_override(mut self, uri: Uri, crop: AppNotificationImageCrop) -> Self {
        self.notification.app_logo_override = Some(AppNotificationImage::new(uri).with_crop(crop));
        self
    }

    /// Shows the image at `uri` across the notification.
    pub fn set_hero_image(mut self, uri: Uri) -> Self {
        self.notification.hero_image = Some(AppNotificationImage::new(uri));
        self
    }

    /// Shows the image at `uri` below the text.
    pub fn set_inline_image(mut self, uri: Uri, crop: AppNotificationImageCrop) -> Self {
        self.notification.inline_image = Some(AppNotificationImage::new(uri).with_crop(crop));
        self
    }

    /// Sets an image with its alternate text: as the logo, across the notification or inline,
    /// by `placement`.
    pub fn set_image(mut self, placement: AppNotificationImagePlacement, image: AppNotificationImage) -> Self {
        let slot = match placement {
            AppNotificationImagePlacement::AppLogoOverride => &mut self.notification.app_logo_override,
            AppNotificationImagePlacement::Hero => &mut self.notification.hero_image,
            AppNotificationImagePlacement::Inline => &mut self.notification.inline_image,
        };
        *slot = Some(image);
        self
    }

    pub fn add_button(mut self, button: AppNotificationButton) -> Self {
        self.notification.buttons.push(button);
        self
    }

    /// Adds a text box; its text is delivered in `user_input` under `id`.
    pub fn add_text_box(
        mut self,
        id: impl Into<String>,
        place_holder_text: Option<String>,
        title: Option<String>,
    ) -> Self {
        self.notification.text_boxes.push(AppNotificationTextBox { id: id.into(), place_holder_text, title });
        self
    }

    pub fn set_scenario(mut self, scenario: AppNotificationScenario) -> Self {
        self.notification.scenario = scenario;
        self
    }

    /// Shows the notification without a sound.
    pub fn mute_audio(mut self) -> Self {
        self.notification.is_audio_muted = true;
        self
    }

    pub fn set_tag(mut self, tag: impl Into<String>) -> Self {
        self.notification.set_tag(Some(tag.into()));
        self
    }

    pub fn set_group(mut self, group: impl Into<String>) -> Self {
        self.notification.set_group(Some(group.into()));
        self
    }

    /// The notification; an error when it has more lines of text, buttons or text boxes than a
    /// notification holds.
    pub fn build_notification(self) -> Result<AppNotification, AppNotificationError> {
        let notification = self.notification;
        let limits = [
            ("text lines", notification.text.len(), Self::MAX_TEXT_LINES),
            ("buttons", notification.buttons.len(), Self::MAX_BUTTONS),
            ("text boxes", notification.text_boxes.len(), Self::MAX_TEXT_BOXES),
        ];
        for (what, count, limit) in limits {
            if count > limit {
                return Err(AppNotificationError::TooMany { what, limit });
            }
        }
        Ok(notification)
    }
}

/// Where an image of a notification is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppNotificationImagePlacement {
    /// In place of the icon of the application.
    AppLogoOverride,
    /// Across the notification.
    Hero,
    /// Below the text.
    Inline,
}
