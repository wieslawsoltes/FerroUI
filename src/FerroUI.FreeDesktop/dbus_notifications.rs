//! The system notifications of a FreeDesktop session (#1868, docs/porting/native-os-integration.md,
//! section 3.10): `INotificationImpl` over the notification portal
//! (`org.freedesktop.portal.Notification`: `AddNotification`, `RemoveNotification`,
//! `ActionInvoked`) in a sandbox (Flatpak, Snap), and over the notification server of the desktop
//! (`org.freedesktop.Notifications`: `Notify`, `CloseNotification`, `ActionInvoked`,
//! `NotificationReplied`, `NotificationClosed`) outside of one, where the portal does not know the
//! application.
//!
//! Calls go out one at a time, in order (`DBusCallQueue`): a removal never overtakes the
//! notification it removes. Activations arrive as signals on the UI thread; the platform delivers
//! the ones of the notifications it showed in this run. A button with an invoke URI opens the URI
//! with the launcher and activates nothing, as a protocol button of Windows.
//!
//! In a Flatpak the notifications activate the application instead (`app.` actions with the
//! activation in their target): the process owns its application ID on the session bus and serves
//! `org.freedesktop.Application`, so the portal calls `ActivateAction` while it runs, and D-Bus
//! activation starts it with the call when it does not (`register` then waits for that call and
//! hands it over as the launch activation).

use crate::dbus_call_queue::{DBusCallError, DBusCallQueue};
use crate::dbus_helper::DBusHelper;
use crate::signal_watch::watch_stream;
use ferroui_base::logging::{LogEventLevel, Logger};
use ferroui_base::reactive::IDisposable;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_controls::app_notifications::{
    AppNotification, AppNotificationActivatedEventArgs, AppNotificationError, AppNotificationPriority,
    AppNotificationScenario, AppNotificationSetting,
};
use ferroui_controls::platform::{AppNotificationRemoval, INotificationImpl};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;
use zbus::proxy::CacheProperties;
use zbus::{Connection, OwnedVariant, Variant};

/// `org.freedesktop.portal.Notification`.
#[zbus::proxy(interface = "org.freedesktop.portal.Notification", assume_defaults = false)]
pub trait PortalNotification {
    fn add_notification(&self, id: &str, notification: HashMap<&str, Variant<'_>>) -> zbus::Result<()>;

    fn remove_notification(&self, id: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    fn action_invoked(&self, id: &str, action: &str, parameter: Vec<OwnedVariant>) -> zbus::Result<()>;
}

/// `org.freedesktop.Notifications`, the notification server of the desktop.
#[zbus::proxy(interface = "org.freedesktop.Notifications", assume_defaults = false)]
pub trait Notifications {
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

    /// The inline reply of KDE Plasma (`inline-reply` capability).
    #[zbus(signal)]
    fn notification_replied(&self, id: u32, text: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    fn notification_closed(&self, id: u32, reason: u32) -> zbus::Result<()>;
}

const PORTAL_NAME: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SERVER_NAME: &str = "org.freedesktop.Notifications";
const SERVER_PATH: &str = "/org/freedesktop/Notifications";

/// The action of the body of a notification on the server.
const SERVER_DEFAULT_ACTION: &str = "default";
/// The action of an inline reply on the server (KDE Plasma).
const SERVER_REPLY_ACTION: &str = "inline-reply";

/// Which service shows the notifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Backend {
    /// The notification portal: in a Flatpak or Snap sandbox.
    Portal,
    /// The notification server of the desktop: outside of a sandbox.
    Server,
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

/// What the activation of an action does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ActionTarget {
    /// Activates the application with these encoded arguments.
    Activate(String),
    /// Activates the application with these arguments and the reply text under this input id.
    Reply { argument: String, input_id: String },
    /// Opens the URI with the launcher; the application is not activated.
    OpenUri(String),
}

/// An action of a notification: its name on the service, its label and what it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NotificationAction {
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) target: ActionTarget,
    /// The place holder of the reply text, for a reply action.
    pub(crate) place_holder: Option<String>,
}

