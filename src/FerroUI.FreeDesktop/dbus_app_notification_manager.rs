//! The notifications of a FreeDesktop session (#1276, #1868; docs/porting/native-os-integration.md,
//! section 3.10).
//!
//! Not from upstream. Outside a sandbox the notification server of the desktop (GNOME Shell,
//! Plasma, dunst and the others: `org.freedesktop.Notifications`) shows the notifications of
//! `AppNotificationManager`. In a Flatpak or Snap sandbox, where the server would not know the
//! application, the notification portal (`org.freedesktop.portal.Notification`) shows them.
//!
//! The first text is the summary; the other texts, the attribution text and the status of the
//! progress bar are the body, escaped where the server reads markup (`body-markup`). The sound
//! event is the `sound-name` hint (sound theme names), the sound of a `file:` URI the `sound-file`
//! hint, the progress bar the `value` hint, and the
//! first image of a `file:` URI (the hero image, the inline image, the logo override) the
//! `image-path` hint; the logo override is also the icon of the application. The portal takes no
//! path from a sandbox: it is given the icon (the logo override, else the image) as bytes, of at
//! most 4 MiB. A notification of a conversation is of the category of received messages
//! (`im.received`, `im.message` on version 2 of the portal), and the server is told the desktop
//! entry of the application (`desktop-entry`) where the process has one. The `Alarm`, `IncomingCall` and `Urgent` scenarios are critical (`urgent` on the
//! portal), and so is the `High` priority (`high` on the portal); a suppressed display is of low
//! urgency and plays no sound (`low` on the portal). Reminders, alarms and calls are resident, and
//! a notification with a scenario or inputs stays until the user closes it. A muted notification
//! plays no sound (`silent` on version 2 of the portal).
//!
//! A click on the body is the action `default` (`ferroui-default` on the portal), and the buttons
//! are the other actions. The first button whose input id names a text box is the reply:
//! `inline-reply`, with the placeholder of the text box, on a server with inline replies (KDE
//! Plasma), whose text arrives with `NotificationReplied`; a button of the purpose
//! `im.reply-with-text` on version 2 of the portal, whose text arrives with the activation; a
//! plain button elsewhere. A button with an invoke URI opens the URI with the launcher in place of
//! activating the application. While the service is registered, an activation raises
//! `AppNotificationManager::raise_notification_invoked` on the UI thread, with the reply text under
//! the id of its text box. Outside a sandbox the activations are those of the notifications shown
//! in this run: the server signals the running process.
//!
//! In a Flatpak (`FLATPAK_ID`), and only in `register`, which the application calls, the process
//! takes its application ID on the session bus and serves `org.freedesktop.Application` at the path
//! of that ID. The notifications shown from then on activate the application
//! (`app.ferroui-notification`, with the activation in the target), so the portal calls
//! `ActivateAction` while the application runs, and D-Bus activation starts it with that call when
//! it does not. A process that D-Bus activation started (`DBUS_STARTER_BUS_TYPE`) takes the name in
//! `register` at once and waits there, up to five seconds, for the call it was started with, which
//! becomes the launch activation (`take_launch_activation`); an `Activate` or `Open` call ends the
//! wait without one. The Flatpak of the application is D-Bus activatable (`DBusActivatable=true` in
//! its desktop file) for this. `unregister_all` releases the name and the object, and removes the
//! notifications shown in this run.
//!
//! Calls go out one at a time, in order (`DBusCallQueue`): a removal never overtakes the
//! notification it removes. A notification with the id of a shown one, or with its tag and group,
//! replaces it (`replaces_id` on the server; on the portal the identifier of the tag and group, or
//! of the id in the session of the process). The removals reach the notifications shown in this
//! run, and return nothing.
//!
//! Neither service says whether the user turned the notifications of the application off, and
//! neither asks for a permission: `setting` is `Enabled` with a session bus and `Unsupported`
//! without one, and `request_permission` resolves at once (the defaults of the contract). Combo
//! boxes, the text boxes no button sends (and the one a button sends where there are no replies),
//! the styles, icons and tool tips of the buttons, the time stamp, the expiration and the expiry on
//! reboot are not shown, the header and the circle of the logo override have no counterpart, and
//! the portal plays no sound event and no sound of the application. An activation in the
//! background is one like the others: the server raises no window of the application by itself.

