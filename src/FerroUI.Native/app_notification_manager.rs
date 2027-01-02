//! The notifications of macOS through the UserNotifications framework (#1276, #1868;
//! docs/porting/native-os-integration.md, section 3.10).
//!
//! Not from upstream. `UNUserNotificationCenter` shows the notifications of
//! `AppNotificationManager` as requests delivered at once (no trigger). The first text is the
//! title, the attribution text the subtitle, and the other texts and the status of the progress
//! bar the body; the group is the thread of the notification, so the notification center groups
//! them. A notification plays the sound of its audio URI, else the default one, unless it is muted
//! or its display is suppressed.
//! The `Alarm`, `IncomingCall` and `Urgent` scenarios and the `High` priority are time sensitive
//! (macOS 12 and later) only when the application has the time-sensitive entitlement
//! (`com.apple.developer.usernotifications.time-sensitive`); without it the system ignores the
//! level. A suppressed display is passive and, while the application is in front, goes to the list
//! without a banner.
//!
//! The hero image and the inline image, when they are files of the local file system (`file:`
//! URIs) of at most 10 MB, are the attachments of the notification, in that order. The framework
//! moves an attached file into its own store, so it is given a copy in the temporary directory of
//! the application, and the file of the application stays; a copy the framework does not take (an
//! image it refuses, a request it does not schedule) is removed. Without such an image the logo
//! override is attached, as the center has no other place for the picture of a sender.
//!
//! A notification of a conversation is a communication notification, with the name and the round
//! picture of the sender, in an application that declares `INSendMessageIntent` among its
//! `NSUserActivityTypes`, as the center asks for (`app_notification_conversation.rs`).
//!
//! The buttons are the actions of a category, one for each set of actions, registered with the
//! center the first time it is used. An action brings the application to the front unless the
//! button activates it in the background, and the `Critical` style is a destructive action. The
//! center is told that a response was handled once the handlers of the activation returned and the
//! deferrals they took are complete: until then the system lets an application run that it
//! started, or woke, for an action in the background. A button sends the text box its input id names as a
//! text input action (the placeholder of the text box, else its title); when no button names a
//! text box, the first button sends the first one. A button with an invoke URI opens the URI
//! (`NSWorkspace`) in place of activating the application, and sends no text box. The arguments of
//! the notification and of its buttons, the ids of the text boxes the buttons send, the invoke URIs
//! and the tag are in the user info of the notification, so a response reports them even after the
//! application was started again.
//!
//! A notification with a tag has a request identifier of its tag and group, so a notification with
//! the same tag and group replaces it; one without a tag has an identifier of its id in the session
//! of the process (the ids start again in every process). The removals by id, and by tag and group,
//! remove the requests of those identifiers; the removals by tag alone and by group look through
//! the notifications the center shows, so they also reach those of an earlier run.
//!
//! One delegate of the center, kept by this module, shows the notifications while the application
//! is in front and turns a response into an activation on the UI thread: the arguments of the
//! notification for a click on it, those of the button for a button, and the text of a text input
//! action under the id of its text box. While the service is registered, the activation raises
//! `AppNotificationManager::raise_notification_invoked`; before the first `register` of the process
//! it is kept for `IAppNotificationManagerImpl::take_launch_activation`, which
//! `AppNotificationManager::register` reads.
//!
//! `register` sets the delegate, asks for alerts, sounds and badges as #1276 does, and records in
//! the user defaults that the application registered. From then on the service sets the delegate
//! when it is created: `use_platform_app_notifications()` creates it in the setup of the
//! application, before the run loop starts and the application finishes launching, and the center
//! hands the response to the notification that launched the application to the delegate it has
//! when the launch ends. An application that never registered reads the flag at start-up and does
//! not open the framework. `unregister_all` clears the flag and the categories.
//!
//! `setting` maps the authorization status the center reported last (not determined; denied:
//! `DisabledForApplication`; authorized, provisional or ephemeral: `Enabled`) and asks for it
//! again; `request_permission` asks and resolves with the answer. `show` does not fail with
//! `AppNotificationError::Disabled`: macOS reports a refusal only asynchronously, to the completion
//! handler of the request after `show` returned, and `setting` and `request_permission` report it.
//! Combo boxes, sound events, a sound file outside of the bundle of an application without a
//! sandbox, the header, the time stamp, the expiration, the expiry on reboot, the icons and tool
//! tips of the buttons and the `Success` style have no counterpart. The classes of the framework are found at run time: the
//! crate does not link it.
//!
//! The center serves an application bundle only (it raises an exception otherwise): `is_supported`
//! is `false` for an executable that is not in an `.app` bundle, also one that embeds an
//! information property list.
//!
//! What is not a call into the system (the text, the identifiers, the actions and categories, the
//! user info and the responses, the activations before `register`, the images, the presentation,
//! the settings and the removals) builds on every system, and its tests run without an application
//! bundle. The iOS platform (`ferroui-ios`) has a service of the same design, which the two
//! platform crates do not share a crate for.

use ferroui_windowing_contracts::platform::notifications::{
    AppNotification, AppNotificationActivatedEventArgs, AppNotificationActivationType, AppNotificationButtonStyle,
    AppNotificationPriority, AppNotificationScenario, AppNotificationSetting, AppNotificationTextBox,
};
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
pub use appkit::MacOSAppNotificationManager;

/// The key of the user defaults that records that the application registered for notifications:
/// from then on the service sets the delegate of the center when it is created.
const REGISTERED_KEY: &str = "org.ferroui.notifications.registered";
/// The prefix of the request identifiers of the service.
const IDENTIFIER_PREFIX: &str = "ferroui.";
/// The key of the arguments of the notification in its user info.
const ARGUMENTS_KEY: &str = "ferroui.arguments";
/// The prefix of the identifier of the action of a button, which is also the key of its arguments;
/// the index of the button follows.
const BUTTON_PREFIX: &str = "ferroui.button.";
/// The prefix of the key of the id of the text box a button sends.
const INPUT_PREFIX: &str = "ferroui.input.";
/// The prefix of the key of the URI a button opens.
const URI_PREFIX: &str = "ferroui.uri.";
/// The key of the tag of the notification.
const TAG_KEY: &str = "ferroui.tag";
/// The key that marks a notification whose display is suppressed.
const SUPPRESS_KEY: &str = "ferroui.suppress";
/// `UNNotificationDefaultActionIdentifier`: the notification itself was clicked.
const DEFAULT_ACTION: &str = "com.apple.UNNotificationDefaultActionIdentifier";

/// `UNNotificationActionOptionDestructive`.
const ACTION_DESTRUCTIVE: usize = 1 << 1;
/// `UNNotificationActionOptionForeground`: the action brings the application to the front.
const ACTION_FOREGROUND: usize = 1 << 2;
/// `UNNotificationInterruptionLevelPassive`.
const LEVEL_PASSIVE: usize = 0;
/// `UNNotificationInterruptionLevelTimeSensitive`.
const LEVEL_TIME_SENSITIVE: usize = 2;

/// `UNNotificationPresentationOptionSound`.
const PRESENT_SOUND: usize = 1 << 1;
/// `UNNotificationPresentationOptionAlert`: the banner before macOS 11.
const PRESENT_ALERT: usize = 1 << 2;
/// `UNNotificationPresentationOptionList` (macOS 11 and later).
const PRESENT_LIST: usize = 1 << 3;
/// `UNNotificationPresentationOptionBanner` (macOS 11 and later).
const PRESENT_BANNER: usize = 1 << 4;

/// The largest image the center attaches (`UNNotificationAttachment`): a larger file is left out
/// without being copied.
const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;

/// The request identifier of a notification: of its tag and group when it has a tag, so that a
/// notification with the same tag and group replaces it, else of its id in the session of the
/// process.
fn request_identifier(session: &str, notification: &AppNotification) -> String {
    if notification.tag().is_empty() {
        id_identifier(session, notification.id())
    } else {
        tag_identifier(notification.tag(), notification.group())
    }
}

/// The identifier of a tag and group. The length of the group comes first, so that no other tag
/// and group have the identifier.
fn tag_identifier(tag: &str, group: &str) -> String {
    format!("{IDENTIFIER_PREFIX}tag.{}.{group}.{tag}", group.len())
}

/// The identifier of the id of a notification in a session.
fn id_identifier(session: &str, id: u32) -> String {
    format!("{IDENTIFIER_PREFIX}id.{session}.{id}")
}

/// The body: the texts after the first and the status of the progress bar, one per line.
fn body(notification: &AppNotification) -> String {
    let mut body = notification.body();
    if let Some(status) = notification.progress_bar().map(|progress| progress.status()).filter(|s| !s.is_empty()) {
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(status);
    }
    body
}