/// The content of a notification as both services take it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NotificationContent {
    pub(crate) summary: String,
    pub(crate) body: String,
    /// The priority of the portal: `low`, `normal`, `high` or `urgent`.
    pub(crate) priority: &'static str,
    /// The urgency of the server: 0 low, 1 normal, 2 critical.
    pub(crate) urgency: u8,
    /// Whether the notification stays until the user closes it (reminders, alarms, calls).
    pub(crate) resident: bool,
    /// The activation of the body.
    pub(crate) default_argument: String,
    /// The buttons, in order; at most one is a reply.
    pub(crate) actions: Vec<NotificationAction>,
    /// The local path of the image of the notification (hero or inline image).
    pub(crate) image_path: Option<String>,
    /// The local path of the icon (the logo override).
    pub(crate) icon_path: Option<String>,
    pub(crate) muted: bool,
}

/// The local path of a `file:` URI, or of a path.
fn local_path(uri: &str) -> Option<String> {
    if let Some(rest) = uri.strip_prefix("file://") {
        let path = rest.strip_prefix("localhost").unwrap_or(rest);
        return path.starts_with('/').then(|| percent_decode(path));
    }
    uri.starts_with('/').then(|| uri.to_owned())
}

fn percent_decode(text: &str) -> String {
    let hex = |byte: u8| (byte as char).to_digit(16).map(|digit| digit as u8);
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                decoded.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The content of `notification` for the services. The first line of text is the summary, the
/// others and the attribution the body; the buttons are actions named `prefix` and their index
/// (the reply of the first button that names a text box is the reply action); a button with an
/// invoke URI opens it.
pub(crate) fn content_of(notification: &AppNotification) -> NotificationContent {
    let mut text = notification.text().iter();
    let summary = text.next().cloned().unwrap_or_default();
    let mut body: Vec<&str> = text.map(String::as_str).collect();
    if let Some(attribution) = notification.attribution_text() {
        body.push(attribution);
    }
    let scenario = notification.scenario();
    let (priority, urgency) = match scenario {
        AppNotificationScenario::Alarm | AppNotificationScenario::IncomingCall | AppNotificationScenario::Urgent => {
            ("urgent", 2)
        }
        _ if notification.priority() == AppNotificationPriority::High => ("high", 2),
        _ => ("normal", 1),
    };
    let resident = matches!(
        scenario,
        AppNotificationScenario::Reminder | AppNotificationScenario::Alarm | AppNotificationScenario::IncomingCall
    );
    let mut has_reply = false;
    let actions = notification
        .buttons()
        .iter()
        .enumerate()
        .map(|(index, button)| {
            let name = format!("ferroui-button-{index}");
            let reply_box = button
                .input_id()
                .and_then(|id| notification.text_boxes().iter().find(|text_box| text_box.id == id))
                .filter(|_| !has_reply);
            let (target, place_holder) = match (button.invoke_uri(), reply_box) {
                (Some(uri), _) => (ActionTarget::OpenUri(uri.to_string()), None),
                (None, Some(text_box)) => {
                    has_reply = true;
                    (
                        ActionTarget::Reply { argument: button.argument(), input_id: text_box.id.clone() },
                        text_box.place_holder_text.clone().or_else(|| text_box.title.clone()),
                    )
                }
                (None, None) => (ActionTarget::Activate(button.argument()), None),
            };
            NotificationAction { name, label: button.content().to_owned(), target, place_holder }
        })
        .collect();
    let image = notification.hero_image().or(notification.inline_image());
    NotificationContent {
        summary,
        body: body.join("\n"),
        priority,
        urgency,
        resident,
        default_argument: notification.argument(),
        actions,
        image_path: image.and_then(|image| local_path(&image.uri().to_string())),
        icon_path: notification.app_logo_override().and_then(|image| local_path(&image.uri().to_string())),
        muted: notification.is_audio_muted(),
    }
}

/// The key of a notification: the identifier of the portal, and what makes a later notification
/// replace it (the same tag and group).
pub(crate) fn notification_key(id: u32, tag: Option<&str>, group: Option<&str>) -> String {
    match tag.filter(|tag| !tag.is_empty()) {
        Some(tag) => format!("ferroui-tag-{}-{tag}", group.unwrap_or_default()),
        None => format!("ferroui-id-{id}"),
    }
}

/// The text of the server's body: escaped where the server takes markup (`body-markup`).
pub(crate) fn server_body(body: &str, markup: bool) -> String {
    if !markup {
        return body.to_owned();
    }
    body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The actions of the server: pairs of name and label, the body first (`default`, no label). The
/// reply action, where the server has inline replies, is `inline-reply`; elsewhere a reply button
/// is a button.
pub(crate) fn server_actions(content: &NotificationContent, inline_reply: bool) -> Vec<String> {
    let mut actions = vec![SERVER_DEFAULT_ACTION.to_owned(), String::new()];
    for action in &content.actions {
        let name = match &action.target {
            ActionTarget::Reply { .. } if inline_reply => SERVER_REPLY_ACTION.to_owned(),
            _ => action.name.clone(),
        };
        actions.push(name);
        actions.push(action.label.clone());
    }
    actions
}

/// A notification shown in this run.
#[derive(Clone, Debug)]
pub(crate) struct Shown {
    /// A number of this run, which a queued call finds the notification by.
    pub(crate) sequence: u64,
    pub(crate) id: u32,
    pub(crate) tag: Option<String>,
    pub(crate) group: Option<String>,
    pub(crate) key: String,
    /// The identifier the server gave it.
    pub(crate) server_id: Option<u32>,
    pub(crate) content: NotificationContent,
}

/// Whether `shown` is one of the notifications a removal applies to.
pub(crate) fn removal_applies(removal: &AppNotificationRemoval, shown: &Shown) -> bool {
    match removal {
        AppNotificationRemoval::Id(id) => shown.id == *id,
        AppNotificationRemoval::Tag(tag) => shown.tag.as_deref() == Some(tag.as_str()),
        AppNotificationRemoval::TagAndGroup { tag, group } => {
            shown.tag.as_deref() == Some(tag.as_str()) && shown.group.as_deref() == Some(group.as_str())
        }
        AppNotificationRemoval::Group(group) => shown.group.as_deref() == Some(group.as_str()),
        AppNotificationRemoval::All => true,
    }
}

/// What an activation of `action` of `content` is: the body when `action` is the default action
/// of the service.
pub(crate) fn target_of(content: &NotificationContent, action: &str) -> Option<ActionTarget> {
    if action == SERVER_DEFAULT_ACTION || action == PORTAL_DEFAULT_ACTION {
        return Some(ActionTarget::Activate(content.default_argument.clone()));
    }
    if action == SERVER_REPLY_ACTION {
        return content
            .actions
            .iter()
            .find(|candidate| matches!(candidate.target, ActionTarget::Reply { .. }))
            .map(|candidate| candidate.target.clone());
    }
    content.actions.iter().find(|candidate| candidate.name == action).map(|candidate| candidate.target.clone())
}

/// The action of the body of a notification on the portal.
const PORTAL_DEFAULT_ACTION: &str = "ferroui-default";

/// The action every notification activates through the application when the process has an
/// application ID: the portal calls `org.freedesktop.Application.ActivateAction` with it (without
/// the `app.` prefix) and the target of the body or the button.
const APPLICATION_ACTION: &str = "ferroui-notification";

/// How long `register` waits for the activation of a process that D-Bus activation started.
const LAUNCH_ACTIVATION_TIMEOUT: Duration = Duration::from_secs(5);

/// The target of an action that activates the application: what it does, in one string, as the
/// portal hands it back to an application that may not have been running.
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
/// its dashes as underscores (as desktop files name it).
pub(crate) fn application_object_path(app_id: &str) -> String {
    format!("/{}", app_id.replace('.', "/").replace('-', "_"))
}

/// The application ID of the process: the one of its Flatpak.
fn application_id() -> Option<String> {
    std::env::var("FLATPAK_ID").ok().filter(|id| !id.trim().is_empty())
}

/// Whether D-Bus activation started the process (the bus names itself to the services it starts).
fn started_by_bus() -> bool {
    std::env::var_os("DBUS_STARTER_BUS_TYPE").is_some() || std::env::var_os("DBUS_STARTER_ADDRESS").is_some()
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

/// The activation of an `ActivateAction` call: its target, and the reply text where the portal
/// gives one (after the target, or in the platform data).
pub(crate) fn activation_of_call(
    action_name: &str,
    parameter: &[OwnedVariant],
    platform_data: &HashMap<String, OwnedVariant>,
) -> Option<(ActionTarget, Option<String>)> {
    if action_name.strip_prefix("app.").unwrap_or(action_name) != APPLICATION_ACTION {
        return None;
    }
    let target = parameter.first().and_then(|value| string_of(value)).and_then(|text| decode_target(&text))?;
    let reply = parameter
        .iter()
        .skip(1)
        .find_map(|value| string_of(value))
        .or_else(|| ["reply", "text"].iter().find_map(|key| platform_data.get(*key).and_then(|value| string_of(value))));
    Some((target, reply))
}

/// The activations `ActivateAction` received (on a thread of the D-Bus library) that the UI
/// thread has not taken yet, and the condition `register` waits on for the launch activation.
static APPLICATION_ACTIVATIONS: Mutex<Vec<(ActionTarget, Option<String>)>> = Mutex::new(Vec::new());
static APPLICATION_ACTIVATION_ARRIVED: Condvar = Condvar::new();

ferroui_base::ferro_thread_local! {
    /// The state of the notifications of the UI thread, which the activations are delivered to.
    static CURRENT: RefCell<Weak<State>> = const { RefCell::new(Weak::new()) };
}

/// Delivers the activations the application received, on the UI thread.
fn deliver_application_activations() {
    let activations = std::mem::take(&mut *APPLICATION_ACTIVATIONS.lock().unwrap_or_else(PoisonError::into_inner));
    let Some(state) = CURRENT.with(|current| current.borrow().upgrade()) else { return };
    for (target, reply) in activations {
        state.deliver(target, reply);
    }
}

/// `org.freedesktop.Application` of the process: the notifications' activations through the
/// application.
struct ApplicationActivations;

#[zbus::interface(name = "org.freedesktop.Application")]
impl ApplicationActivations {
    fn activate(&self, _platform_data: HashMap<String, OwnedVariant>) {}

    fn open(&self, _uris: Vec<String>, _platform_data: HashMap<String, OwnedVariant>) {}

    fn activate_action(&self, action_name: String, parameter: Vec<OwnedVariant>, platform_data: HashMap<String, OwnedVariant>) {
        let Some(activation) = activation_of_call(&action_name, &parameter, &platform_data) else { return };
        APPLICATION_ACTIVATIONS.lock().unwrap_or_else(PoisonError::into_inner).push(activation);
        APPLICATION_ACTIVATION_ARRIVED.notify_all();
        Dispatcher::ui_thread().post(deliver_application_activations, DispatcherPriority::NORMAL);
    }
}

/// Owns the application ID on the bus and serves `org.freedesktop.Application`.
async fn serve_application(connection: &Connection, app_id: &str) -> zbus::Result<()> {
    connection.object_server().at(application_object_path(app_id), ApplicationActivations).await?;
    connection.request_name(app_id).await?;
    Ok(())
}

/// The state the services' signals and the queued calls share.
struct State {
    invoked: RefCell<Option<Rc<dyn Fn(AppNotificationActivatedEventArgs)>>>,
    shown: RefCell<Vec<Shown>>,
    next_sequence: Cell<u64>,
    /// The capabilities of the server: markup in the body, inline replies; read before the first
    /// notification.
    capabilities: Cell<Option<(bool, bool)>>,
    subscriptions: RefCell<Vec<Rc<dyn IDisposable>>>,
    /// Whether the notifications activate the application (`app.` actions): the process owns its
    /// application ID and serves `org.freedesktop.Application`.
    application_actions: Cell<bool>,
    /// The activation that started the process, until it is taken.
    launch_activation: RefCell<Option<AppNotificationActivatedEventArgs>>,
}

impl State {
    fn deliver(&self, target: ActionTarget, reply: Option<String>) {
        let Some(args) = activation_args(target, reply) else { return };
        let invoked = self.invoked.borrow().clone();
        if let Some(invoked) = invoked {
            invoked(args);
        }
    }

    fn content_of_server_id(&self, server_id: u32) -> Option<NotificationContent> {
        self.shown.borrow().iter().find(|shown| shown.server_id == Some(server_id)).map(|shown| shown.content.clone())
    }

    fn content_of_key(&self, key: &str) -> Option<NotificationContent> {
        self.shown.borrow().iter().find(|shown| shown.key == key).map(|shown| shown.content.clone())
    }
}

/// The activation of a target: `None` for a URI, which is opened instead.
fn activation_args(target: ActionTarget, reply: Option<String>) -> Option<AppNotificationActivatedEventArgs> {
    let (argument, user_input) = match target {
        ActionTarget::OpenUri(uri) => {
            open_uri(&uri);
            return None;
        }
        ActionTarget::Activate(argument) => (argument, HashMap::new()),
        ActionTarget::Reply { argument, input_id } => {
            let mut user_input = HashMap::new();
            if let Some(reply) = reply {
                user_input.insert(input_id, reply);
            }
            (argument, user_input)
        }
    };
    Some(AppNotificationActivatedEventArgs::new(argument, user_input))
}

fn open_uri(uri: &str) {
    use ferroui_base::platform::storage::file_io::BclLauncher;
    use ferroui_base::platform::storage::ILauncher;
    let Ok(url) = url::Url::parse(uri) else { return };
    let launch = BclLauncher::new().launch_uri_async(&url);
    drop(Dispatcher::ui_thread().spawn_local_with_priority(
        async move {
            launch.await;
        },
        DispatcherPriority::DEFAULT,
    ));
}

fn log_error(message: &str) {
    if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "DBUS") {
        logger.log(None, message);
    }
}

/// The system notifications of a FreeDesktop session, bound with the service locator by the X11
/// and Wayland platforms and made on first use.
pub struct DBusNotifications {
    connection: Option<Connection>,
    backend: Backend,
    queue: DBusCallQueue,
    state: Rc<State>,
}

impl DBusNotifications {
    /// The notifications over the default connection of the process.
    pub fn new() -> Rc<DBusNotifications> {
        Self::with_connection(DBusHelper::default_connection(), backend_of_process())
    }

    /// The notifications over a connection, through `backend`.
    pub(crate) fn with_connection(connection: Option<Connection>, backend: Backend) -> Rc<DBusNotifications> {
        Rc::new(DBusNotifications {
            connection,
            backend,
            queue: DBusCallQueue::new(|error: DBusCallError| {
                Box::pin(async move { log_error(&format!("A notification call failed: {error}")) })
            }),
            state: Rc::new(State {
                invoked: RefCell::new(None),
                shown: RefCell::new(Vec::new()),
                next_sequence: Cell::new(1),
                capabilities: Cell::new(None),
                subscriptions: RefCell::new(Vec::new()),
                application_actions: Cell::new(false),
                launch_activation: RefCell::new(None),
            }),
        })
    }

    fn connection(&self) -> Result<Connection, AppNotificationError> {
        self.connection.clone().ok_or(AppNotificationError::NotSupported)
    }

    async fn portal(connection: &Connection) -> zbus::Result<PortalNotificationProxy<'static>> {
        PortalNotificationProxy::builder(connection)
            .destination(PORTAL_NAME)
            .path(PORTAL_PATH)
            .cache_properties(CacheProperties::No)
            .build()
            .await
    }

    async fn server(connection: &Connection) -> zbus::Result<NotificationsProxy<'static>> {
        NotificationsProxy::builder(connection)
            .destination(SERVER_NAME)
            .path(SERVER_PATH)
            .cache_properties(CacheProperties::No)
            .build()
            .await
    }

    /// Owns the application ID and serves `org.freedesktop.Application`, so that the notifications
    /// shown from now on activate the application. A process that D-Bus activation started does
    /// it at once and waits (up to `LAUNCH_ACTIVATION_TIMEOUT`, while the D-Bus library's own
    /// thread receives the call) for the activation it was started with, the launch activation.
    fn serve_application(&self, connection: Connection, app_id: String) {
        if started_by_bus() {
            match zbus::block_on(serve_application(&connection, &app_id)) {
                Ok(()) => {
                    self.state.application_actions.set(true);
                    let mut activations = APPLICATION_ACTIVATIONS.lock().unwrap_or_else(PoisonError::into_inner);
                    if activations.is_empty() {
                        activations = APPLICATION_ACTIVATION_ARRIVED
                            .wait_timeout_while(activations, LAUNCH_ACTIVATION_TIMEOUT, |activations| activations.is_empty())
                            .map(|(activations, _)| activations)
                            .unwrap_or_else(|error| error.into_inner().0);
                    }
                    if !activations.is_empty() {
                        let (target, reply) = activations.remove(0);
                        *self.state.launch_activation.borrow_mut() = activation_args(target, reply);
                    }
                }
                Err(error) => log_error(&format!("The application ID {app_id} could not be served: {error}")),
            }
            return;
        }
        let state = Rc::downgrade(&self.state);
        drop(Dispatcher::ui_thread().spawn_local_with_priority(
            async move {
                match serve_application(&connection, &app_id).await {
                    Ok(()) => {
                        if let Some(state) = state.upgrade() {
                            state.application_actions.set(true);
                        }
                    }
                    Err(error) => log_error(&format!("The application ID {app_id} could not be served: {error}")),
                }
            },
            DispatcherPriority::DEFAULT,
        ));
    }

    /// Subscribes to the signals of the service; the subscriptions hold the state weakly.
    fn subscribe(&self, connection: Connection) {
        let state = Rc::downgrade(&self.state);
        let backend = self.backend;
        drop(Dispatcher::ui_thread().spawn_local_with_priority(
            async move {
                let mut subscriptions: Vec<Rc<dyn IDisposable>> = Vec::new();
                match backend {
                    Backend::Portal => {
                        let Ok(portal) = Self::portal(&connection).await else { return };
                        if let Ok(stream) = portal.receive_action_invoked().await {
                            let state = state.clone();
                            subscriptions.push(watch_stream(stream, move |signal| {
                                let (Some(state), Ok(args)) = (state.upgrade(), signal.args()) else { return };
                                let Some(content) = state.content_of_key(args.id()) else { return };
                                let Some(target) = target_of(&content, args.action()) else { return };
                                state.deliver(target, portal_reply(args.parameter()));
                            }));
                        }
                    }
                    Backend::Server => {
                        let Ok(server) = Self::server(&connection).await else { return };
                        if let Ok(stream) = server.receive_action_invoked().await {
                            let state = state.clone();
                            subscriptions.push(watch_stream(stream, move |signal| {
                                let (Some(state), Ok(args)) = (state.upgrade(), signal.args()) else { return };
                                // A reply arrives as `NotificationReplied`.
                                if *args.action_key() == SERVER_REPLY_ACTION {
                                    return;
                                }
                                let Some(content) = state.content_of_server_id(*args.id()) else { return };
                                let Some(target) = target_of(&content, args.action_key()) else { return };
                                state.deliver(target, None);
                            }));
                        }
                        if let Ok(stream) = server.receive_notification_replied().await {
                            let state = state.clone();
                            subscriptions.push(watch_stream(stream, move |signal| {
                                let (Some(state), Ok(args)) = (state.upgrade(), signal.args()) else { return };
                                let Some(content) = state.content_of_server_id(*args.id()) else { return };
                                let Some(target) = target_of(&content, SERVER_REPLY_ACTION) else { return };
                                state.deliver(target, Some(args.text().to_string()));
                            }));
                        }
                        if let Ok(stream) = server.receive_notification_closed().await {
                            let state = state.clone();
                            subscriptions.push(watch_stream(stream, move |signal| {
                                let (Some(state), Ok(args)) = (state.upgrade(), signal.args()) else { return };
                                let id = *args.id();
                                state.shown.borrow_mut().retain(|shown| shown.server_id != Some(id));
                            }));
                        }
                    }
                }
                match state.upgrade() {
                    Some(state) => state.subscriptions.borrow_mut().extend(subscriptions),
                    None => subscriptions.iter().for_each(|subscription| subscription.dispose()),
                }
            },
            DispatcherPriority::DEFAULT,
        ));
    }

    fn unsubscribe(&self) {
        let subscriptions = std::mem::take(&mut *self.state.subscriptions.borrow_mut());
        for subscription in subscriptions {
            subscription.dispose();
        }
    }

    /// Queues the call that shows the notification of `sequence`.
    fn queue_show(&self, connection: Connection, sequence: u64, replaces: Option<u32>) {
        let state: Weak<State> = Rc::downgrade(&self.state);
        match self.backend {
            Backend::Portal => self.queue.enqueue(move || async move {
                let Some(state) = state.upgrade() else { return Ok(()) };
                let Some(shown) = find(&state, sequence) else { return Ok(()) };
                let application_actions = state.application_actions.get();
                let portal = Self::portal(&connection).await?;
                let icon = shown.content.icon_path.as_deref().or(shown.content.image_path.as_deref()).and_then(read_icon);
                let notification = portal_notification_with(&shown.content, icon.as_deref(), application_actions);
                portal.add_notification(&shown.key, notification).await?;
                Ok(())
            }),
            Backend::Server => self.queue.enqueue(move || async move {
                let Some(state) = state.upgrade() else { return Ok(()) };
                let Some(shown) = find(&state, sequence) else { return Ok(()) };
                let server = Self::server(&connection).await?;
                let (markup, inline_reply) = match state.capabilities.get() {
                    Some(capabilities) => capabilities,
                    None => {
                        let capabilities = server.get_capabilities().await.unwrap_or_default();
                        let has = |name: &str| capabilities.iter().any(|capability| capability == name);
                        let read = (has("body-markup"), has("inline-reply"));
                        state.capabilities.set(Some(read));
                        read
                    }
                };
                let content = &shown.content;
                let actions = server_actions(content, inline_reply);
                let actions: Vec<&str> = actions.iter().map(String::as_str).collect();
                let id = server
                    .notify(
                        &application_name(),
                        replaces.unwrap_or(0),
                        content.icon_path.as_deref().unwrap_or_default(),
                        &content.summary,
                        &server_body(&content.body, markup),
                        &actions,
                        server_hints(content, inline_reply),
                        if content.resident { 0 } else { -1 },
                    )
                    .await?;
                if let Some(shown) = state.shown.borrow_mut().iter_mut().find(|shown| shown.sequence == sequence) {
                    shown.server_id = Some(id);
                }
                Ok(())
            }),
        }
    }

    /// Queues the call that removes the notification of `sequence`, and forgets it.
    fn queue_remove(&self, connection: Connection, sequence: u64) {
        let state: Weak<State> = Rc::downgrade(&self.state);
        let backend = self.backend;
        self.queue.enqueue(move || async move {
            let Some(state) = state.upgrade() else { return Ok(()) };
            let removed = {
                let mut shown = state.shown.borrow_mut();
                let index = shown.iter().position(|shown| shown.sequence == sequence);
                index.map(|index| shown.remove(index))
            };
            let Some(removed) = removed else { return Ok(()) };
            match backend {
                Backend::Portal => Self::portal(&connection).await?.remove_notification(&removed.key).await?,
                Backend::Server => {
                    if let Some(server_id) = removed.server_id {
                        Self::server(&connection).await?.close_notification(server_id).await?;
                    }
                }
            }
            Ok(())
        });
    }
}