use crate::dbus_call_queue::{DBusCallError, DBusCallQueue};
use crate::dbus_helper::DBusHelper;
use crate::desktop_entry::desktop_entry_of_process;
use crate::signal_watch::watch_stream;
use crate::ui_thread_object::UiThreadHandle;
use ferroui_platform_core::logging::{LogEventLevel, Logger};
use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
use ferroui_platform_core::IDisposable;
use ferroui_windowing_contracts::platform::notifications::{
    AppNotification, AppNotificationActivatedEventArgs, AppNotificationError, AppNotificationManager,
    AppNotificationPriority, AppNotificationScenario, AppNotificationSoundEvent, AppNotificationTextBox,
    IAppNotificationManagerImpl,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;
use zbus::proxy::CacheProperties;
use zbus::{Connection, OwnedVariant, Variant};

pub use portal::PortalNotificationProxy;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const PORTAL_SERVICE: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

/// `org.freedesktop.Notifications`, with the members that are called and the signals that are
/// listened to.
#[zbus::proxy(interface = "org.freedesktop.Notifications", assume_defaults = false)]
pub trait Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, Variant<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;

    fn close_notification(&self, id: u32) -> zbus::Result<()>;

    fn get_capabilities(&self) -> zbus::Result<Vec<String>>;

    #[zbus(signal)]
    fn action_invoked(&self, id: u32, action_key: &str) -> zbus::Result<()>;

    /// The inline reply of KDE Plasma (the `inline-reply` capability).
    #[zbus(signal)]
    fn notification_replied(&self, id: u32, text: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    fn notification_closed(&self, id: u32, reason: u32) -> zbus::Result<()>;
}

/// The proxy and the signal of the notification portal: a module of its own, because the server has
/// a signal of the same name.
pub mod portal {
    use std::collections::HashMap;
    use zbus::{OwnedVariant, Variant};

    /// `org.freedesktop.portal.Notification`, with the members that are called and the signal
    /// that is listened to.
    #[zbus::proxy(interface = "org.freedesktop.portal.Notification", assume_defaults = false)]
    pub trait PortalNotification {
        fn add_notification(&self, id: &str, notification: HashMap<&str, Variant<'_>>) -> zbus::Result<()>;

        fn remove_notification(&self, id: &str) -> zbus::Result<()>;

        #[zbus(signal)]
        fn action_invoked(&self, id: &str, action: &str, parameter: Vec<OwnedVariant>) -> zbus::Result<()>;

        #[zbus(property, name = "version")]
        fn version(&self) -> zbus::Result<u32>;
    }
}

/// The action key of a click on the body of a notification on the server.
const DEFAULT_ACTION: &str = "default";
/// The action key of the inline reply on the server.
const REPLY_ACTION: &str = "inline-reply";
/// The action of a click on the body of a notification on the portal.
const PORTAL_DEFAULT_ACTION: &str = "ferroui-default";
/// The action of the application that every notification activates in a Flatpak (`app.` and this
/// name on the portal): `org.freedesktop.Application.ActivateAction` is called with it and the
/// target of the body or the button.
const APPLICATION_ACTION: &str = "ferroui-notification";
/// How long `register` waits for the activation of a process that D-Bus activation started.
const LAUNCH_ACTIVATION_TIMEOUT: Duration = Duration::from_secs(5);
/// The largest icon the portal is given.
const MAX_ICON_BYTES: u64 = 4 * 1024 * 1024;

/// Which service shows the notifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Backend {
    /// The notification server of the desktop: outside a sandbox.
    Server,
    /// The notification portal: in a Flatpak or Snap sandbox.
    Portal,
}

/// The service for a process in a Flatpak sandbox (`/.flatpak-info` exists) or a Snap (`SNAP` is
/// set): the portal; the server otherwise.
pub(crate) fn backend_for(in_flatpak: bool, in_snap: bool) -> Backend {
    if in_flatpak || in_snap {
        Backend::Portal
    } else {
        Backend::Server
    }
}

fn backend_of_process() -> Backend {
    backend_for(std::path::Path::new("/.flatpak-info").exists(), std::env::var_os("SNAP").is_some())
}

/// The application of a Flatpak: the ID `register` serves `org.freedesktop.Application` under, and
/// whether D-Bus activation started the process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FlatpakApplication {
    pub(crate) id: String,
    pub(crate) started_by_bus: bool,
}

fn flatpak_application_of_process() -> Option<FlatpakApplication> {
    let id = std::env::var("FLATPAK_ID").ok().filter(|id| !id.trim().is_empty())?;
    // The bus names itself to the services it starts.
    let started_by_bus =
        std::env::var_os("DBUS_STARTER_BUS_TYPE").is_some() || std::env::var_os("DBUS_STARTER_ADDRESS").is_some();
    Some(FlatpakApplication { id, started_by_bus })
}

/// What the activation of an action does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ActionTarget {
    /// Activates the application with these arguments.
    Activate(String),
    /// Activates the application with these arguments and the reply text under this input id.
    Reply { argument: String, input_id: String },
    /// Opens the URI with the launcher; the application is not activated.
    OpenUri(String),
}

/// A button of a notification as the services take it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NotificationAction {
    /// The action key: the index of the button.
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) target: ActionTarget,
    /// The placeholder of the reply text, for the reply.
    pub(crate) placeholder: Option<String>,
}

/// A notification as both services take it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NotificationContent {
    pub(crate) summary: String,
    /// The body, not escaped.
    pub(crate) body: String,
    /// The urgency of the server: 0 low, 1 normal, 2 critical.
    pub(crate) urgency: u8,
    /// The priority of the portal: `low`, `normal`, `high` or `urgent`.
    pub(crate) priority: &'static str,
    /// The server keeps it when an action was invoked (`resident`): reminders, alarms and calls.
    pub(crate) resident: bool,
    /// 0 when it stays until it is closed, -1 for the time of the server.
    pub(crate) expire_timeout: i32,
    pub(crate) sound_name: Option<&'static str>,
    /// The path of the sound of the application.
    pub(crate) sound_file: Option<String>,
    pub(crate) suppress_sound: bool,
    /// The notification is one of a conversation.
    pub(crate) conversation: bool,
    pub(crate) value: Option<i32>,
    pub(crate) image_path: Option<String>,
    /// The path of the logo override: the icon of the application.
    pub(crate) icon_path: Option<String>,
    /// The arguments of a click on the body.
    pub(crate) argument: String,
    /// The buttons, in their order; at most one is the reply.
    pub(crate) actions: Vec<NotificationAction>,
}

impl NotificationContent {
    pub(crate) fn of(notification: &AppNotification) -> Self {
        let mut lines: Vec<&str> = notification.texts().iter().skip(1).map(String::as_str).collect();
        if let Some(attribution) = notification.attribution_text() {
            lines.push(attribution);
        }
        if let Some(progress) = notification.progress_bar() {
            if !progress.status().is_empty() {
                lines.push(progress.status());
            }
        }
        let scenario = notification.scenario();
        let suppressed = notification.suppress_display();
        let (urgency, priority) = if suppressed {
            (0, "low")
        } else if matches!(
            scenario,
            AppNotificationScenario::Urgent | AppNotificationScenario::Alarm | AppNotificationScenario::IncomingCall
        ) {
            (2, "urgent")
        } else if notification.priority() == AppNotificationPriority::High {
            (2, "high")
        } else {
            (1, "normal")
        };
        // A notification that waits for the user stays until it is dismissed.
        let stays = scenario != AppNotificationScenario::Default || notification.has_inputs();
        let images = [
            notification.hero_image(),
            notification.inline_image().map(|(uri, _)| uri),
            notification.app_logo_override().map(|(uri, _)| uri),
        ];
        Self {
            summary: notification.title().to_string(),
            body: lines.join("\n"),
            urgency,
            priority,
            resident: matches!(
                scenario,
                AppNotificationScenario::Reminder
                    | AppNotificationScenario::Alarm
                    | AppNotificationScenario::IncomingCall
            ),
            expire_timeout: if stays { 0 } else { -1 },
            sound_name: notification.audio_event().map(sound_name),
            sound_file: notification.audio_uri().and_then(file_path),
            suppress_sound: notification.is_audio_muted() || suppressed,
            conversation: notification.conversation().is_some(),
            value: notification.progress_bar().map(|progress| (progress.value() * 100.0).round() as i32),
            image_path: images.into_iter().flatten().find_map(file_path),
            icon_path: notification.app_logo_override().and_then(|(uri, _)| file_path(uri)),
            argument: notification.argument_string(),
            actions: actions_of(notification),
        }
    }

