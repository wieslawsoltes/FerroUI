//! `AppNotificationManager` (Windows App SDK `Microsoft.Windows.AppNotifications`): system
//! notifications of the application, through the notification service of the platform
//! (`INotificationImpl`).

use super::app_notification::parse_arguments;
use super::AppNotification;
use crate::platform::{AppNotificationRemoval, INotificationImpl};
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{FerroLocator, LocatorExtensions};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::rc::{Rc, Weak};

/// Whether the application may show notifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppNotificationSetting {
    Enabled,
    /// Turned off for this application in the settings of the system.
    DisabledForApplication,
    /// Turned off for every application by the user, or the user declined the permission.
    DisabledForUser,
    /// Turned off by a policy of the organization.
    DisabledByGroupPolicy,
    /// Turned off by the manifest of the application.
    DisabledByManifest,
    /// The user has not been asked yet; `AppNotificationManager::request_permission` asks.
    NotDetermined,
    /// The platform has no notification service.
    Unsupported,
}

/// Why a notification operation failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppNotificationError {
    /// The platform has no notification service.
    NotSupported,
    /// The notification was shown before; build a new one to show it again.
    AlreadyShown,
    /// The notification has more of `what` than a notification holds.
    TooMany { what: &'static str, limit: usize },
    /// The platform refused, with its message.
    Platform(String),
}

impl fmt::Display for AppNotificationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSupported => f.write_str("The platform has no notification service."),
            Self::AlreadyShown => f.write_str("The notification was shown before."),
            Self::TooMany { what, limit } => write!(f, "A notification has at most {limit} {what}."),
            Self::Platform(message) => write!(f, "The platform refused the notification: {message}"),
        }
    }
}

impl std::error::Error for AppNotificationError {}

/// The activation of a notification or of one of its buttons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppNotificationActivatedEventArgs {
    argument: String,
    arguments: HashMap<String, String>,
    user_input: HashMap<String, String>,
}

impl AppNotificationActivatedEventArgs {
    /// The activation with the encoded arguments of what was activated (`AppNotification::argument`
    /// or `AppNotificationButton::argument`) and the text of the text boxes by their id; created by
    /// the platform.
    pub fn new(argument: impl Into<String>, user_input: HashMap<String, String>) -> Self {
        let argument = argument.into();
        let arguments = parse_arguments(&argument);
        Self { argument, arguments, user_input }
    }

    /// The arguments as one encoded string (`key=value;key=value`).
    pub fn argument(&self) -> &str {
        &self.argument
    }

    /// The arguments by key.
    pub fn arguments(&self) -> &HashMap<String, String> {
        &self.arguments
    }

    /// The text the user entered, by the id of its text box.
    pub fn user_input(&self) -> &HashMap<String, String> {
        &self.user_input
    }
}

type InvokedHandler = dyn Fn(&AppNotificationActivatedEventArgs);

thread_local! {
    static DEFAULT: OnceCell<Rc<AppNotificationManager>> = const { OnceCell::new() };
}

/// Shows the system notifications of the application and delivers their activations.
///
/// Notifications belong to the application, not to a window: the manager uses the notification
/// service of the platform (`INotificationImpl`), an application-wide service created on first
/// use. Where the platform has none, `is_supported` is `false`, `show` fails with
/// `AppNotificationError::NotSupported` and `request_permission` resolves to `false`; the
/// in-app notifications (`WindowNotificationManager`) are unchanged and stay the choice for
/// messages that belong to a window.
///
/// Subscribe to `notification_invoked` before `register`: `register` delivers the activation of
/// the notification that started the application, as the Windows App SDK does.
pub struct AppNotificationManager {
    this: Weak<AppNotificationManager>,
    registered: RefCell<Option<Rc<dyn INotificationImpl>>>,
    launch_activation: RefCell<Option<AppNotificationActivatedEventArgs>>,
    notification_invoked: HandlerList<InvokedHandler>,
    next_id: Cell<u32>,
}

impl AppNotificationManager {
    /// The manager of the application (Windows App SDK `AppNotificationManager.Default`), created
    /// on first use on the UI thread.
    pub fn default() -> Rc<AppNotificationManager> {
        DEFAULT.with(|cell| cell.get_or_init(Self::new).clone())
    }