fn find(state: &State, sequence: u64) -> Option<Shown> {
    state.shown.borrow().iter().find(|shown| shown.sequence == sequence).cloned()
}

/// The name the server shows for the application: the application's name, else the executable's.
fn application_name() -> String {
    ferroui_controls::Application::current()
        .and_then(|application| application.name())
        .filter(|name| !name.trim().is_empty())
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|path| path.file_stem().and_then(|stem| stem.to_str()).map(str::to_owned))
        })
        .unwrap_or_default()
}

/// The bytes of an icon or image file for the portal, which takes no path from a sandbox; at most
/// 4 MiB.
fn read_icon(path: &str) -> Option<Vec<u8>> {
    const LIMIT: u64 = 4 * 1024 * 1024;
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > LIMIT {
        return None;
    }
    std::fs::read(path).ok()
}

/// The reply text of a portal activation: a string after the target, where the portal gives one.
fn portal_reply(parameter: &[OwnedVariant]) -> Option<String> {
    parameter.iter().skip(1).find_map(|value| String::try_from(value.try_clone().ok()?).ok())
}

/// The `a{sv}` of `AddNotification`, with actions the portal reports with `ActionInvoked`.
pub(crate) fn portal_notification<'a>(content: &'a NotificationContent, icon: Option<&'a [u8]>) -> HashMap<&'static str, Variant<'a>> {
    portal_notification_with(content, icon, false)
}