    /// The button that is the reply.
    fn reply(&self) -> Option<&NotificationAction> {
        self.actions.iter().find(|action| matches!(action.target, ActionTarget::Reply { .. }))
    }

    /// The actions of `Notify`: pairs of key and label, the body first (`default`, no label). The
    /// reply is `inline-reply` where the server has inline replies.
    pub(crate) fn server_actions(&self, inline_reply: bool) -> Vec<String> {
        let mut actions = vec![DEFAULT_ACTION.to_string(), String::new()];
        for action in &self.actions {
            let key = match action.target {
                ActionTarget::Reply { .. } if inline_reply => REPLY_ACTION,
                _ => action.key.as_str(),
            };
            actions.push(key.to_string());
            actions.push(action.label.clone());
        }
        actions
    }

    /// The hints of `Notify`.
    pub(crate) fn server_hints(&self, inline_reply: bool) -> HashMap<&'static str, Variant<'_>> {
        let mut hints = HashMap::new();
        hints.insert("urgency", Variant::U8(self.urgency));
        if let Some(sound_name) = self.sound_name {
            hints.insert("sound-name", Variant::from(sound_name));
        }
        if let Some(sound_file) = &self.sound_file {
            hints.insert("sound-file", Variant::from(sound_file.as_str()));
        }
        if self.conversation {
            hints.insert("category", Variant::from("im.received"));
        }
        if self.suppress_sound {
            hints.insert("suppress-sound", Variant::Bool(true));
        }
        if let Some(value) = self.value {
            hints.insert("value", Variant::I32(value));
        }
        if let Some(path) = &self.image_path {
            hints.insert("image-path", Variant::from(path.as_str()));
        }
        if self.resident {
            hints.insert("resident", Variant::Bool(true));
        }
        if inline_reply {
            if let Some(placeholder) = self.reply().and_then(|action| action.placeholder.as_deref()) {
                hints.insert("x-kde-reply-placeholder-text", Variant::from(placeholder));
            }
        }
        hints
    }

    /// The `a{sv}` of `AddNotification`. Every action carries its activation in its target, which
    /// the portal hands back as the first parameter. With `application_actions` the body and the
    /// buttons are the action of the application, which the portal calls with `ActivateAction`,
    /// also on an application that is not running. The purpose of the reply and the silence are
    /// of version 2 of the portal.
    pub(crate) fn portal_notification<'a>(
        &'a self,
        icon: Option<&[u8]>,
        application_actions: bool,
        version: u32,
    ) -> HashMap<&'static str, Variant<'a>> {
        let action = |name: &'a str| -> Variant<'a> {
            if application_actions {
                Variant::from(format!("app.{APPLICATION_ACTION}"))
            } else {
                Variant::from(name)
            }
        };
        let mut notification: HashMap<&'static str, Variant<'a>> = HashMap::new();
        notification.insert("title", Variant::from(self.summary.as_str()));
        if !self.body.is_empty() {
            notification.insert("body", Variant::from(self.body.as_str()));
        }
        notification.insert("priority", Variant::from(self.priority));
        notification.insert("default-action", action(PORTAL_DEFAULT_ACTION));
        notification.insert(
            "default-action-target",
            Variant::from(encode_target(&ActionTarget::Activate(self.argument.clone()))),
        );
        if let Some(icon) = icon {
            notification.insert("icon", Variant::from(zbus::Structure::from(("bytes", Variant::from(icon.to_vec())))));
        }
        if !self.actions.is_empty() {
            let buttons: Vec<HashMap<&'static str, Variant<'a>>> = self
                .actions
                .iter()
                .map(|button| {
                    let mut entry: HashMap<&'static str, Variant<'a>> = HashMap::new();
                    entry.insert("label", Variant::from(button.label.as_str()));
                    entry.insert("action", action(button.key.as_str()));
                    entry.insert("target", Variant::from(encode_target(&button.target)));
                    if version >= 2 && matches!(button.target, ActionTarget::Reply { .. }) {
                        entry.insert("purpose", Variant::from("im.reply-with-text"));
                    }
                    entry
                })
                .collect();
            notification.insert("buttons", Variant::from(buttons));
        }
        if version >= 2 && self.suppress_sound {
            notification.insert("sound", Variant::from("silent"));
        }
        if version >= 2 && self.conversation {
            notification.insert("category", Variant::from("im.message"));
        }
        notification
    }

    /// What an activation of `action` of the notification does: a click on the body for the
    /// default action of either service.
    pub(crate) fn target_of(&self, action: &str) -> Option<ActionTarget> {
        if action == DEFAULT_ACTION || action == PORTAL_DEFAULT_ACTION {
            return Some(ActionTarget::Activate(self.argument.clone()));
        }
        if action == REPLY_ACTION {
            return self.reply().map(|reply| reply.target.clone());
        }
        self.actions.iter().find(|candidate| candidate.key == action).map(|candidate| candidate.target.clone())
    }
}

/// The buttons of `notification`. The first button whose input id names a text box is the reply;
/// a button with an invoke URI opens it.
fn actions_of(notification: &AppNotification) -> Vec<NotificationAction> {
    let mut has_reply = false;
    let mut actions = Vec::with_capacity(notification.buttons().len());
    for (index, button) in notification.buttons().iter().enumerate() {
        let reply_box = if has_reply || button.invoke_uri().is_some() {
            None
        } else {
            button.input_id().and_then(|id| notification.text_boxes().iter().find(|text_box| text_box.id() == id))
        };
        let (target, placeholder) = match (button.invoke_uri(), reply_box) {
            (Some(uri), _) => (ActionTarget::OpenUri(uri.to_string()), None),
            (None, Some(text_box)) => {
                has_reply = true;
                let target =
                    ActionTarget::Reply { argument: button.argument_string(), input_id: text_box.id().to_string() };
                (target, placeholder_of(text_box))
            }
            (None, None) => (ActionTarget::Activate(button.argument_string()), None),
        };
        actions.push(NotificationAction {
            key: index.to_string(),
            label: button.content().to_string(),
            target,
            placeholder,
        });
    }
    actions
}