    pub(super) fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            registered: RefCell::new(None),
            launch_activation: RefCell::new(None),
            notification_invoked: HandlerList::new(),
            next_id: Cell::new(1),
        })
    }

    /// The notification service of the platform: the registered one, or the one of the service
    /// locator.
    fn platform(&self) -> Option<Rc<dyn INotificationImpl>> {
        if let Some(platform) = self.registered.borrow().as_ref() {
            return Some(platform.clone());
        }
        FerroLocator::current().get_service::<dyn INotificationImpl>()
    }

    /// Whether the platform has a notification service.
    pub fn is_supported(&self) -> bool {
        self.platform().is_some()
    }

    /// Whether the application may show notifications now.
    pub fn setting(&self) -> AppNotificationSetting {
        self.platform().map_or(AppNotificationSetting::Unsupported, |platform| platform.setting())
    }

    /// Whether `register` was called (and not `unregister`).
    pub fn is_registered(&self) -> bool {
        self.registered.borrow().is_some()
    }

    /// Starts delivering activations to `notification_invoked`, first the one that started the
    /// application, when a notification did. Registering again does nothing.
    pub fn register(&self) -> Result<(), AppNotificationError> {
        if self.is_registered() {
            return Ok(());
        }
        let platform = FerroLocator::current()
            .get_service::<dyn INotificationImpl>()
            .ok_or(AppNotificationError::NotSupported)?;
        let this = self.this.clone();
        platform.register(Rc::new(move |args| {
            if let Some(this) = this.upgrade() {
                this.raise_notification_invoked(&args);
            }
        }))?;
        *self.registered.borrow_mut() = Some(platform.clone());
        if let Some(args) = platform.take_launch_activation() {
            *self.launch_activation.borrow_mut() = Some(args.clone());
            self.raise_notification_invoked(&args);
        }
        Ok(())
    }

    /// Stops delivering activations; the notifications that are shown stay.
    pub fn unregister(&self) {
        let platform = self.registered.borrow_mut().take();
        if let Some(platform) = platform {
            platform.unregister();
        }
    }

    /// Stops delivering activations and removes what `register` set up with the platform.
    pub fn unregister_all(&self) {
        let registered = self.registered.borrow_mut().take();
        let platform = registered.or_else(|| self.platform());
        if let Some(platform) = platform {
            platform.unregister_all();
        }
    }

    /// The activation that started the application, when a notification or one of its buttons
    /// started it; known after `register`.
    pub fn launch_activated_event_args(&self) -> Option<AppNotificationActivatedEventArgs> {
        self.launch_activation.borrow().clone()
    }

    /// Asks the user for permission to show notifications where the platform asks (Android 13
    /// and later, iOS, macOS, the browser); resolves to whether the application may show them.
    /// Resolves to `false` where the platform has no notification service.
    pub fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
        match self.platform() {
            Some(platform) => platform.request_permission(),
            None => Box::pin(std::future::ready(false)),
        }
    }

    /// Shows the notification and assigns its `id`.
    pub fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        if notification.id() != 0 {
            return Err(AppNotificationError::AlreadyShown);
        }
        let platform = self.platform().ok_or(AppNotificationError::NotSupported)?;
        let id = self.next_id.get();
        self.next_id.set(id.checked_add(1).unwrap_or(1));
        notification.id.set(id);
        if let Err(error) = platform.show(notification) {
            notification.id.set(0);
            return Err(error);
        }
        Ok(())
    }

    /// Removes the notification with the identifier `id`.
    pub fn remove_by_id(&self, id: u32) -> Result<(), AppNotificationError> {
        self.remove(AppNotificationRemoval::Id(id))
    }

    /// Removes the notifications with the tag `tag`.
    pub fn remove_by_tag(&self, tag: &str) -> Result<(), AppNotificationError> {
        self.remove(AppNotificationRemoval::Tag(tag.to_owned()))
    }

    /// Removes the notifications with the tag `tag` in the group `group`.
    pub fn remove_by_tag_and_group(&self, tag: &str, group: &str) -> Result<(), AppNotificationError> {
        self.remove(AppNotificationRemoval::TagAndGroup { tag: tag.to_owned(), group: group.to_owned() })
    }

    /// Removes the notifications of the group `group`.
    pub fn remove_by_group(&self, group: &str) -> Result<(), AppNotificationError> {
        self.remove(AppNotificationRemoval::Group(group.to_owned()))
    }

    /// Removes every notification of the application.
    pub fn remove_all(&self) -> Result<(), AppNotificationError> {
        self.remove(AppNotificationRemoval::All)
    }

    fn remove(&self, removal: AppNotificationRemoval) -> Result<(), AppNotificationError> {
        self.platform().ok_or(AppNotificationError::NotSupported)?.remove(removal)
    }

    /// Raised on the UI thread when the user activates a notification of the application or one
    /// of its buttons. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the application.
    pub fn notification_invoked(&self, handler: impl Fn(&AppNotificationActivatedEventArgs) + 'static) -> Subscription {
        let token = self.notification_invoked.add(Rc::new(handler));
        let this = self.this.clone();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = this.upgrade() {
                this.notification_invoked.remove(token);
            }
        }))
    }

    fn raise_notification_invoked(&self, args: &AppNotificationActivatedEventArgs) {
        let handlers = self.notification_invoked.snapshot();
        for (_, handler) in handlers.iter() {
            handler(args);
        }
    }
}