/// The `a{sv}` of `AddNotification`; with `application_actions` the body and the buttons are
/// `app.` actions whose targets carry the activation, which the portal delivers with
/// `ActivateAction` also to an application that is not running.
pub(crate) fn portal_notification_with<'a>(
    content: &'a NotificationContent,
    icon: Option<&'a [u8]>,
    application_actions: bool,
) -> HashMap<&'static str, Variant<'a>> {
    let mut notification: HashMap<&'static str, Variant<'a>> = HashMap::new();
    notification.insert("title", Variant::from(content.summary.as_str()));
    if !content.body.is_empty() {
        notification.insert("body", Variant::from(content.body.as_str()));
    }
    notification.insert("priority", Variant::from(content.priority));
    if application_actions {
        notification.insert("default-action", Variant::from(format!("app.{APPLICATION_ACTION}")));
        notification.insert(
            "default-action-target",
            Variant::from(encode_target(&ActionTarget::Activate(content.default_argument.clone()))),
        );
    } else {
        notification.insert("default-action", Variant::from(PORTAL_DEFAULT_ACTION));
    }
    if let Some(icon) = icon {
        notification.insert("icon", Variant::from(zbus::Structure::from(("bytes", Variant::from(icon.to_vec())))));
    }
    if !content.actions.is_empty() {
        let buttons: Vec<HashMap<&'static str, Variant<'a>>> = content
            .actions
            .iter()
            .map(|action| {
                let mut button: HashMap<&'static str, Variant<'a>> = HashMap::new();
                button.insert("label", Variant::from(action.label.as_str()));
                if application_actions {
                    button.insert("action", Variant::from(format!("app.{APPLICATION_ACTION}")));
                    button.insert("target", Variant::from(encode_target(&action.target)));
                } else {
                    button.insert("action", Variant::from(action.name.as_str()));
                }
                if matches!(action.target, ActionTarget::Reply { .. }) {
                    // Version 2 of the portal: a button that asks for a reply.
                    button.insert("purpose", Variant::from("im.reply-with-text"));
                }
                button
            })
            .collect();
        notification.insert("buttons", Variant::from(buttons));
    }
    if content.muted {
        notification.insert("sound", Variant::from("silent"));
    }
    notification
}