/// The placeholder of a reply: the placeholder of the text box, else its title.
fn placeholder_of(text_box: &AppNotificationTextBox) -> Option<String> {
    [text_box.placeholder_text(), text_box.title()].into_iter().find(|text| !text.is_empty()).map(str::to_string)
}

/// The identifier of a notification on the portal: of its tag and group when it has a tag, so that
/// a notification with the same tag and group replaces it (also one of an earlier run), else of its
/// id in the session of the process (the ids start again in every process). The length of the
/// group comes first, so that no other tag and group have the identifier.
pub(crate) fn portal_key(session: &str, id: u32, tag: &str, group: &str) -> String {
    if tag.is_empty() {
        format!("ferroui-id-{session}-{id}")
    } else {
        format!("ferroui-tag-{}-{group}-{tag}", group.len())
    }
}

/// The body of `Notify`: escaped where the server reads markup.
pub(crate) fn server_body(body: &str, markup: bool) -> String {
    if markup {
        escape_markup(body)
    } else {
        body.to_string()
    }
}

/// The target of an action: what it does, in one string, as the portal hands it back to an
/// application that may not have been running.
pub(crate) fn encode_target(target: &ActionTarget) -> String {
    match target {
        ActionTarget::Activate(argument) => format!("a\u{1f}{argument}"),
        ActionTarget::Reply { argument, input_id } => format!("r\u{1f}{input_id}\u{1f}{argument}"),
        ActionTarget::OpenUri(uri) => format!("u\u{1f}{uri}"),
    }
}

/// What an encoded target does.
pub(crate) fn decode_target(text: &str) -> Option<ActionTarget> {
    let (kind, rest) = text.split_once('\u{1f}')?;
    match kind {
        "a" => Some(ActionTarget::Activate(rest.to_string())),
        "r" => {
            let (input_id, argument) = rest.split_once('\u{1f}')?;
            Some(ActionTarget::Reply { argument: argument.to_string(), input_id: input_id.to_string() })
        }
        "u" => Some(ActionTarget::OpenUri(rest.to_string())),
        _ => None,
    }
}

/// The object path of `org.freedesktop.Application` for an application ID: its dots as slashes,
/// its dashes as underscores.
pub(crate) fn application_object_path(app_id: &str) -> String {
    format!("/{}", app_id.replace('.', "/").replace('-', "_"))
}

/// A string of a value, unwrapped from the variants around it.
fn string_of(value: &Variant<'_>) -> Option<String> {
    let mut value = value;
    while let Variant::Variant(inner) = value {
        value = inner;
    }
    match value {
        Variant::Str(text) => Some(text.as_str().to_string()),
        _ => None,
    }
}

/// The target of an activation of the portal: the first parameter.
fn target_in(parameter: &[OwnedVariant]) -> Option<ActionTarget> {
    parameter.first().and_then(|value| string_of(value)).and_then(|text| decode_target(&text))
}

/// The reply text of an activation of the portal: a string of the parameters that is not a target
/// (the portal puts it after the target).
fn reply_in(parameter: &[OwnedVariant]) -> Option<String> {
    parameter.iter().filter_map(|value| string_of(value)).find(|text| decode_target(text).is_none())
}

/// The activation of an `ActivateAction` call: its target, and the reply text where the portal
/// gives one (after the target, or in the platform data). `None` for another action.
pub(crate) fn activation_of_call(
    action_name: &str,
    parameter: &[OwnedVariant],
    platform_data: &HashMap<String, OwnedVariant>,
) -> Option<(ActionTarget, Option<String>)> {
    if action_name.strip_prefix("app.").unwrap_or(action_name) != APPLICATION_ACTION {
        return None;
    }
    let target = target_in(parameter)?;
    let reply = reply_in(parameter).or_else(|| {
        ["reply", "text"].iter().find_map(|key| platform_data.get(*key).and_then(|value| string_of(value)))
    });
    Some((target, reply))
}

/// A call of `org.freedesktop.Application`: the activation of a notification (its target and the
/// reply text), or `None` for an activation of the application itself (`Activate`, `Open`,
/// another action).
type ApplicationCall = Option<(ActionTarget, Option<String>)>;

/// The calls `org.freedesktop.Application` received on a thread of the D-Bus library that the UI
/// thread has not taken yet, and the condition `register` waits on for the launch activation.
#[derive(Default)]
struct ApplicationCalls {
    calls: Mutex<Vec<ApplicationCall>>,
    arrived: Condvar,
}