/// The sound a notification plays.
#[derive(Clone, Debug, PartialEq, Eq)]
enum SoundPlan {
    /// The one of the system.
    Default,
    /// A sound of the application's bundle, by the name of its file.
    Named(String),
    /// A file that the center finds only in the sounds of the application's container, with the
    /// name of its copy there.
    Copied { file: PathBuf, name: String },
}

/// The sound of a notification, whose bundle has its files in `resources`; `None` for silence. An
/// audio URI is the name of a file of the bundle, or a `file:` URI.
fn sound_plan(notification: &AppNotification, resources: &Path) -> Option<SoundPlan> {
    if !plays_sound(notification) {
        return None;
    }
    let Some(uri) = notification.audio_uri() else { return Some(SoundPlan::Default) };
    let Ok(url) = url::Url::parse(uri) else {
        // Not a URI with a scheme: a name.
        let is_name = !uri.is_empty() && !uri.contains('/');
        return Some(if is_name { SoundPlan::Named(uri.to_string()) } else { SoundPlan::Default });
    };
    let file = (url.scheme() == "file").then(|| url.to_file_path().ok()).flatten();
    let Some((file, file_name)) = file.and_then(|file| {
        let name = file.file_name()?.to_str()?.to_string();
        Some((file, name))
    }) else {
        return Some(SoundPlan::Default);
    };
    if file.parent() == Some(resources) {
        return Some(SoundPlan::Named(file_name));
    }
    let mut hasher = DefaultHasher::new();
    file.hash(&mut hasher);
    let name = format!("ferroui-{:016x}-{file_name}", hasher.finish());
    Some(SoundPlan::Copied { file, name })
}

/// Copies the sound `file` to `directory` as `name`, unless the copy there is as new.
fn copy_sound(file: &Path, directory: &Path, name: &str) -> std::io::Result<()> {
    let copy = directory.join(name);
    let modified = |path: &Path| std::fs::metadata(path).and_then(|metadata| metadata.modified());
    let source = modified(file)?;
    if modified(&copy).is_ok_and(|copied| copied >= source) {
        return Ok(());
    }
    std::fs::create_dir_all(directory)?;
    std::fs::copy(file, &copy).map(|_| ())
}

/// Whether the notification plays a sound.
fn plays_sound(notification: &AppNotification) -> bool {
    !notification.is_audio_muted() && !notification.suppress_display()
}

/// The interruption level of a notification (macOS 12 and later): passive when its display is
/// suppressed, time sensitive for the urgent scenarios and the high priority, else the default.
fn interruption_level(notification: &AppNotification) -> Option<usize> {
    let urgent = matches!(
        notification.scenario(),
        AppNotificationScenario::Alarm | AppNotificationScenario::IncomingCall | AppNotificationScenario::Urgent
    );
    if notification.suppress_display() {
        Some(LEVEL_PASSIVE)
    } else if urgent || notification.priority() == AppNotificationPriority::High {
        Some(LEVEL_TIME_SENSITIVE)
    } else {
        None
    }
}

/// How a notification is shown while the application is in front: as when it is not, or, when its
/// display is suppressed, in the list only. Before macOS 11 (`lists` is `false`) the center has no
/// list and banner options: the alert, and no presentation for a suppressed display.
fn presentation_options(suppressed: bool, lists: bool) -> usize {
    match (suppressed, lists) {
        (false, true) => PRESENT_SOUND | PRESENT_LIST | PRESENT_BANNER,
        (true, true) => PRESENT_LIST,
        (false, false) => PRESENT_SOUND | PRESENT_ALERT,
        (true, false) => 0,
    }
}

/// The text box the button at `index` sends: the one its input id names, or, when no button names
/// a text box, the first one for the first button. A button with an invoke URI sends none.
fn sent_text_box(notification: &AppNotification, index: usize) -> Option<&AppNotificationTextBox> {
    let button = notification.buttons().get(index)?;
    if button.invoke_uri().is_some_and(|uri| !uri.is_empty()) {
        return None;
    }
    let named = |id: &str| notification.text_boxes().iter().find(|text_box| text_box.id() == id);
    match button.input_id() {
        Some(id) => named(id),
        None if index == 0 => {
            let names_one =
                notification.buttons().iter().filter_map(|button| button.input_id()).any(|id| named(id).is_some());
            if names_one {
                None
            } else {
                notification.text_boxes().first()
            }
        }
        None => None,
    }
}

/// An action of the category of a notification.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ActionPlan {
    identifier: String,
    title: String,
    /// `UNNotificationActionOptions`: foreground unless the button activates in the background, and
    /// destructive for a critical button.
    options: usize,
    /// The text input of the action: the title of its send button and its placeholder.
    text_input: Option<(String, String)>,
}

/// The actions of the buttons of a notification.
fn action_plans(notification: &AppNotification) -> Vec<ActionPlan> {
    notification
        .buttons()
        .iter()
        .enumerate()
        .map(|(index, button)| {
            // A URI is opened from the front only.
            let background = button.activation_type() == AppNotificationActivationType::Background
                && button.invoke_uri().is_none_or(str::is_empty);
            let mut options = if background { 0 } else { ACTION_FOREGROUND };
            if button.button_style() == AppNotificationButtonStyle::Critical {
                options |= ACTION_DESTRUCTIVE;
            }
            let text_input = sent_text_box(notification, index).map(|text_box| {
                let placeholder =
                    if text_box.placeholder_text().is_empty() { text_box.title() } else { text_box.placeholder_text() };
                (button.content().to_string(), placeholder.to_string())
            });
            ActionPlan {
                identifier: format!("{BUTTON_PREFIX}{index}"),
                title: button.content().to_string(),
                options,
                text_input,
            }
        })
        .collect()
}

/// The identifier of the category of a set of actions: the same actions have the same category.
/// No category for a notification without buttons.
fn category_identifier(actions: &[ActionPlan]) -> Option<String> {
    if actions.is_empty() {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    actions.hash(&mut hasher);
    Some(format!("{IDENTIFIER_PREFIX}category.{:016x}", hasher.finish()))
}

/// The user info of a notification: its arguments; the arguments, the id of the text box it sends
/// and the invoke URI of each button; its tag; and whether its display is suppressed.
fn user_info(notification: &AppNotification) -> Vec<(String, String)> {
    let mut entries = vec![(ARGUMENTS_KEY.to_string(), notification.argument_string())];
    for (index, button) in notification.buttons().iter().enumerate() {
        entries.push((format!("{BUTTON_PREFIX}{index}"), button.argument_string()));
        if let Some(text_box) = sent_text_box(notification, index) {
            entries.push((format!("{INPUT_PREFIX}{index}"), text_box.id().to_string()));
        }
        if let Some(uri) = button.invoke_uri().filter(|uri| !uri.is_empty()) {
            entries.push((format!("{URI_PREFIX}{index}"), uri.to_string()));
        }
    }
    if !notification.tag().is_empty() {
        entries.push((TAG_KEY.to_string(), notification.tag().to_string()));
    }
    if notification.suppress_display() {
        entries.push((SUPPRESS_KEY.to_string(), "true".to_string()));
    }
    entries
}

/// The files of the hero image and the inline image of a notification, in that order: those of
/// `file:` URIs, as the center attaches files of the local file system only. Without one, that of
/// the logo override, unless the notification shows the picture of its sender.
fn image_files(notification: &AppNotification, shows_sender: bool) -> Vec<PathBuf> {
    let images = [notification.hero_image(), notification.inline_image().map(|(uri, _)| uri)];
    let files: Vec<PathBuf> = images.into_iter().flatten().filter_map(file_of_uri).collect();
    if files.is_empty() && !shows_sender {
        return notification.app_logo_override().and_then(|(uri, _)| file_of_uri(uri)).into_iter().collect();
    }
    files
}

/// The path of a `file:` URI.
pub(crate) fn file_of_uri(uri: &str) -> Option<PathBuf> {
    url::Url::parse(uri).ok().filter(|url| url.scheme() == "file")?.to_file_path().ok()
}

/// The path of the copy of `file` that the center is given: a name of its own (`unique`) in
/// `directory`, with the extension of the file, by which the center knows the type of the image.
fn attachment_copy(directory: &Path, unique: &str, file: &Path) -> PathBuf {
    let mut name = format!("ferroui-notification-{unique}");
    if let Some(extension) = file.extension().and_then(|extension| extension.to_str()) {
        name.push('.');
        name.push_str(extension);
    }
    directory.join(name)
}

/// What the response to a notification does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Response {
    /// The application is activated with the arguments of what was clicked.
    Activation(AppNotificationActivatedEventArgs),
    /// A button opens its URI.
    OpenUri(String),
}