/// The hints of `Notify`.
pub(crate) fn server_hints(content: &NotificationContent, inline_reply: bool) -> HashMap<&'static str, Variant<'_>> {
    let mut hints: HashMap<&'static str, Variant<'_>> = HashMap::new();
    hints.insert("urgency", Variant::from(content.urgency));
    if let Some(image) = &content.image_path {
        hints.insert("image-path", Variant::from(image.as_str()));
    }
    if content.muted {
        hints.insert("suppress-sound", Variant::from(true));
    }
    if content.resident {
        hints.insert("resident", Variant::from(true));
    }
    if inline_reply {
        if let Some(place_holder) = content
            .actions
            .iter()
            .find(|action| matches!(action.target, ActionTarget::Reply { .. }))
            .and_then(|action| action.place_holder.as_deref())
        {
            hints.insert("x-kde-reply-placeholder-text", Variant::from(place_holder));
        }
    }
    hints
}

impl INotificationImpl for DBusNotifications {
    fn register(&self, invoked: Rc<dyn Fn(AppNotificationActivatedEventArgs)>) -> Result<(), AppNotificationError> {
        let connection = self.connection()?;
        let was_registered = self.state.invoked.replace(Some(invoked)).is_some();
        if !was_registered {
            CURRENT.with(|current| *current.borrow_mut() = Rc::downgrade(&self.state));
            if self.backend == Backend::Portal {
                if let Some(app_id) = application_id() {
                    self.serve_application(connection.clone(), app_id);
                }
            }
            self.subscribe(connection);
        }
        Ok(())
    }