impl ApplicationCalls {
    fn push(&self, call: ApplicationCall) {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner).push(call);
        self.arrived.notify_all();
    }

    fn take(&self) -> Vec<ApplicationCall> {
        std::mem::take(&mut *self.calls.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The first call, waiting up to `timeout` for it; `None` when none arrived.
    fn wait_for_first(&self, timeout: Duration) -> Option<ApplicationCall> {
        let calls = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut calls, _) = self
            .arrived
            .wait_timeout_while(calls, timeout, |calls| calls.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        (!calls.is_empty()).then(|| calls.remove(0))
    }
}

/// `org.freedesktop.Application` of the process in a Flatpak: the portal calls it with the
/// activations of the notifications.
struct ApplicationObject {
    calls: Arc<ApplicationCalls>,
    manager: UiThreadHandle<Weak<DBusAppNotificationManager>>,
}

impl ApplicationObject {
    fn received(&self, call: ApplicationCall) {
        self.calls.push(call);
        drop(self.manager.call(|manager| {
            if let Some(manager) = manager.upgrade() {
                manager.deliver_application_calls();
            }
        }));
    }
}

#[zbus::interface(name = "org.freedesktop.Application")]
impl ApplicationObject {
    fn activate(&self, _platform_data: HashMap<String, OwnedVariant>) {
        self.received(None);
    }

    fn open(&self, _uris: Vec<String>, _platform_data: HashMap<String, OwnedVariant>) {
        self.received(None);
    }

    fn activate_action(
        &self,
        action_name: String,
        parameter: Vec<OwnedVariant>,
        platform_data: HashMap<String, OwnedVariant>,
    ) {
        self.received(activation_of_call(&action_name, &parameter, &platform_data));
    }
}

/// Takes the application ID on the bus and serves `org.freedesktop.Application` at its path.
async fn serve_application_object(
    connection: &Connection,
    app_id: &str,
    object: ApplicationObject,
) -> zbus::Result<()> {
    let path = application_object_path(app_id);
    connection.object_server().at(path.as_str(), object).await?;
    if let Err(error) = connection.request_name(app_id).await {
        let _ = connection.object_server().remove::<ApplicationObject, _>(path.as_str()).await;
        return Err(error);
    }
    Ok(())
}

/// A notification shown in this run, or asked to be shown.
struct Entry {
    /// A number of this run, which the queued calls find the notification by.
    sequence: u64,
    id: u32,
    tag: String,
    group: String,
    /// The identifier of the notification on the portal.
    key: String,
    /// The id the server gave it; `None` until `Notify` returned.
    server_id: Option<u32>,
    /// The call that shows it returned.
    shown: bool,
    /// A later notification replaces it: its own call is not made, and the call of the later one
    /// replaces or removes it.
    replaced: bool,
    content: Rc<NotificationContent>,
}

/// The notification service of a FreeDesktop session: the notification server of the desktop, or
/// the notification portal in a sandbox, over D-Bus. Registered by `use_platform_app_notifications()`
/// of the Linux platform.
pub struct DBusAppNotificationManager {
    connection: Option<Connection>,
    backend: Backend,
    /// The name the server shows; empty for the application's name, else the executable's.
    app_name: String,
    /// The desktop entry of the application, which the server is told.
    desktop_entry: Option<String>,
    /// The application `register` serves in a Flatpak.
    flatpak: Option<FlatpakApplication>,
    /// The session of the portal identifiers of the notifications without a tag.
    session: String,
    queue: DBusCallQueue,
    server: RefCell<Option<NotificationsProxy<'static>>>,
    portal: RefCell<Option<PortalNotificationProxy<'static>>>,
    /// Whether the server reads markup in the body and has inline replies, once it said so.
    capabilities: Cell<Option<(bool, bool)>>,
    /// The version of the portal, once it said so.
    portal_version: Cell<Option<u32>>,
    entries: RefCell<Vec<Entry>>,
    next_sequence: Cell<u64>,
    subscriptions: RefCell<Vec<Rc<dyn IDisposable>>>,
    registered: Cell<bool>,
    /// The handle `org.freedesktop.Application` reaches this service by, from `register` until
    /// `unregister_all`.
    application: RefCell<Option<UiThreadHandle<Weak<Self>>>>,
    /// The process serves `org.freedesktop.Application`: the notifications activate the
    /// application.
    application_actions: Cell<bool>,
    application_calls: Arc<ApplicationCalls>,
    /// The activation that started the process, until it is taken.
    launch_activation: RefCell<Option<AppNotificationActivatedEventArgs>>,
    this: Weak<Self>,
}

impl DBusAppNotificationManager {
    /// The service over the default connection of the process (no service without a session
    /// bus): the notification portal in a Flatpak or Snap sandbox, the notification server of the
    /// desktop elsewhere. The server shows the notifications under the name of the application
    /// (`Application::name`), else of the executable.
    pub fn new() -> Rc<Self> {
        Self::with_backend(
            DBusHelper::default_connection(),
            String::new(),
            backend_of_process(),
            flatpak_application_of_process(),
            desktop_entry_of_process(),
        )
    }

    /// The service over `connection` through the notification server of the desktop, which shows
    /// the notifications as `app_name`.
    pub fn with_connection(connection: Option<Connection>, app_name: impl Into<String>) -> Rc<Self> {
        Self::with_backend(connection, app_name, Backend::Server, None, None)
    }

    /// The service over `connection` through `backend`; `flatpak` is the application `register`
    /// serves on the portal, and `desktop_entry` the one the server is told.
    pub(crate) fn with_backend(
        connection: Option<Connection>,
        app_name: impl Into<String>,
        backend: Backend,
        flatpak: Option<FlatpakApplication>,
        desktop_entry: Option<String>,
    ) -> Rc<Self> {
        let app_name = app_name.into();
        Rc::new_cyclic(|this| Self {
            connection,
            backend,
            app_name,
            desktop_entry,
            flatpak: flatpak.filter(|_| backend == Backend::Portal),
            session: uuid::Uuid::new_v4().simple().to_string(),
            queue: DBusCallQueue::new(|error: DBusCallError| {
                Box::pin(async move { log_warning(&format!("A notification call failed: {error}")) })
            }),
            server: RefCell::new(None),
            portal: RefCell::new(None),
            capabilities: Cell::new(None),
            portal_version: Cell::new(None),
            entries: RefCell::new(Vec::new()),
            next_sequence: Cell::new(1),
            subscriptions: RefCell::new(Vec::new()),
            registered: Cell::new(false),
            application: RefCell::new(None),
            application_actions: Cell::new(false),
            application_calls: Arc::default(),
            launch_activation: RefCell::new(None),
            this: this.clone(),
        })
    }

    /// Registers the service of the session bus as the notification service of the application.
    pub fn register() {
        ferroui_windowing_contracts::platform::notifications::register_app_notification_manager_impl(Self::new());
    }

    async fn server(&self, connection: &Connection) -> zbus::Result<NotificationsProxy<'static>> {
        if let Some(proxy) = self.server.borrow().clone() {
            return Ok(proxy);
        }
        let proxy = NotificationsProxy::builder(connection)
            .destination(SERVICE)
            .path(PATH)
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        *self.server.borrow_mut() = Some(proxy.clone());
        Ok(proxy)
    }

    async fn portal(&self, connection: &Connection) -> zbus::Result<PortalNotificationProxy<'static>> {
        if let Some(proxy) = self.portal.borrow().clone() {
            return Ok(proxy);
        }
        let proxy = PortalNotificationProxy::builder(connection)
            .destination(PORTAL_SERVICE)
            .path(PORTAL_PATH)
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        *self.portal.borrow_mut() = Some(proxy.clone());
        Ok(proxy)
    }

    /// Whether the server reads markup in the body and has inline replies. A server that does not
    /// answer is taken to read markup, as most do, and is asked again for the next notification.
    async fn capabilities(&self, server: &NotificationsProxy<'_>) -> (bool, bool) {
        if let Some(capabilities) = self.capabilities.get() {
            return capabilities;
        }
        match server.get_capabilities().await {
            Ok(capabilities) => {
                let has = |name: &str| capabilities.iter().any(|capability| capability == name);
                let read = (has("body-markup"), has(REPLY_ACTION));
                self.capabilities.set(Some(read));
                read
            }
            Err(_) => (true, false),
        }
    }

    /// The version of the portal; 1 when it does not say.
    async fn portal_version(&self, portal: &PortalNotificationProxy<'_>) -> u32 {
        if let Some(version) = self.portal_version.get() {
            return version;
        }
        match portal.version().await {
            Ok(version) => {
                self.portal_version.set(Some(version));
                version
            }
            Err(_) => 1,
        }
    }

    /// The name the server shows for the application.
    fn app_name(&self) -> String {
        if !self.app_name.is_empty() {
            return self.app_name.clone();
        }
        ferroui_platform_core::application_name()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(default_app_name)
    }

    /// The identifier and the content of the notification of `sequence`, unless it is gone or a
    /// later one replaces it.
    fn entry_to_show(&self, sequence: u64) -> Option<(String, Rc<NotificationContent>)> {
        self.entries
            .borrow()
            .iter()
            .find(|entry| entry.sequence == sequence && !entry.replaced)
            .map(|entry| (entry.key.clone(), entry.content.clone()))
    }

    /// Removes the entries of `sequences` and gives them.
    fn take_entries(&self, sequences: &[u64]) -> Vec<Entry> {
        let mut taken = Vec::new();
        let mut entries = self.entries.borrow_mut();
        let mut index = 0;
        while index < entries.len() {
            if sequences.contains(&entries[index].sequence) {
                taken.push(entries.remove(index));
            } else {
                index += 1;
            }
        }
        taken
    }

    /// The service shows the notification of `sequence`, with the id the server gave it.
    fn set_shown(&self, sequence: u64, server_id: Option<u32>) {
        if let Some(entry) = self.entries.borrow_mut().iter_mut().find(|entry| entry.sequence == sequence) {
            entry.shown = true;
            entry.server_id = server_id;
        }
    }

    fn forget(&self, sequence: u64) {
        self.entries.borrow_mut().retain(|entry| entry.sequence != sequence);
    }

    /// Queues the `Notify` of the notification of `sequence`, which replaces the notifications of
    /// `replaced`: the first the server shows is replaced, and the others are closed.
    fn queue_notify(&self, sequence: u64, replaced: Vec<u64>) {
        let this = self.this.clone();
        self.queue.enqueue(move || async move {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Some(connection) = this.connection.clone() else { return Ok(()) };
            let Some((_, content)) = this.entry_to_show(sequence) else { return Ok(()) };
            let replaced_ids: Vec<u32> =
                this.take_entries(&replaced).into_iter().filter_map(|entry| entry.server_id).collect();
            let server = this.server(&connection).await?;
            let (markup, inline_reply) = this.capabilities(&server).await;
            let actions = content.server_actions(inline_reply);
            let actions: Vec<&str> = actions.iter().map(String::as_str).collect();
            let mut hints = content.server_hints(inline_reply);
            if let Some(desktop_entry) = this.desktop_entry.as_deref() {
                hints.insert("desktop-entry", Variant::from(desktop_entry));
            }
            let result = server
                .notify(
                    &this.app_name(),
                    replaced_ids.first().copied().unwrap_or(0),
                    content.icon_path.as_deref().unwrap_or_default(),
                    &content.summary,
                    &server_body(&content.body, markup),
                    &actions,
                    hints,
                    content.expire_timeout,
                )
                .await;
            let server_id = match result {
                Ok(server_id) => server_id,
                Err(error) => {
                    this.forget(sequence);
                    return Err(error.into());
                }
            };
            this.set_shown(sequence, Some(server_id));
            // The server gives a notification it replaced its id again.
            for id in replaced_ids.into_iter().filter(|id| *id != server_id) {
                server.close_notification(id).await?;
            }
            Ok(())
        });
    }

    /// Queues the `AddNotification` of the notification of `sequence`, which replaces the
    /// notifications of `replaced`: one of another identifier is removed, and the portal replaces
    /// the one of the same identifier.
    fn queue_add_notification(&self, sequence: u64, replaced: Vec<u64>) {
        let this = self.this.clone();
        self.queue.enqueue(move || async move {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Some(connection) = this.connection.clone() else { return Ok(()) };
            let Some((key, content)) = this.entry_to_show(sequence) else { return Ok(()) };
            let replaced = this.take_entries(&replaced);
            let portal = this.portal(&connection).await?;
            for entry in replaced.iter().filter(|entry| entry.shown && entry.key != key) {
                portal.remove_notification(&entry.key).await?;
            }
            let version = this.portal_version(&portal).await;
            let icon = content.icon_path.as_deref().or(content.image_path.as_deref()).and_then(read_icon);
            let notification = content.portal_notification(icon.as_deref(), this.application_actions.get(), version);
            if let Err(error) = portal.add_notification(&key, notification).await {
                this.forget(sequence);
                return Err(error.into());
            }
            this.set_shown(sequence, None);
            Ok(())
        });
    }

    /// Queues the removal of the notifications `matches` selects.
    fn remove(&self, matches: impl Fn(&Entry) -> bool) {
        let sequences: Vec<u64> =
            self.entries.borrow().iter().filter(|entry| matches(entry)).map(|entry| entry.sequence).collect();
        if sequences.is_empty() {
            return;
        }
        let this = self.this.clone();
        let backend = self.backend;
        self.queue.enqueue(move || async move {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Some(connection) = this.connection.clone() else { return Ok(()) };
            for entry in this.take_entries(&sequences).into_iter().filter(|entry| entry.shown) {
                match backend {
                    Backend::Server => {
                        if let Some(server_id) = entry.server_id {
                            this.server(&connection).await?.close_notification(server_id).await?;
                        }
                    }
                    Backend::Portal => this.portal(&connection).await?.remove_notification(&entry.key).await?,
                }
            }
            Ok(())
        });
    }

    /// Takes the application ID and serves `org.freedesktop.Application`, so that the
    /// notifications shown from then on activate the application. A process that D-Bus
    /// activation started does it at once and waits, up to `LAUNCH_ACTIVATION_TIMEOUT` while the
    /// thread of the D-Bus library receives the call, for the activation it was started with.
    fn serve_application(&self, connection: &Connection, flatpak: FlatpakApplication) {
        if self.application.borrow().is_some() {
            return;
        }
        let handle = UiThreadHandle::register(Rc::new(self.this.clone()));
        let object = ApplicationObject { calls: self.application_calls.clone(), manager: handle.clone() };
        *self.application.borrow_mut() = Some(handle);
        if flatpak.started_by_bus {
            match zbus::block_on(serve_application_object(connection, &flatpak.id, object)) {
                Ok(()) => {
                    self.application_actions.set(true);
                    let call = self.application_calls.wait_for_first(LAUNCH_ACTIVATION_TIMEOUT);
                    if let Some(Some((target, reply))) = call {
                        *self.launch_activation.borrow_mut() = activation_args(target, reply);
                    }
                }
                Err(error) => {
                    self.forget_application();
                    log_warning(&format!("The application ID {} could not be served: {error}", flatpak.id));
                }
            }
            return;
        }
        let this = self.this.clone();
        let connection = connection.clone();
        self.queue.enqueue(move || async move {
            let result = serve_application_object(&connection, &flatpak.id, object).await;
            if let Some(this) = this.upgrade() {
                match &result {
                    Ok(()) => this.application_actions.set(true),
                    Err(_) => this.forget_application(),
                }
            }
            result.map_err(Into::into)
        });
    }

    fn forget_application(&self) {
        if let Some(handle) = self.application.borrow_mut().take() {
            handle.unregister();
        }
        self.application_actions.set(false);
    }

    /// Subscribes to the signals of the service.
    fn subscribe(&self, connection: Connection) {
        let this = self.this.clone();
        let backend = self.backend;
        spawn(async move {
            let mut subscriptions: Vec<Rc<dyn IDisposable>> = Vec::new();
            match backend {
                Backend::Server => {
                    let Some(manager) = this.upgrade() else { return };
                    let Ok(server) = manager.server(&connection).await else { return };
                    drop(manager);
                    if let Ok(invoked) = server.receive_action_invoked().await {
                        let this = this.clone();
                        subscriptions.push(watch_stream(invoked, move |signal| {
                            if let (Some(manager), Ok(args)) = (this.upgrade(), signal.args()) {
                                manager.server_action_invoked(args.id, args.action_key);
                            }
                        }));
                    }
                    if let Ok(replied) = server.receive_notification_replied().await {
                        let this = this.clone();
                        subscriptions.push(watch_stream(replied, move |signal| {
                            if let (Some(manager), Ok(args)) = (this.upgrade(), signal.args()) {
                                manager.notification_replied(args.id, args.text);
                            }
                        }));
                    }
                    if let Ok(closed) = server.receive_notification_closed().await {
                        let this = this.clone();
                        subscriptions.push(watch_stream(closed, move |signal| {
                            if let (Some(manager), Ok(args)) = (this.upgrade(), signal.args()) {
                                manager.notification_closed(args.id);
                            }
                        }));
                    }
                }
                Backend::Portal => {
                    let Some(manager) = this.upgrade() else { return };
                    let Ok(portal) = manager.portal(&connection).await else { return };
                    drop(manager);
                    if let Ok(invoked) = portal.receive_action_invoked().await {
                        let this = this.clone();
                        subscriptions.push(watch_stream(invoked, move |signal| {
                            if let (Some(manager), Ok(args)) = (this.upgrade(), signal.args()) {
                                manager.portal_action_invoked(args.id, args.action, &args.parameter);
                            }
                        }));
                    }
                }
            }
            match this.upgrade().filter(|manager| manager.registered.get()) {
                Some(manager) => manager.subscriptions.borrow_mut().extend(subscriptions),
                None => subscriptions.iter().for_each(|subscription| subscription.dispose()),
            }
        });
    }

    /// The content of the notification the server shows as `server_id`.
    fn content_of_server_id(&self, server_id: u32) -> Option<Rc<NotificationContent>> {
        let entries = self.entries.borrow();
        entries.iter().rev().find(|entry| entry.server_id == Some(server_id)).map(|entry| entry.content.clone())
    }

    fn server_action_invoked(&self, server_id: u32, action_key: &str) {
        // The reply arrives with `NotificationReplied`.
        if action_key == REPLY_ACTION {
            return;
        }
        if let Some(target) = self.content_of_server_id(server_id).and_then(|content| content.target_of(action_key)) {
            self.deliver(target, None);
        }
    }

    fn notification_replied(&self, server_id: u32, text: &str) {
        if let Some(target) = self.content_of_server_id(server_id).and_then(|content| content.target_of(REPLY_ACTION)) {
            self.deliver(target, Some(text.to_string()));
        }
    }

    fn notification_closed(&self, server_id: u32) {
        self.entries.borrow_mut().retain(|entry| entry.server_id != Some(server_id));
    }

    /// An activation of the portal: of a notification shown in this run, with the target it
    /// carries, else the one of its action.
    fn portal_action_invoked(&self, key: &str, action: &str, parameter: &[OwnedVariant]) {
        let content = {
            let entries = self.entries.borrow();
            entries.iter().rev().find(|entry| entry.key == key).map(|entry| entry.content.clone())
        };
        let Some(content) = content else { return };
        if let Some(target) = target_in(parameter).or_else(|| content.target_of(action)) {
            self.deliver(target, reply_in(parameter));
        }
    }

    /// Delivers the activations `org.freedesktop.Application` received, on the UI thread.
    fn deliver_application_calls(&self) {
        for (target, reply) in self.application_calls.take().into_iter().flatten() {
            self.deliver(target, reply);
        }
    }

    /// Raises the activation of `target` while the service is registered; opens the URI of a
    /// button with an invoke URI.
    fn deliver(&self, target: ActionTarget, reply: Option<String>) {
        if !self.registered.get() {
            return;
        }
        if let Some(args) = activation_args(target, reply) {
            AppNotificationManager::raise_notification_invoked(&args);
        }
    }
}