/// The response to the action `action` of a notification whose user info has `value` for a key,
/// with the text entered in a text input action. `None` for a notification of another source and
/// for an action that is not an activation (the notification was dismissed).
fn response(action: &str, value: impl Fn(&str) -> Option<String>, user_text: Option<String>) -> Option<Response> {
    if action == DEFAULT_ACTION {
        return value(ARGUMENTS_KEY)
            .map(|argument| Response::Activation(AppNotificationActivatedEventArgs::new(argument, BTreeMap::new())));
    }
    let index = action.strip_prefix(BUTTON_PREFIX)?;
    let argument = value(action)?;
    if let Some(uri) = value(&format!("{URI_PREFIX}{index}")) {
        return Some(Response::OpenUri(uri));
    }
    let mut user_input = BTreeMap::new();
    if let (Some(text), Some(input)) = (user_text, value(&format!("{INPUT_PREFIX}{index}"))) {
        user_input.insert(input, text);
    }
    Some(Response::Activation(AppNotificationActivatedEventArgs::new(argument, user_input)))
}

/// What becomes of the activations of the notifications on the UI thread: they are raised while the
/// service is registered; the one before the first `register` of the process, the activation that
/// launched the application, is kept until `register` takes it; any other is dropped.
#[derive(Debug, Default)]
struct Activations {
    /// From `register` to `unregister`.
    registered: bool,
    /// Whether the service registered in this process.
    was_registered: bool,
    launch: Option<AppNotificationActivatedEventArgs>,
}

impl Activations {
    /// The activation to raise: `args` while the service is registered, else nothing, and `args` is
    /// kept when the service has not registered yet.
    fn deliver(&mut self, args: AppNotificationActivatedEventArgs) -> Option<AppNotificationActivatedEventArgs> {
        if self.registered {
            return Some(args);
        }
        if !self.was_registered {
            self.launch = Some(args);
        }
        None
    }

    fn register(&mut self) {
        self.registered = true;
        self.was_registered = true;
    }

    fn unregister(&mut self) {
        self.registered = false;
        self.launch = None;
    }

    /// The activation that launched the application, once.
    fn take_launch(&mut self) -> Option<AppNotificationActivatedEventArgs> {
        self.launch.take()
    }
}

/// The setting of an authorization status of the center (`UNAuthorizationStatus`); a status the
/// center has not reported yet is not determined.
fn setting_of_status(status: isize) -> AppNotificationSetting {
    match status {
        1 => AppNotificationSetting::DisabledForApplication,
        // Authorized, provisional, ephemeral.
        2..=4 => AppNotificationSetting::Enabled,
        _ => AppNotificationSetting::NotDetermined,
    }
}

/// Whether the main bundle of the process, with or without a bundle identifier and at
/// `bundle_path`, is an application bundle, which the center serves. An executable outside a
/// bundle can have an identifier too, from an embedded information property list.
fn in_application_bundle(has_identifier: bool, bundle_path: &str) -> bool {
    has_identifier && bundle_path.ends_with(".app")
}

/// Which shown notifications a removal removes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Removal<'a> {
    Id(u32),
    Tag { tag: &'a str, group: Option<&'a str> },
    Group(&'a str),
}

/// How the notifications of a removal are found.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RemovalPlan {
    /// By the identifiers of their requests.
    Identifiers(Vec<String>),
    /// By the notifications the center shows: those of the service with the tag, or in the thread
    /// of the group.
    Matching { tag: Option<String>, thread: Option<String> },
}

/// The removal of notifications in the session of the process.
fn removal_plan(session: &str, removal: Removal<'_>) -> RemovalPlan {
    match removal {
        Removal::Id(id) => RemovalPlan::Identifiers(vec![id_identifier(session, id)]),
        Removal::Tag { tag, group: Some(group) } => RemovalPlan::Identifiers(vec![tag_identifier(tag, group)]),
        Removal::Tag { tag, group: None } => RemovalPlan::Matching { tag: Some(tag.to_string()), thread: None },
        Removal::Group(group) => RemovalPlan::Matching { tag: None, thread: Some(group.to_string()) },
    }
}