    fn unregister(&self) {
        self.state.invoked.replace(None);
        self.unsubscribe();
    }

    fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
        // In a Flatpak started by D-Bus activation, the `ActivateAction` call `register` waited
        // for. Outside a sandbox the notification server starts an application that is not
        // running through its desktop file, without the activation.
        self.state.launch_activation.borrow_mut().take()
    }

    fn setting(&self) -> AppNotificationSetting {
        if self.connection.is_some() {
            AppNotificationSetting::Enabled
        } else {
            AppNotificationSetting::Unsupported
        }
    }

    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
        // The desktop asks nothing; the user turns notifications off in its settings.
        Box::pin(std::future::ready(self.connection.is_some()))
    }

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        let connection = self.connection()?;
        let key = notification_key(notification.id(), notification.tag(), notification.group());
        let sequence = self.state.next_sequence.get();
        self.state.next_sequence.set(sequence + 1);
        let replaces = {
            let mut shown = self.state.shown.borrow_mut();
            // A notification with the tag and group of one that is shown replaces it.
            let replaced = shown.iter().position(|shown| shown.key == key).map(|index| shown.remove(index));
            shown.push(Shown {
                sequence,
                id: notification.id(),
                tag: notification.tag().map(str::to_owned),
                group: notification.group().map(str::to_owned),
                key,
                server_id: None,
                content: content_of(notification),
            });
            replaced.and_then(|replaced| replaced.server_id)
        };
        self.queue_show(connection, sequence, replaces);
        Ok(())
    }

    fn remove(&self, removal: AppNotificationRemoval) -> Result<(), AppNotificationError> {
        let connection = self.connection()?;
        let sequences: Vec<u64> = self
            .state
            .shown
            .borrow()
            .iter()
            .filter(|shown| removal_applies(&removal, shown))
            .map(|shown| shown.sequence)
            .collect();
        for sequence in sequences {
            self.queue_remove(connection.clone(), sequence);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "dbus_notifications_tests.rs"]
mod tests;