impl IAppNotificationManagerImpl for DBusAppNotificationManager {
    fn is_supported(&self) -> bool {
        self.connection.is_some()
    }

    fn register(&self) {
        if self.registered.replace(true) {
            return;
        }
        let Some(connection) = self.connection.clone() else { return };
        if let Some(flatpak) = self.flatpak.clone() {
            self.serve_application(&connection, flatpak);
        }
        self.subscribe(connection);
    }

    fn unregister(&self) {
        self.registered.set(false);
        for subscription in self.subscriptions.take() {
            subscription.dispose();
        }
    }

    fn unregister_all(&self) {
        self.unregister();
        self.remove(|_| true);
        if self.application.borrow().is_none() {
            return;
        }
        self.forget_application();
        let (Some(connection), Some(flatpak)) = (self.connection.clone(), self.flatpak.clone()) else { return };
        self.queue.enqueue(move || async move {
            let path = application_object_path(&flatpak.id);
            connection.object_server().remove::<ApplicationObject, _>(path.as_str()).await?;
            connection.release_name(flatpak.id.as_str()).await?;
            Ok(())
        });
    }

    fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
        // In a Flatpak started by D-Bus activation, the `ActivateAction` call `register` waited
        // for. Outside a sandbox the server does not start an application that is not running
        // with the activation.
        self.launch_activation.borrow_mut().take()
    }

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        if self.connection.is_none() {
            return Err(AppNotificationError::NotSupported);
        }
        let sequence = self.next_sequence.get();
        self.next_sequence.set(sequence + 1);
        // The notifications it replaces: the one with its id, or with its tag and group.
        let replaces = |entry: &Entry| {
            entry.id == notification.id()
                || (!notification.tag().is_empty()
                    && entry.tag == notification.tag()
                    && entry.group == notification.group())
        };
        let replaced = {
            let mut entries = self.entries.borrow_mut();
            let mut replaced = Vec::new();
            for entry in entries.iter_mut().filter(|entry| replaces(entry)) {
                entry.replaced = true;
                replaced.push(entry.sequence);
            }
            entries.push(Entry {
                sequence,
                id: notification.id(),
                tag: notification.tag().to_string(),
                group: notification.group().to_string(),
                key: portal_key(&self.session, notification.id(), notification.tag(), notification.group()),
                server_id: None,
                shown: false,
                replaced: false,
                content: Rc::new(NotificationContent::of(notification)),
            });
            replaced
        };
        match self.backend {
            Backend::Server => self.queue_notify(sequence, replaced),
            Backend::Portal => self.queue_add_notification(sequence, replaced),
        }
        Ok(())
    }

    fn remove_by_id(&self, id: u32) {
        self.remove(|entry| entry.id == id);
    }

    fn remove_by_tag(&self, tag: &str, group: Option<&str>) {
        self.remove(|entry| entry.tag == tag && group.is_none_or(|group| entry.group == group));
    }

    fn remove_by_group(&self, group: &str) {
        self.remove(|entry| entry.group == group);
    }

    fn remove_all(&self) {
        self.remove(|_| true);
    }
}