impl RemovalPlan {
    /// Whether the shown notification with this request identifier, thread and tag is removed.
    fn matches(&self, identifier: &str, thread: &str, tag: &str) -> bool {
        match self {
            Self::Identifiers(identifiers) => identifiers.iter().any(|candidate| candidate == identifier),
            Self::Matching { tag: wanted, thread: group } => {
                identifier.starts_with(IDENTIFIER_PREFIX)
                    && wanted.as_deref().is_none_or(|wanted| wanted == tag)
                    && group.as_deref().is_none_or(|group| group == thread)
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod appkit {
    use super::*;
    use crate::app_notification_conversation::{communication_content, conversation_plan, declares_messages};
    use block2::RcBlock;
    use ferroui_windowing_contracts::platform::notifications::{
        AppNotificationError, AppNotificationManager, IAppNotificationManagerImpl,
    };
    use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
    use objc2::encode::{Encode, Encoding};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
    use objc2::{define_class, msg_send, sel, AnyThread};
    use objc2_foundation::{
        NSArray, NSBundle, NSDictionary, NSError, NSObjectProtocol, NSSet, NSString,
    };
    use std::cell::RefCell;
    use std::future::Future;
    use std::pin::Pin;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::task::{Context, Poll, Waker};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct OsVersion {
        major: isize,
        minor: isize,
        patch: isize,
    }

    // SAFETY: matches Apple's `NSOperatingSystemVersion` (`struct { NSInteger majorVersion, minorVersion, patchVersion; }`).
    unsafe impl Encode for OsVersion {
        const ENCODING: Encoding = Encoding::Struct("?", &[isize::ENCODING, isize::ENCODING, isize::ENCODING]);
    }

    struct PermissionState {
        result: Option<bool>,
        waker: Option<Waker>,
    }

    struct PermissionFuture(Arc<Mutex<PermissionState>>);

    impl Future for PermissionFuture {
        type Output = bool;

        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<bool> {
            let Ok(mut state) = self.0.lock() else {
                return Poll::Ready(false);
            };
            if let Some(granted) = state.result {
                Poll::Ready(granted)
            } else {
                state.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }

    fn next_unique_id() -> String {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        format!("{}-{}", std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }

    fn standard_user_defaults() -> Retained<AnyObject> {
        // SAFETY: `NSUserDefaults.standardUserDefaults` is always present in Foundation.
        unsafe { msg_send![class(c"NSUserDefaults"), standardUserDefaults] }
    }

    extern "C" {
        fn dlopen(path: *const std::ffi::c_char, mode: std::ffi::c_int) -> *mut std::ffi::c_void;
    }

    /// `RTLD_LAZY | RTLD_GLOBAL`.
    const RTLD_LAZY_GLOBAL: std::ffi::c_int = 0x1 | 0x8;

    /// Loads the UserNotifications framework the first time it is needed: the crate does not link
    /// it, so that an application that shows no notification does not load it at start-up.
    fn framework_loaded() -> bool {
        static LOADED: OnceLock<bool> = OnceLock::new();
        *LOADED.get_or_init(|| {
            let path = c"/System/Library/Frameworks/UserNotifications.framework/UserNotifications";
            // SAFETY: a terminated path; the handle is kept for the life of the process.
            let handle = unsafe { dlopen(path.as_ptr(), RTLD_LAZY_GLOBAL) };
            !handle.is_null() && AnyClass::get(c"UNUserNotificationCenter").is_some()
        })
    }

    /// A class of the framework, which `framework_loaded` loaded.
    fn class(name: &std::ffi::CStr) -> &'static AnyClass {
        AnyClass::get(name).unwrap_or_else(|| panic!("the class {name:?} of the UserNotifications framework"))
    }

    /// `UNAuthorizationOptionBadge | UNAuthorizationOptionSound | UNAuthorizationOptionAlert`.
    const AUTHORIZATION_OPTIONS: usize = (1 << 0) | (1 << 1) | (1 << 2);
    /// `UNAuthorizationStatusDenied`.
    const STATUS_DENIED: isize = 1;
    /// `UNAuthorizationStatusAuthorized`.
    const STATUS_AUTHORIZED: isize = 2;

    /// The authorization status the center reported last (`UNAuthorizationStatus`), which its
    /// completion handlers set from their threads; -1 before it answered.
    static STATUS: AtomicIsize = AtomicIsize::new(-1);

    /// What the delegate of the center and the service share, on the UI thread.
    #[derive(Default)]
    struct State {
        /// The delegate of the center: set when the service is created or by `register`, removed
        /// by `unregister`.
        delegate: Option<Retained<NotificationDelegate>>,
        activations: Activations,
    }

    ferroui_platform_core::ferro_thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }

    define_class!(
        // SAFETY: `NSObject` has no requirements on a subclass that only adds the methods of the
        // delegate protocol of the notification center, and the class does not implement `Drop`.
        #[unsafe(super(NSObject))]
        #[name = "FerroUIAppNotificationDelegate"]
        struct NotificationDelegate;

        unsafe impl NSObjectProtocol for NotificationDelegate {}

        impl NotificationDelegate {
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &AnyObject,
                notification: &AnyObject,
                handler: &block2::Block<dyn Fn(usize)>,
            ) {
                let suppressed = string_value(&user_info_of(notification), SUPPRESS_KEY).is_some();
                handler.call((presentation_options(suppressed, lists()),));
            }

            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(&self, _center: &AnyObject, response: &AnyObject, handler: &block2::Block<dyn Fn()>) {
                let completion = ResponseCompletion(handler.copy());
                if let Some(response) = response_of(response) {
                    // The center may call its delegate on another thread: the response is handled
                    // on the UI thread.
                    Dispatcher::ui_thread().post(move || deliver(response, completion), DispatcherPriority::DEFAULT);
                }
            }
        }
    );

    /// The completion handler of a response, called when it is dropped: when the activation was
    /// handled, or when there is none.
    struct ResponseCompletion(RcBlock<dyn Fn()>);

    // SAFETY: the completion handler of the center may be called from any thread, and the value is
    // moved to the UI thread, not shared.
    unsafe impl Send for ResponseCompletion {}

    impl Drop for ResponseCompletion {
        fn drop(&mut self) {
            self.0.call(());
        }
    }

    impl NotificationDelegate {
        fn new() -> Retained<Self> {
            let this = Self::alloc().set_ivars(());
            // SAFETY: `init` of `NSObject` on the object that was just allocated.
            unsafe { msg_send![super(this), init] }
        }
    }

    /// Whether the center has the list and banner presentation options (macOS 11 and later).
    fn lists() -> bool {
        static LISTS: OnceLock<bool> = OnceLock::new();
        *LISTS.get_or_init(|| {
            let version = OsVersion { major: 11, minor: 0, patch: 0 };
            // SAFETY: `NSProcessInfo.processInfo` and `isOperatingSystemAtLeastVersion:` take `NSOperatingSystemVersion`.
            unsafe {
                let info: Retained<AnyObject> = msg_send![class(c"NSProcessInfo"), processInfo];
                msg_send![&info, isOperatingSystemAtLeastVersion: version]
            }
        })
    }

    /// The user info of a notification of the center (`UNNotification`).
    fn user_info_of(notification: &AnyObject) -> Retained<NSDictionary<AnyObject, AnyObject>> {
        // SAFETY: `notification` is a `UNNotification`: its request, content and user info are
        // objects.
        unsafe {
            let request: Retained<AnyObject> = msg_send![notification, request];
            let content: Retained<AnyObject> = msg_send![&request, content];
            msg_send![&content, userInfo]
        }
    }

    /// The string of `key` in a user info.
    fn string_value(user_info: &NSDictionary<AnyObject, AnyObject>, key: &str) -> Option<String> {
        let key = NSString::from_str(key);
        // SAFETY: `objectForKey:` of a dictionary, with a string key.
        let value: Option<Retained<AnyObject>> = unsafe { msg_send![user_info, objectForKey: &*key] };
        value?.downcast::<NSString>().ok().map(|value| value.to_string())
    }

    /// What a response of the center (`UNNotificationResponse`) does.
    fn response_of(object: &AnyObject) -> Option<Response> {
        // SAFETY: `object` is a `UNNotificationResponse`: its action identifier is a string and its
        // notification a `UNNotification`; `userText` is asked for only of a response that has it
        // (`UNTextInputNotificationResponse`).
        let (action, notification, user_text) = unsafe {
            let action: Retained<NSString> = msg_send![object, actionIdentifier];
            let notification: Retained<AnyObject> = msg_send![object, notification];
            let has_text: bool = msg_send![object, respondsToSelector: sel!(userText)];
            let user_text = if has_text {
                let text: Option<Retained<NSString>> = msg_send![object, userText];
                text.map(|text| text.to_string())
            } else {
                None
            };
            (action.to_string(), notification, user_text)
        };
        let user_info = user_info_of(&notification);
        response(&action, |key| string_value(&user_info, key), user_text)
    }

    /// Carries out a response on the UI thread: an activation is raised while the service is
    /// registered and kept before its first `register`; a URI is opened. `completion` is dropped
    /// once the response was handled.
    fn deliver(response: Response, completion: ResponseCompletion) {
        match response {
            Response::OpenUri(uri) => open_uri(&uri),
            Response::Activation(args) => {
                let args = args.with_completion(move || drop(completion));
                let raised = STATE.with(|state| state.borrow_mut().activations.deliver(args));
                if let Some(args) = raised {
                    AppNotificationManager::raise_notification_invoked(&args);
                }
            }
        }
    }

    /// Opens the invoke URI of a button with the application the system has for it.
    fn open_uri(uri: &str) {
        let Some(ns_url) = AnyClass::get(c"NSURL") else { return };
        let uri = NSString::from_str(uri);
        // SAFETY: `NSURL.URLWithString:` returns an optional `NSURL`.
        let Some(url): Option<Retained<AnyObject>> = (unsafe { msg_send![ns_url, URLWithString: &*uri] }) else {
            return;
        };
        let Some(workspace) = AnyClass::get(c"NSWorkspace") else { return };
        // SAFETY: `sharedWorkspace` of `NSWorkspace` (AppKit, which the platform links) and its
        // `openURL:`, with a URL.
        unsafe {
            let workspace: Retained<AnyObject> = msg_send![workspace, sharedWorkspace];
            let _: bool = msg_send![&workspace, openURL: &*url];
        }
    }

    /// Whether the process is an application bundle; its main bundle does not change.
    fn bundled() -> bool {
        static BUNDLED: OnceLock<bool> = OnceLock::new();
        *BUNDLED.get_or_init(|| {
            let bundle = NSBundle::mainBundle();
            in_application_bundle(bundle.bundleIdentifier().is_some(), &bundle.bundlePath().to_string())
        })
    }

    /// Whether the center can serve the application: it serves application bundles only (it
    /// raises an exception otherwise), and the framework is loaded.
    fn supported() -> bool {
        bundled() && framework_loaded()
    }

    fn center() -> Retained<AnyObject> {
        // SAFETY: the class is in the framework `supported` loaded, which also checked that the
        // application has the bundle the center needs.
        unsafe { msg_send![class(c"UNUserNotificationCenter"), currentNotificationCenter] }
    }

    /// Makes the delegate of the module the delegate of the center, and asks for the authorization
    /// status.
    fn set_delegate() {
        let center = center();
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            let delegate = state.delegate.get_or_insert_with(NotificationDelegate::new);
            // SAFETY: the center keeps its delegate weakly; the module keeps it.
            unsafe {
                let _: () = msg_send![&center, setDelegate: &**delegate];
            }
        });
        refresh_status();
    }

    /// Sets the delegate of the center when the service is created and the application registered
    /// in an earlier run: `use_platform_app_notifications()` creates the service before the run
    /// loop starts, and the center hands the response to the notification that launched the
    /// application to the delegate it has when the launch ends. An application that never
    /// registered reads the flag only.
    fn set_delegate_at_launch() {
        let unset = STATE.with(|state| state.borrow().delegate.is_none());
        let registered = || {
            let key = NSString::from_str(REGISTERED_KEY);
            // SAFETY: `boolForKey:` takes an `NSString`.
            unsafe { msg_send![&standard_user_defaults(), boolForKey: &*key] }
        };
        if unset && registered() && supported() {
            set_delegate();
        }
    }

    /// Asks the center for its authorization status, which is kept when it answers.
    fn refresh_status() {
        let handler = RcBlock::new(|settings: *mut AnyObject| {
            // SAFETY: the settings of the center, valid for the call.
            if let Some(settings) = unsafe { settings.as_ref() } {
                // SAFETY: `authorizationStatus` of `UNNotificationSettings`.
                let status: isize = unsafe { msg_send![settings, authorizationStatus] };
                STATUS.store(status, Ordering::Relaxed);
            }
        });
        // SAFETY: the method takes a handler of the settings; the center copies the block.
        unsafe {
            let _: () = msg_send![&center(), getNotificationSettingsWithCompletionHandler: &*handler];
        }
    }

    /// Keeps the answer of the user to a request for authorization, and asks for the status the
    /// center has then.
    fn authorization_answered(granted: bool) {
        STATUS.store(if granted { STATUS_AUTHORIZED } else { STATUS_DENIED }, Ordering::Relaxed);
        refresh_status();
    }

    /// The action of the category of a button.
    fn action_of(plan: &ActionPlan) -> Retained<AnyObject> {
        let identifier = NSString::from_str(&plan.identifier);
        let title = NSString::from_str(&plan.title);
        // SAFETY: the classes are in the framework; their constructors take the identifier, the
        // title, the options and the texts of the input.
        unsafe {
            match &plan.text_input {
                Some((button, placeholder)) => msg_send![
                    class(c"UNTextInputNotificationAction"),
                    actionWithIdentifier: &*identifier,
                    title: &*title,
                    options: plan.options,
                    textInputButtonTitle: &*NSString::from_str(button),
                    textInputPlaceholder: &*NSString::from_str(placeholder)
                ],
                None => msg_send![
                    class(c"UNNotificationAction"),
                    actionWithIdentifier: &*identifier,
                    title: &*title,
                    options: plan.options
                ],
            }
        }
    }

    /// The attachments of the images `files` and the copies of their files, which the center moves
    /// into its store. An image the center does not take is left out, and its copy is removed.
    fn attachments(files: Vec<PathBuf>) -> (Vec<Retained<AnyObject>>, Vec<PathBuf>) {
        let mut attachments = Vec::new();
        let mut copies = Vec::new();
        for file in files {
            let attachable =
                std::fs::metadata(&file).is_ok_and(|metadata| metadata.is_file() && metadata.len() <= MAX_IMAGE_BYTES);
            if !attachable {
                continue;
            }
            let unique = next_unique_id();
            let copy = attachment_copy(&std::env::temp_dir(), &unique, &file);
            if std::fs::copy(&file, &copy).is_err() {
                let _ = std::fs::remove_file(&copy);
                continue;
            }
            let path = NSString::from_str(&copy.to_string_lossy());
            // SAFETY: `NSURL.fileURLWithPath:` returns an `NSURL`.
            let url: Retained<AnyObject> = unsafe { msg_send![class(c"NSURL"), fileURLWithPath: &*path] };
            // An empty identifier: the center gives the attachment one.
            let identifier = NSString::from_str("");
            // SAFETY: the class is in the framework; its constructor takes the identifier, the URL
            // of a file, no options and the error the macro reads.
            let attachment: Result<Retained<AnyObject>, Retained<NSError>> = unsafe {
                msg_send![
                    class(c"UNNotificationAttachment"),
                    attachmentWithIdentifier: &*identifier,
                    URL: &*url,
                    options: Option::<&AnyObject>::None,
                    error: _
                ]
            };
            match attachment {
                Ok(attachment) => {
                    attachments.push(attachment);
                    copies.push(copy);
                }
                Err(_) => {
                    let _ = std::fs::remove_file(&copy);
                }
            }
        }
        (attachments, copies)
    }

    extern "C" {
        /// The home directory of the user, or the container of an application in a sandbox.
        fn NSHomeDirectory() -> *mut NSString;
    }

    /// The directory of the resources of the application's bundle.
    fn resources() -> PathBuf {
        NSBundle::mainBundle().resourcePath().map(|path| PathBuf::from(path.to_string())).unwrap_or_default()
    }

    /// The sound of a notification. One that the center cannot play is the default one.
    fn sound_of(plan: &SoundPlan) -> Retained<AnyObject> {
        let name = match plan {
            SoundPlan::Default => None,
            SoundPlan::Named(name) => Some(name),
            SoundPlan::Copied { file, name } => {
                container_sounds().filter(|directory| copy_sound(file, directory, name).is_ok()).map(|_| name)
            }
        };
        // SAFETY: the class is in the framework; `soundNamed:` takes the name of a file.
        unsafe {
            match name {
                Some(name) => msg_send![class(c"UNNotificationSound"), soundNamed: &*NSString::from_str(name)],
                None => msg_send![class(c"UNNotificationSound"), defaultSound],
            }
        }
    }

    /// The directory of the sounds of an application in a sandbox, where the center looks for them
    /// after the bundle. Outside of a sandbox it is the one of the user, which an application does
    /// not write its sounds to.
    fn container_sounds() -> Option<PathBuf> {
        std::env::var_os("APP_SANDBOX_CONTAINER_ID")?;
        // SAFETY: the function of Foundation returns an autoreleased string.
        let home = unsafe { Retained::retain(NSHomeDirectory()) }?;
        Some(PathBuf::from(home.to_string()).join("Library/Sounds"))
    }

    /// The notification service of macOS: `UNUserNotificationCenter`. Registered by
    /// `use_platform_app_notifications()` of the desktop platform.
    pub struct MacOSAppNotificationManager {
        /// The session of the identifiers of the notifications without a tag in this process.
        session: String,
        /// The categories of the actions of the notifications shown, by their identifiers: the
        /// center replaces its categories as a whole.
        categories: RefCell<Vec<(String, Retained<AnyObject>)>>,
    }

    impl MacOSAppNotificationManager {
        /// The service of the notification center of the application. When the application
        /// registered in an earlier run, it sets the delegate of the center, so that the response
        /// to the notification that launched the application reaches the service.
        pub fn new() -> Self {
            let service = Self { session: next_unique_id(), categories: RefCell::new(Vec::new()) };
            set_delegate_at_launch();
            service
        }

        /// Registers the notification center as the notification service of the application.
        pub fn register() {
            ferroui_windowing_contracts::platform::notifications::register_app_notification_manager_impl(Rc::new(Self::new()));
        }

        /// The identifier of the category of `actions`, registered with the center when it is new;
        /// `None` for a notification without buttons.
        fn category(&self, actions: &[ActionPlan]) -> Option<String> {
            let identifier = category_identifier(actions)?;
            if self.categories.borrow().iter().any(|(known, _)| *known == identifier) {
                return Some(identifier);
            }
            let actions: Vec<Retained<AnyObject>> = actions.iter().map(action_of).collect();
            let actions = NSArray::from_retained_slice(&actions);
            let intents = NSArray::<NSString>::new();
            let category_id = NSString::from_str(&identifier);
            // SAFETY: the class is in the framework; its constructor takes the identifier, the
            // actions, the identifiers of the intents and the options.
            let category: Retained<AnyObject> = unsafe {
                msg_send![
                    class(c"UNNotificationCategory"),
                    categoryWithIdentifier: &*category_id,
                    actions: &*actions,
                    intentIdentifiers: &*intents,
                    options: 0usize
                ]
            };
            self.categories.borrow_mut().push((identifier.clone(), category));
            let categories: Vec<Retained<AnyObject>> =
                self.categories.borrow().iter().map(|(_, category)| category.clone()).collect();
            let categories = NSSet::from_retained_slice(&categories);
            // SAFETY: a set of categories of the center.
            unsafe {
                let _: () = msg_send![&center(), setNotificationCategories: &*categories];
            }
            Some(identifier)
        }

        fn remove(&self, removal: Removal<'_>) {
            if !self.is_supported() {
                return;
            }
            let center = center();
            match removal_plan(&self.session, removal) {
                RemovalPlan::Identifiers(identifiers) => {
                    let identifiers: Vec<Retained<NSString>> =
                        identifiers.iter().map(|identifier| NSString::from_str(identifier)).collect();
                    let identifiers = NSArray::from_retained_slice(&identifiers);
                    // SAFETY: both methods take an array of request identifiers.
                    unsafe {
                        let _: () = msg_send![&center, removePendingNotificationRequestsWithIdentifiers: &*identifiers];
                        let _: () = msg_send![&center, removeDeliveredNotificationsWithIdentifiers: &*identifiers];
                    }
                }
                plan @ RemovalPlan::Matching { .. } => {
                    let target = center.clone();
                    // The center answers on a thread of its own: the handler reads the shown
                    // notifications and removes those of the plan there, with nothing of the UI
                    // thread.
                    let handler = RcBlock::new(move |notifications: *mut NSArray<AnyObject>| {
                        // SAFETY: the shown notifications, valid for the call.
                        let Some(notifications) = (unsafe { notifications.as_ref() }) else { return };
                        let identifiers: Vec<Retained<NSString>> = notifications
                            .iter()
                            .filter_map(|notification| {
                                // SAFETY: the properties of `UNNotification`,
                                // `UNNotificationRequest` and `UNNotificationContent`.
                                let (identifier, thread) = unsafe {
                                    let request: Retained<AnyObject> = msg_send![&*notification, request];
                                    let identifier: Retained<NSString> = msg_send![&request, identifier];
                                    let content: Retained<AnyObject> = msg_send![&request, content];
                                    let thread: Retained<NSString> = msg_send![&content, threadIdentifier];
                                    (identifier, thread)
                                };
                                let tag = string_value(&user_info_of(&notification), TAG_KEY).unwrap_or_default();
                                plan.matches(&identifier.to_string(), &thread.to_string(), &tag).then_some(identifier)
                            })
                            .collect();
                        if !identifiers.is_empty() {
                            let identifiers = NSArray::from_retained_slice(&identifiers);
                            // SAFETY: an array of request identifiers.
                            unsafe {
                                let _: () =
                                    msg_send![&target, removeDeliveredNotificationsWithIdentifiers: &*identifiers];
                            }
                        }
                    });
                    // SAFETY: the method takes a handler of the shown notifications; the center
                    // copies the block.
                    unsafe {
                        let _: () = msg_send![&center, getDeliveredNotificationsWithCompletionHandler: &*handler];
                    }
                }
            }
        }
    }

    impl Default for MacOSAppNotificationManager {
        fn default() -> Self {
            Self::new()
        }
    }

    impl IAppNotificationManagerImpl for MacOSAppNotificationManager {
        fn is_supported(&self) -> bool {
            supported()
        }

        fn register(&self) {
            if !self.is_supported() {
                return;
            }
            set_delegate();
            STATE.with(|state| state.borrow_mut().activations.register());
            let defaults = standard_user_defaults();
            let key = NSString::from_str(REGISTERED_KEY);
            // SAFETY: `boolForKey:` and `setBool:forKey:` take an `NSString`.
            unsafe {
                let already: bool = msg_send![&defaults, boolForKey: &*key];
                if !already {
                    let _: () = msg_send![&defaults, setBool: true, forKey: &*key];
                }
            }
            let completion =
                RcBlock::new(|granted: Bool, _error: *mut NSError| authorization_answered(granted.as_bool()));
            // SAFETY: the options and a completion handler of the type the method takes; the
            // center copies the block.
            unsafe {
                let _: () = msg_send![
                    &center(),
                    requestAuthorizationWithOptions: AUTHORIZATION_OPTIONS,
                    completionHandler: &*completion
                ];
            }
        }

        fn unregister(&self) {
            let delegate = STATE.with(|state| {
                let mut state = state.borrow_mut();
                state.activations.unregister();
                state.delegate.take()
            });
            if delegate.is_some() {
                // SAFETY: a nil delegate.
                unsafe {
                    let _: () = msg_send![&center(), setDelegate: Option::<&AnyObject>::None];
                }
            }
        }

        fn unregister_all(&self) {
            self.unregister();
            let key = NSString::from_str(REGISTERED_KEY);
            // SAFETY: `removeObjectForKey:` takes an `NSString`.
            unsafe {
                let _: () = msg_send![&standard_user_defaults(), removeObjectForKey: &*key];
            }
            self.categories.borrow_mut().clear();
            if self.is_supported() {
                let categories = NSSet::<AnyObject>::new();
                // SAFETY: an empty set of categories.
                unsafe {
                    let _: () = msg_send![&center(), setNotificationCategories: &*categories];
                }
            }
        }

        fn setting(&self) -> AppNotificationSetting {
            if !self.is_supported() {
                return AppNotificationSetting::Unsupported;
            }
            refresh_status();
            setting_of_status(STATUS.load(Ordering::Relaxed))
        }

        fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
            if !self.is_supported() {
                return Box::pin(std::future::ready(false));
            }
            let state = Arc::new(Mutex::new(PermissionState { result: None, waker: None }));
            let shared = Arc::clone(&state);
            let completion = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
                let granted = granted.as_bool();
                authorization_answered(granted);
                if let Ok(mut guard) = shared.lock() {
                    guard.result = Some(granted);
                    if let Some(waker) = guard.waker.take() {
                        waker.wake();
                    }
                }
            });
            // SAFETY: the options and a completion handler of the type the method takes; the
            // center copies the block.
            unsafe {
                let _: () = msg_send![
                    &center(),
                    requestAuthorizationWithOptions: AUTHORIZATION_OPTIONS,
                    completionHandler: &*completion
                ];
            }
            Box::pin(PermissionFuture(state))
        }

        fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
            STATE.with(|state| state.borrow_mut().activations.take_launch())
        }

        fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
            if !self.is_supported() {
                return Err(AppNotificationError::NotSupported);
            }
            let identifier = request_identifier(&self.session, notification);
            let category = self.category(&action_plans(notification));
            let entries = user_info(notification);
            let keys: Vec<Retained<NSString>> = entries.iter().map(|(key, _)| NSString::from_str(key)).collect();
            let values: Vec<Retained<NSString>> = entries.iter().map(|(_, value)| NSString::from_str(value)).collect();
            let keys: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
            let values: Vec<&NSString> = values.iter().map(|value| &**value).collect();
            let user_info = NSDictionary::from_slices(&keys, &values);
            let conversation = conversation_plan(notification).filter(|_| declares_messages());
            let (attachments, copies) = attachments(image_files(notification, conversation.is_some()));
            // The center moves the copies into its store when it schedules the request; those of a
            // request it refuses are removed.
            let completion = (!copies.is_empty()).then(|| {
                RcBlock::new(move |error: *mut NSError| {
                    if !error.is_null() {
                        for copy in &copies {
                            let _ = std::fs::remove_file(copy);
                        }
                    }
                })
            });
            // SAFETY: the classes are in the framework; the setters take the strings, the
            // dictionary, the attachments, the sound and the level the content keeps;
            // `setInterruptionLevel:` is asked for first (macOS 12 and later); the center copies
            // the completion handler.
            unsafe {
                let content: Retained<AnyObject> = msg_send![class(c"UNMutableNotificationContent"), new];
                let _: () = msg_send![&content, setTitle: &*NSString::from_str(notification.title())];
                let _: () = msg_send![&content, setBody: &*NSString::from_str(&body(notification))];
                if let Some(attribution) = notification.attribution_text() {
                    let _: () = msg_send![&content, setSubtitle: &*NSString::from_str(attribution)];
                }
                if !notification.group().is_empty() {
                    let _: () = msg_send![&content, setThreadIdentifier: &*NSString::from_str(notification.group())];
                }
                if let Some(category) = &category {
                    let _: () = msg_send![&content, setCategoryIdentifier: &*NSString::from_str(category)];
                }
                let _: () = msg_send![&content, setUserInfo: &*user_info];
                if !attachments.is_empty() {
                    let attachments = NSArray::from_retained_slice(&attachments);
                    let _: () = msg_send![&content, setAttachments: &*attachments];
                }
                if let Some(sound) = sound_plan(notification, &resources()) {
                    let _: () = msg_send![&content, setSound: &*sound_of(&sound)];
                }
                if let Some(level) = interruption_level(notification) {
                    let has_levels: bool = msg_send![&content, respondsToSelector: sel!(setInterruptionLevel:)];
                    if has_levels {
                        let _: () = msg_send![&content, setInterruptionLevel: level];
                    }
                }
                let content = conversation.and_then(|plan| communication_content(&content, &plan)).unwrap_or(content);
                let request: Retained<AnyObject> = msg_send![
                    class(c"UNNotificationRequest"),
                    requestWithIdentifier: &*NSString::from_str(&identifier),
                    content: &*content,
                    trigger: Option::<&AnyObject>::None
                ];
                let _: () = msg_send![
                    &center(),
                    addNotificationRequest: &*request,
                    withCompletionHandler: completion.as_deref()
                ];
            }
            Ok(())
        }

        fn remove_by_id(&self, id: u32) {
            self.remove(Removal::Id(id));
        }

        fn remove_by_tag(&self, tag: &str, group: Option<&str>) {
            self.remove(Removal::Tag { tag, group });
        }

        fn remove_by_group(&self, group: &str) {
            self.remove(Removal::Group(group));
        }

        fn remove_all(&self) {
            if !self.is_supported() {
                return;
            }
            // SAFETY: methods without arguments.
            unsafe {
                let center = center();
                let _: () = msg_send![&center, removeAllPendingNotificationRequests];
                let _: () = msg_send![&center, removeAllDeliveredNotifications];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_windowing_contracts::platform::notifications::{
        AppNotificationBuilder, AppNotificationButton, AppNotificationProgressBar,
    };

    fn notification() -> AppNotification {
        AppNotificationBuilder::new()
            .add_argument("conversation", "42")
            .add_text("New message")
            .add_text("Are we still on for lunch?")
            .add_text("Reply soon")
            .set_attribution_text("via Chat")
            .set_group("chats")
            .add_text_box("reply", "Type a reply", "Reply")
            .add_button(AppNotificationButton::new("Reply").add_argument("action", "reply").set_input_id("reply"))
            .add_button(
                AppNotificationButton::new("Block")
                    .add_argument("action", "block")
                    .set_button_style(AppNotificationButtonStyle::Critical),
            )
            .build_notification()
    }

    fn values(notification: &AppNotification) -> BTreeMap<String, String> {
        user_info(notification).into_iter().collect()
    }

    #[test]
    fn the_first_text_is_the_title_and_the_others_and_the_status_the_body() {
        let notification = notification();
        assert_eq!("New message", notification.title());
        assert_eq!(Some("via Chat"), notification.attribution_text());
        assert_eq!("chats", notification.group());
        assert_eq!("Are we still on for lunch?\nReply soon", body(&notification));
        let progress = AppNotificationBuilder::new()
            .add_text("Download")
            .add_progress_bar(AppNotificationProgressBar::new().set_status("Half way"))
            .build_notification();
        assert_eq!("Half way", body(&progress));
    }

    #[test]
    fn a_tag_replaces_by_tag_and_group_and_the_id_is_of_the_session() {
        assert_eq!("ferroui.id.s1.0", request_identifier("s1", &notification()));
        let mut tagged = notification();
        tagged.set_tag("meeting/42");
        tagged.set_group("work");
        assert_eq!("ferroui.tag.4.work.meeting/42", request_identifier("s1", &tagged));
        assert_eq!(request_identifier("s1", &tagged), request_identifier("s2", &tagged));
        let mut no_group = AppNotificationBuilder::new().add_text("A").build_notification();
        no_group.set_tag("x");
        assert_eq!("ferroui.tag.0..x", request_identifier("s1", &no_group));
        assert_ne!(tag_identifier("b.c", "a"), tag_identifier("c", "a.b"));
    }

    #[test]
    fn the_buttons_are_actions_of_one_category() {
        let actions = action_plans(&notification());
        assert_eq!(2, actions.len());
        assert_eq!("ferroui.button.0", actions[0].identifier);
        assert_eq!("Reply", actions[0].title);
        assert_eq!(Some(("Reply".to_string(), "Type a reply".to_string())), actions[0].text_input);
        assert_eq!(ACTION_FOREGROUND, actions[0].options);
        assert_eq!(None, actions[1].text_input);
        assert_eq!(ACTION_FOREGROUND | ACTION_DESTRUCTIVE, actions[1].options);
        let background = AppNotificationActivationType::Background;
        let quiet = AppNotificationBuilder::new()
            .add_button(AppNotificationButton::new("Mark as read").set_activation_type(background))
            .add_button(
                AppNotificationButton::new("Open").set_activation_type(background).set_invoke_uri("https://example.com/"),
            )
            .build_notification();
        let quiet = action_plans(&quiet);
        assert_eq!(0, quiet[0].options);
        assert_eq!(ACTION_FOREGROUND, quiet[1].options);
        let category = category_identifier(&actions).unwrap();
        assert!(category.starts_with("ferroui.category."));
        assert_eq!(Some(category.clone()), category_identifier(&action_plans(&notification())));
        let mut plain = actions.clone();
        plain[1].options = ACTION_FOREGROUND;
        assert_ne!(Some(category.clone()), category_identifier(&plain));
        let mut without_input = actions.clone();
        without_input[0].text_input = None;
        assert_ne!(Some(category), category_identifier(&without_input));
        assert_eq!(None, category_identifier(&[]));
    }

    #[test]
    fn a_button_sends_the_text_box_it_names_else_the_first_button_the_first_text_box() {
        let unnamed = AppNotificationBuilder::new()
            .add_text_box("reply", "", "Your answer")
            .add_button(AppNotificationButton::new("Send"))
            .add_button(AppNotificationButton::new("Later"))
            .build_notification();
        let actions = action_plans(&unnamed);
        assert_eq!(Some(("Send".to_string(), "Your answer".to_string())), actions[0].text_input);
        assert_eq!(None, actions[1].text_input);
        assert_eq!(Some(&"reply".to_string()), values(&unnamed).get("ferroui.input.0"));

        let unknown = AppNotificationBuilder::new()
            .add_text_box("reply", "Type", "")
            .add_button(AppNotificationButton::new("Send").set_input_id("other"))
            .build_notification();
        assert_eq!(None, action_plans(&unknown)[0].text_input);

        let uri = AppNotificationBuilder::new()
            .add_text_box("reply", "Type", "")
            .add_button(AppNotificationButton::new("Open").set_invoke_uri("https://example.com/"))
            .build_notification();
        assert_eq!(None, action_plans(&uri)[0].text_input);
        assert_eq!(Some(&"https://example.com/".to_string()), values(&uri).get("ferroui.uri.0"));
    }

    #[test]
    fn the_user_info_has_the_values_of_the_notification_and_its_buttons() {
        let mut notification = notification();
        let plain = values(&notification);
        assert_eq!(Some(&"conversation=42".to_string()), plain.get("ferroui.arguments"));
        assert_eq!(Some(&"action=reply".to_string()), plain.get("ferroui.button.0"));
        assert_eq!(Some(&"reply".to_string()), plain.get("ferroui.input.0"));
        assert_eq!(Some(&"action=block".to_string()), plain.get("ferroui.button.1"));
        assert_eq!(None, plain.get("ferroui.input.1"));
        assert_eq!(None, plain.get("ferroui.tag"));
        assert_eq!(None, plain.get("ferroui.suppress"));
        notification.set_tag("t");
        notification.set_suppress_display(true);
        let tagged = values(&notification);
        assert_eq!(Some(&"t".to_string()), tagged.get("ferroui.tag"));
        assert!(tagged.contains_key("ferroui.suppress"));
    }

    #[test]
    fn a_response_is_the_activation_of_the_notification_or_of_its_button() {
        let info = values(&notification());
        let value = |key: &str| info.get(key).cloned();
        let click = response(DEFAULT_ACTION, value, None).unwrap();
        let expected = AppNotificationActivatedEventArgs::new("conversation=42", BTreeMap::new());
        assert_eq!(Response::Activation(expected), click);

        let Some(Response::Activation(reply)) = response("ferroui.button.0", value, Some("On my way".to_string()))
        else {
            panic!("the reply is an activation");
        };
        assert_eq!("action=reply", reply.argument());
        assert_eq!(vec![("action".to_string(), "reply".to_string())], reply.arguments());
        assert_eq!(Some(&"On my way".to_string()), reply.user_input().get("reply"));

        let Some(Response::Activation(block)) = response("ferroui.button.1", value, None) else {
            panic!("the button is an activation");
        };
        assert_eq!("action=block", block.argument());
        assert!(block.user_input().is_empty());

        assert_eq!(None, response("com.apple.UNNotificationDismissActionIdentifier", value, None));
        assert_eq!(None, response("ferroui.button.7", value, None));
        assert_eq!(None, response(DEFAULT_ACTION, |_: &str| None, None));
    }

    #[test]
    fn a_button_with_an_invoke_uri_opens_it() {
        let notification = AppNotificationBuilder::new()
            .add_text("Release notes")
            .add_button(
                AppNotificationButton::new("Open").add_argument("a", "b").set_invoke_uri("https://example.com/"),
            )
            .build_notification();
        let info = values(&notification);
        let value = |key: &str| info.get(key).cloned();
        let open = response("ferroui.button.0", value, None);
        assert_eq!(Some(Response::OpenUri("https://example.com/".to_string())), open);
    }

    #[test]
    fn the_activation_before_the_first_register_waits_for_it() {
        let args = |argument: &str| AppNotificationActivatedEventArgs::new(argument, BTreeMap::new());
        let mut activations = Activations::default();
        assert_eq!(None, activations.deliver(args("launch")));
        activations.register();
        assert_eq!(Some(args("launch")), activations.take_launch());
        assert_eq!(None, activations.take_launch());
        assert_eq!(Some(args("click")), activations.deliver(args("click")));
        activations.unregister();
        assert_eq!(None, activations.deliver(args("later")));
        assert_eq!(None, activations.take_launch());
        activations.register();
        assert_eq!(Some(args("again")), activations.deliver(args("again")));
    }

    #[test]
    fn the_authorization_status_is_the_setting() {
        assert_eq!(AppNotificationSetting::NotDetermined, setting_of_status(-1));
        assert_eq!(AppNotificationSetting::NotDetermined, setting_of_status(0));
        assert_eq!(AppNotificationSetting::DisabledForApplication, setting_of_status(1));
        assert_eq!(AppNotificationSetting::Enabled, setting_of_status(2));
        assert_eq!(AppNotificationSetting::Enabled, setting_of_status(3));
        assert_eq!(AppNotificationSetting::Enabled, setting_of_status(4));
    }

    /// The URIs are of absolute paths without a drive, which are paths of the file system on Unix
    /// only.
    #[cfg(unix)]
    #[test]
    fn a_sound_is_one_of_the_bundle_or_a_copy_in_the_container() {
        let resources = Path::new("/Applications/Chat.app/Contents/Resources");
        let plan = |uri: &str| {
            sound_plan(&AppNotificationBuilder::new().set_audio_uri(uri).build_notification(), resources)
        };
        assert_eq!(Some(SoundPlan::Default), sound_plan(&notification(), resources));
        assert_eq!(Some(SoundPlan::Named("message.caf".to_string())), plan("message.caf"));
        assert_eq!(
            Some(SoundPlan::Named("my message.caf".to_string())),
            plan("file:///Applications/Chat.app/Contents/Resources/my%20message.caf")
        );
        let Some(SoundPlan::Copied { file, name }) = plan("file:///data/message.caf") else {
            panic!("a file outside of the bundle is copied");
        };
        assert_eq!(Path::new("/data/message.caf"), file);
        assert!(name.starts_with("ferroui-") && name.ends_with("-message.caf"), "{name}");
        // Another file of the same name has another copy.
        let Some(SoundPlan::Copied { name: other, .. }) = plan("file:///other/message.caf") else {
            panic!("a file outside of the bundle is copied");
        };
        assert_ne!(name, other);
        assert_eq!(Some(SoundPlan::Default), plan("https://example.com/message.caf"));
        assert_eq!(Some(SoundPlan::Default), plan("Sounds/message.caf"));
        let muted = AppNotificationBuilder::new().set_audio_uri("message.caf").mute_audio().build_notification();
        assert_eq!(None, sound_plan(&muted, resources));
    }

    #[test]
    fn a_sound_is_copied_when_the_copy_is_missing_or_older() {
        let directory = std::env::temp_dir().join(format!("ferroui-sound-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let (file, sounds) = (directory.join("message.caf"), directory.join("Library/Sounds"));
        assert!(copy_sound(&file, &sounds, "copy.caf").is_err());
        std::fs::write(&file, b"one").unwrap();
        copy_sound(&file, &sounds, "copy.caf").unwrap();
        assert_eq!(b"one", &*std::fs::read(sounds.join("copy.caf")).unwrap());
        // The copy is newer than the file: it stays.
        std::fs::write(sounds.join("copy.caf"), b"two").unwrap();
        copy_sound(&file, &sounds, "copy.caf").unwrap();
        assert_eq!(b"two", &*std::fs::read(sounds.join("copy.caf")).unwrap());
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn removals_find_their_notifications() {
        assert_eq!(RemovalPlan::Identifiers(vec!["ferroui.id.s1.3".to_string()]), removal_plan("s1", Removal::Id(3)));
        assert_eq!(
            RemovalPlan::Identifiers(vec![tag_identifier("t", "g")]),
            removal_plan("s1", Removal::Tag { tag: "t", group: Some("g") })
        );
        let by_tag = removal_plan("s1", Removal::Tag { tag: "t", group: None });
        assert!(by_tag.matches("ferroui.tag.1.g.t", "g", "t"));
        assert!(by_tag.matches("ferroui.tag.0..t", "", "t"));
        assert!(!by_tag.matches("ferroui.tag.1.g.other", "g", "other"));
        assert!(!by_tag.matches("remote", "", "t"));
        let by_group = removal_plan("s1", Removal::Group("g"));
        assert!(by_group.matches("ferroui.id.s1.1", "g", ""));
        assert!(by_group.matches("ferroui.id.s0.1", "g", ""));
        assert!(!by_group.matches("ferroui.id.s1.1", "h", ""));
        assert!(!by_group.matches("remote", "g", ""));
    }

    #[test]
    fn the_urgent_scenarios_and_the_high_priority_are_time_sensitive() {
        let with = |scenario| AppNotificationBuilder::new().set_scenario(scenario).build_notification();
        assert_eq!(Some(LEVEL_TIME_SENSITIVE), interruption_level(&with(AppNotificationScenario::Alarm)));
        assert_eq!(Some(LEVEL_TIME_SENSITIVE), interruption_level(&with(AppNotificationScenario::IncomingCall)));
        assert_eq!(Some(LEVEL_TIME_SENSITIVE), interruption_level(&with(AppNotificationScenario::Urgent)));
        assert_eq!(None, interruption_level(&with(AppNotificationScenario::Reminder)));
        assert_eq!(None, interruption_level(&with(AppNotificationScenario::Default)));
        let mut high = with(AppNotificationScenario::Default);
        high.set_priority(AppNotificationPriority::High);
        assert_eq!(Some(LEVEL_TIME_SENSITIVE), interruption_level(&high));
    }

    #[test]
    fn a_suppressed_display_is_passive_and_silent() {
        let mut notification =
            AppNotificationBuilder::new().set_scenario(AppNotificationScenario::Alarm).build_notification();
        assert!(plays_sound(&notification));
        notification.set_suppress_display(true);
        assert_eq!(Some(LEVEL_PASSIVE), interruption_level(&notification));
        assert!(!plays_sound(&notification));
        let muted = AppNotificationBuilder::new().mute_audio().build_notification();
        assert!(!plays_sound(&muted));
        assert_eq!(None, interruption_level(&muted));
    }

    #[test]
    fn a_notification_in_front_is_shown_as_in_the_background_and_a_suppressed_one_in_the_list() {
        assert_eq!(PRESENT_SOUND | PRESENT_LIST | PRESENT_BANNER, presentation_options(false, true));
        assert_eq!(PRESENT_LIST, presentation_options(true, true));
        assert_eq!(PRESENT_SOUND | PRESENT_ALERT, presentation_options(false, false));
        assert_eq!(0, presentation_options(true, false));
    }

    /// The URIs are of absolute paths without a drive, which are paths of the file system on Unix
    /// only.
    #[cfg(unix)]
    #[test]
    fn only_images_of_the_local_file_system_are_attached_as_copies() {
        use ferroui_windowing_contracts::platform::notifications::AppNotificationImageCrop;

        let notification = AppNotificationBuilder::new()
            .add_text("Photo")
            .set_hero_image("file:///images/hero%20shot.png")
            .set_inline_image("https://example.com/a.png", AppNotificationImageCrop::Default)
            .build_notification();
        assert_eq!(vec![PathBuf::from("/images/hero shot.png")], image_files(&notification, false));
        let both = AppNotificationBuilder::new()
            .set_hero_image("file:///images/hero.png")
            .set_inline_image("file:///images/inline.jpg", AppNotificationImageCrop::Circle)
            .build_notification();
        assert_eq!(
            vec![PathBuf::from("/images/hero.png"), PathBuf::from("/images/inline.jpg")],
            image_files(&both, false)
        );
        let relative = AppNotificationBuilder::new().set_hero_image("hero.png").build_notification();
        assert!(image_files(&relative, false).is_empty());
        // The logo stands for a missing image, unless the sender is shown.
        let logo = AppNotificationBuilder::new()
            .set_app_logo_override("file:///images/ada.png", AppNotificationImageCrop::Circle)
            .build_notification();
        assert_eq!(vec![PathBuf::from("/images/ada.png")], image_files(&logo, false));
        assert!(image_files(&logo, true).is_empty());

        let directory = Path::new("/tmp/app");
        assert_eq!(
            PathBuf::from("/tmp/app/ferroui-notification-u1.png"),
            attachment_copy(directory, "u1", Path::new("/images/hero shot.png"))
        );
        let without_extension = attachment_copy(directory, "u2", Path::new("/a/b"));
        assert_eq!(PathBuf::from("/tmp/app/ferroui-notification-u2"), without_extension);
    }

    #[test]
    fn only_an_application_bundle_is_served() {
        assert!(in_application_bundle(true, "/Applications/Mail.app"));
        assert!(!in_application_bundle(false, "/Applications/Mail.app"));
        // An executable with an embedded information property list: its main bundle is its folder.
        assert!(!in_application_bundle(true, "/usr/local/bin"));
    }

    /// The test executable is not in an application bundle: the service serves nothing and does
    /// not open the framework.
    #[cfg(target_os = "macos")]
    #[test]
    fn without_an_application_bundle_nothing_is_supported() {
        use ferroui_windowing_contracts::platform::notifications::{AppNotificationError, IAppNotificationManagerImpl};
        use std::task::{Context, Poll, Waker};

        let target = MacOSAppNotificationManager::new();
        assert!(!target.is_supported());
        assert_eq!(AppNotificationSetting::Unsupported, target.setting());
        IAppNotificationManagerImpl::register(&target);
        let mut shown = notification();
        shown.set_tag("t");
        assert_eq!(Err(AppNotificationError::NotSupported), target.show(&shown));
        target.remove_by_id(1);
        target.remove_by_tag("t", None);
        target.remove_by_tag("t", Some("chats"));
        target.remove_by_group("chats");
        target.remove_all();
        let mut permission = target.request_permission();
        let answer = permission.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        assert_eq!(Poll::Ready(false), answer);
        assert_eq!(None, target.take_launch_activation());
        target.unregister();
    }
}