/// The activation of a target: `None` for a URI, which is opened instead.
fn activation_args(target: ActionTarget, reply: Option<String>) -> Option<AppNotificationActivatedEventArgs> {
    let (argument, user_input) = match target {
        ActionTarget::OpenUri(uri) => {
            open_uri(&uri);
            return None;
        }
        ActionTarget::Activate(argument) => (argument, BTreeMap::new()),
        ActionTarget::Reply { argument, input_id } => {
            let mut user_input = BTreeMap::new();
            if let Some(reply) = reply {
                user_input.insert(input_id, reply);
            }
            (argument, user_input)
        }
    };
    Some(AppNotificationActivatedEventArgs::new(argument, user_input))
}

/// Opens `uri` with the launcher of the system.
fn open_uri(uri: &str) {
    use ferroui_windowing_contracts::storage::file_io::BclLauncher;
    use ferroui_windowing_contracts::storage::ILauncher;
    let Ok(url) = url::Url::parse(uri) else { return };
    let launch = BclLauncher::new().launch_uri_async(&url);
    spawn(async move {
        launch.await;
    });
}

fn spawn(task: impl std::future::Future<Output = ()> + 'static) {
    drop(Dispatcher::ui_thread().spawn_local_with_priority(task, DispatcherPriority::DEFAULT));
}

fn log_warning(message: &str) {
    if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "DBUS") {
        logger.log(None, message);
    }
}

/// The bytes of an icon or image file for the portal; `None` above `MAX_ICON_BYTES`.
fn read_icon(path: &str) -> Option<Vec<u8>> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > MAX_ICON_BYTES {
        return None;
    }
    std::fs::read(path).ok()
}

/// The name of the sound of the FreeDesktop sound theme for a sound event.
fn sound_name(event: AppNotificationSoundEvent) -> &'static str {
    match event {
        AppNotificationSoundEvent::Default => "message",
        AppNotificationSoundEvent::IM | AppNotificationSoundEvent::SMS => "message-new-instant",
        AppNotificationSoundEvent::Mail => "message-new-email",
        AppNotificationSoundEvent::Reminder | AppNotificationSoundEvent::Alarm => "alarm-clock-elapsed",
        AppNotificationSoundEvent::Call => "phone-incoming-call",
    }
}

/// The path of a `file:` URI; `None` for any other.
fn file_path(uri: &str) -> Option<String> {
    let url = url::Url::parse(uri).ok()?;
    (url.scheme() == "file").then(|| url.to_file_path().ok()).flatten().map(|path| path.display().to_string())
}

fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn default_app_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "dbus_app_notification_manager_tests.rs"]
mod tests;
