//! The manager of the notifications of the application (`AppNotificationManager`) and the
//! contract of the platforms (`IAppNotificationManagerImpl`).

use super::app_notification::{parse_arguments, AppNotification};
use super::app_notification_channel::AppNotificationChannel;
use ferroui_platform_core::{Disposable, Subscription};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

/// Why a notification was not shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppNotificationError {
    /// The platform has no notification service, or the application did not register one.
    NotSupported,
    /// The user or a policy does not allow the application's notifications.
    Disabled,
    /// The notification service of the platform refused the notification.
    Failed(String),
}

impl fmt::Display for AppNotificationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSupported => f.write_str("notifications are not supported"),
            Self::Disabled => f.write_str("notifications are disabled for the application"),
            Self::Failed(reason) => write!(f, "the notification was not shown: {reason}"),
        }
    }
}

impl std::error::Error for AppNotificationError {}

/// Whether the application may show notifications now (`AppNotificationSetting`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppNotificationSetting {
    /// The application may show notifications.
    Enabled,
    /// The user turned the notifications of this application off.
    DisabledForApplication,
    /// The user turned the notifications of every application off, or declined the permission.
    DisabledForUser,
    /// A policy of the organization turned notifications off.
    DisabledByGroupPolicy,
    /// The manifest of the application does not allow notifications.
    DisabledByManifest,
    /// The user has not been asked yet: [`AppNotificationManager::request_permission`] asks.
    /// Not in the Windows App SDK, whose platform does not ask.
    NotDetermined,
    /// The platform has no notification service, or the application did not register one.
    Unsupported,
}

/// What the application is given when the user clicks a notification or one of its buttons
/// (`AppNotificationActivatedEventArgs`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppNotificationActivatedEventArgs {
    argument: String,
    user_input: BTreeMap<String, String>,
    completion: Completion,
}

/// What the platform waits for after a click (see
/// [`AppNotificationActivatedEventArgs::get_deferral`]). Two activations are equal when what was
/// clicked is.
#[derive(Clone, Default)]
struct Completion(Option<Arc<CompletionGuard>>);

/// Tells the platform that the activation was handled, when the last one that holds it goes.
struct CompletionGuard(Mutex<Option<Box<dyn FnOnce() + Send>>>);

impl Drop for CompletionGuard {
    fn drop(&mut self) {
        if let Some(completed) = self.0.get_mut().unwrap_or_else(PoisonError::into_inner).take() {
            completed();
        }
    }
}

impl fmt::Debug for Completion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_some() { "awaited" } else { "none" })
    }
}

impl PartialEq for Completion {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for Completion {}

/// Keeps the application running for the work a click started (`Deferral` of Windows): until
/// [`complete`](Self::complete), or until it is dropped.
#[derive(Debug)]
pub struct AppNotificationDeferral {
    completion: Completion,
}

impl AppNotificationDeferral {
    /// The work is done (`Complete`).
    pub fn complete(self) {
        drop(self.completion);
    }
}

impl AppNotificationActivatedEventArgs {
    /// The arguments string of what was clicked (the notification's or the button's) and what the
    /// user entered in the notification's inputs, by the ids of the inputs.
    pub fn new(argument: impl Into<String>, user_input: BTreeMap<String, String>) -> Self {
        Self { argument: argument.into(), user_input, completion: Completion::default() }
    }

    /// Calls `completed` once, when the activation was handled: the handlers returned, and every
    /// [deferral](Self::get_deferral) they took is complete. For a platform that lets the
    /// application run only until then.
    pub fn with_completion(mut self, completed: impl FnOnce() + Send + 'static) -> Self {
        self.completion = Completion(Some(Arc::new(CompletionGuard(Mutex::new(Some(Box::new(completed)))))));
        self
    }

    /// Asks the platform to let the application run until the deferral is complete
    /// (`GetDeferral`): a click that does not bring the application to the front
    /// ([`AppNotificationActivationType::Background`](super::AppNotificationActivationType::Background))
    /// gives it time only until its handler returns, on iOS and Android. Take it in the handler,
    /// and complete it when the work the click started is done, within the seconds those platforms
    /// allow.
    pub fn get_deferral(&self) -> AppNotificationDeferral {
        AppNotificationDeferral { completion: self.completion.clone() }
    }

    /// The arguments string of what was clicked (`Argument`).
    pub fn argument(&self) -> &str {
        &self.argument
    }

    /// The arguments of what was clicked, unescaped, in their order (`Arguments`).
    pub fn arguments(&self) -> Vec<(String, String)> {
        parse_arguments(&self.argument)
    }

    /// What the user entered in the inputs, by their ids (`UserInput`).
    pub fn user_input(&self) -> &BTreeMap<String, String> {
        &self.user_input
    }
}

/// The notification service of a platform.
///
/// Every method is called on the UI thread. The manager gives a notification its id before it
/// calls [`show`](Self::show); a platform that has ids of its own maps them. A platform reports a
/// click on a notification with [`AppNotificationManager::raise_notification_invoked`], on the UI
/// thread.
pub trait IAppNotificationManagerImpl {
    /// Whether the platform can show notifications for this application: `false`, for example,
    /// for an application without the bundle or the identity the platform's service needs.
    fn is_supported(&self) -> bool;

    /// Asks the user to allow the application's notifications where the platform asks, and
    /// starts reporting clicks (`Register`).
    fn register(&self);

    /// Registers the application with `display_name` and the icon at `icon_uri` where the
    /// platform needs an application to register itself, then does what
    /// [`register`](Self::register) does (`Register(String, Uri)`).
    ///
    /// The default is for a platform whose applications have the name and icon of their bundle,
    /// package or manifest: it ignores the two, registers when the platform can show
    /// notifications, and fails with `NotSupported` when it cannot.
    fn register_with(&self, display_name: &str, icon_uri: Option<&str>) -> Result<(), AppNotificationError> {
        let _ = (display_name, icon_uri);
        if !self.is_supported() {
            return Err(AppNotificationError::NotSupported);
        }
        self.register();
        Ok(())
    }

    /// Stops reporting clicks (`Unregister`).
    fn unregister(&self) {}

    /// Shows `notification`, or replaces the shown notification with its tag and group.
    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError>;

    /// Removes the shown notification with `id`.
    fn remove_by_id(&self, id: u32);

    /// Removes the shown notifications with `tag`, in `group` when it is given.
    fn remove_by_tag(&self, tag: &str, group: Option<&str>);

    /// Removes the shown notifications of `group`.
    fn remove_by_group(&self, group: &str);

    /// Removes every shown notification of the application.
    fn remove_all(&self);

    /// Makes `channel`, or gives the one with its id its name and description, where the platform
    /// has channels; the default is for one that has none (`CreateNotificationChannel` of
    /// Android).
    fn create_channel(&self, channel: &AppNotificationChannel) {
        let _ = channel;
    }

    /// Removes the channel `id`, where the platform has channels (`DeleteNotificationChannel` of
    /// Android).
    fn delete_channel(&self, id: &str) {
        let _ = id;
    }

    /// Stops reporting clicks and removes what [`register`](Self::register) and
    /// [`register_with`](Self::register_with) set up with the platform for the application, such
    /// as a notification channel or an activator (`UnregisterAll`).
    fn unregister_all(&self) {
        self.unregister();
    }

    /// Whether the application may show notifications now (`Setting`).
    fn setting(&self) -> AppNotificationSetting {
        if self.is_supported() {
            AppNotificationSetting::Enabled
        } else {
            AppNotificationSetting::Unsupported
        }
    }

    /// Asks the user for permission to show notifications where the platform asks; resolves to
    /// whether the application may show them. A platform that does not ask resolves at once.
    fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
        Box::pin(std::future::ready(self.setting() == AppNotificationSetting::Enabled))
    }

    /// The click on a notification that started the application, given once: the manager takes
    /// it in [`AppNotificationManager::register`] and reports it to the handlers of
    /// `NotificationInvoked`. A platform whose clicks start the application keeps it until then.
    fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
        None
    }
}

/// The notification service the application registered, or `None` (the platform has none, or
/// the application did not ask for it).
pub fn app_notification_manager_impl() -> Option<Rc<dyn IAppNotificationManagerImpl>> {
    FerroLocator::current().get_service::<dyn IAppNotificationManagerImpl>()
}

/// Registers `service` as the notification service of the application.
pub fn register_app_notification_manager_impl(service: Rc<dyn IAppNotificationManagerImpl>) {
    FerroLocator::current_mutable()
        .bind::<dyn IAppNotificationManagerImpl>()
        .to_constant(service);
}

type InvokedHandler = Rc<dyn Fn(&AppNotificationActivatedEventArgs)>;

ferroui_platform_core::ferro_thread_local! {
    /// The id the next notification is given.
    static NEXT_ID: Cell<u32> = const { Cell::new(1) };
    /// The handlers of `NotificationInvoked`, with the keys of their subscriptions.
    static INVOKED: RefCell<Vec<(u64, InvokedHandler)>> = const { RefCell::new(Vec::new()) };
    static NEXT_HANDLER: Cell<u64> = const { Cell::new(0) };
    /// The click that started the application, once `register` took it from the platform.
    static LAUNCH_ACTIVATION: RefCell<Option<AppNotificationActivatedEventArgs>> = const { RefCell::new(None) };
}

/// The notifications of the application (`AppNotificationManager.Default`): shows them through
/// the notification service the application registered, and reports clicks on them.
///
/// ```no_run
/// use ferroui_windowing_contracts::platform::notifications::{AppNotificationBuilder, AppNotificationManager};
///
/// if AppNotificationManager::is_supported() {
///     let manager = AppNotificationManager::default();
///     manager.register();
///     let mut notification = AppNotificationBuilder::new()
///         .add_text("Download finished")
///         .add_text("report.pdf is in your Downloads folder.")
///         .add_argument("action", "open")
///         .build_notification();
///     manager.show(&mut notification).ok();
/// }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AppNotificationManager;

impl AppNotificationManager {
    /// Whether notifications can be shown (`IsSupported`): the application registered the
    /// notification service of a platform that can show them.
    pub fn is_supported() -> bool {
        app_notification_manager_impl().is_some_and(|service| service.is_supported())
    }

    /// Asks the user to allow the notifications where the platform asks, and starts reporting
    /// clicks (`Register`). Nothing happens when notifications are not supported.
    ///
    /// When a click on a notification started the application, its handlers of
    /// [`notification_invoked`](Self::notification_invoked) are called with it here, and
    /// [`launch_activated_event_args`](Self::launch_activated_event_args) keeps it: subscribe
    /// before registering. An application without an identity of its own on the platform (an
    /// unpackaged Windows application) calls [`register_with`](Self::register_with) instead.
    pub fn register(&self) {
        if let Some(service) = supported() {
            service.register();
            raise_launch_activation(service.as_ref());
        }
    }

    /// Registers an application that has no identity on the platform with `display_name` and
    /// the icon at `icon_uri`, then does what [`register`](Self::register) does
    /// (`Register(String, Uri)`, the overload of the Windows App SDK for an unpackaged
    /// application). Call it in every run, in place of `register`, before the first window is
    /// shown.
    ///
    /// On Windows an unpackaged application without an application user model id of its own is
    /// given one, which is registered for the current user with the name, the icon (the
    /// executable's when `icon_uri` is `None`) and an activator that starts the application from
    /// a notification and reports the text typed into its inputs; a packaged application keeps
    /// the identity of its package (see the Windows platform crate). The other platforms take
    /// the name and icon from the bundle, package or manifest of the application: they ignore the
    /// two and do what `register` does. Fails with `NotSupported` where notifications are not
    /// supported, and with `Failed` when the platform refuses the registration.
    pub fn register_with(&self, display_name: &str, icon_uri: Option<&str>) -> Result<(), AppNotificationError> {
        let service = app_notification_manager_impl().ok_or(AppNotificationError::NotSupported)?;
        service.register_with(display_name, icon_uri)?;
        raise_launch_activation(service.as_ref());
        Ok(())
    }

    /// Stops reporting clicks (`Unregister`).
    pub fn unregister(&self) {
        if let Some(service) = supported() {
            service.unregister();
        }
    }

    /// Stops reporting clicks and removes what [`register`](Self::register) and
    /// [`register_with`](Self::register_with) set up with the platform, such as a notification
    /// channel or an activator (`UnregisterAll`): for an application that is uninstalled or stops
    /// using notifications.
    pub fn unregister_all(&self) {
        if let Some(service) = app_notification_manager_impl() {
            service.unregister_all();
        }
    }

    /// Makes `channel` where the platform has channels (Android: `CreateNotificationChannel`),
    /// for the notifications that name it; nothing happens elsewhere. Call it in every run, before
    /// the first notification of the channel: for a channel that is there it updates the name and
    /// the description and keeps the settings of the user.
    pub fn create_channel(&self, channel: &AppNotificationChannel) {
        if let Some(service) = supported() {
            service.create_channel(channel);
        }
    }

    /// Removes the channel `id` with its notifications (Android: `DeleteNotificationChannel`):
    /// for a kind of notifications the application does not have any more.
    pub fn delete_channel(&self, id: &str) {
        if let Some(service) = supported() {
            service.delete_channel(id);
        }
    }

    /// Whether the application may show notifications now (`Setting`).
    pub fn setting(&self) -> AppNotificationSetting {
        app_notification_manager_impl().map_or(AppNotificationSetting::Unsupported, |service| service.setting())
    }

    /// Asks the user for permission to show notifications where the platform asks (Android 13
    /// and later, iOS, macOS, the browser); resolves to whether the application may show them,
    /// and to `false` where notifications are not supported. Not in the Windows App SDK, whose
    /// platform does not ask; [`register`](Self::register) asks too.
    pub fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
        match supported() {
            Some(service) => service.request_permission(),
            None => Box::pin(std::future::ready(false)),
        }
    }

    /// The click on a notification that started the application, once
    /// [`register`](Self::register) took it from the platform; `None` when the application was
    /// started otherwise.
    pub fn launch_activated_event_args(&self) -> Option<AppNotificationActivatedEventArgs> {
        LAUNCH_ACTIVATION.with(|launch| launch.borrow().clone())
    }

    /// Shows `notification` and gives it its [`id`](AppNotification::id) (`Show`).
    pub fn show(&self, notification: &mut AppNotification) -> Result<(), AppNotificationError> {
        let service = supported().ok_or(AppNotificationError::NotSupported)?;
        if notification.id == 0 {
            notification.id = NEXT_ID.with(|next| {
                let id = next.get();
                next.set(id.checked_add(1).unwrap_or(1));
                id
            });
        }
        service.show(notification)
    }

    /// Removes the shown notification with `id` (`RemoveByIdAsync`).
    pub fn remove_by_id(&self, id: u32) {
        if let Some(service) = supported() {
            service.remove_by_id(id);
        }
    }

    /// Removes the shown notifications with `tag` (`RemoveByTagAsync`).
    pub fn remove_by_tag(&self, tag: &str) {
        if let Some(service) = supported() {
            service.remove_by_tag(tag, None);
        }
    }

    /// Removes the shown notifications with `tag` in `group` (`RemoveByTagAndGroupAsync`).
    pub fn remove_by_tag_and_group(&self, tag: &str, group: &str) {
        if let Some(service) = supported() {
            service.remove_by_tag(tag, Some(group));
        }
    }

    /// Removes the shown notifications of `group` (`RemoveByGroupAsync`).
    pub fn remove_by_group(&self, group: &str) {
        if let Some(service) = supported() {
            service.remove_by_group(group);
        }
    }

    /// Removes every shown notification of the application (`RemoveAllAsync`).
    pub fn remove_all(&self) {
        if let Some(service) = supported() {
            service.remove_all();
        }
    }

    /// Calls `handler` on the UI thread when the user clicks a notification or one of its
    /// buttons (`NotificationInvoked`), until the subscription is dropped.
    pub fn notification_invoked(
        &self,
        handler: impl Fn(&AppNotificationActivatedEventArgs) + 'static,
    ) -> Subscription {
        let key = NEXT_HANDLER.with(|next| {
            let key = next.get();
            next.set(key + 1);
            key
        });
        INVOKED.with(|handlers| handlers.borrow_mut().push((key, Rc::new(handler))));
        Subscription::new(Disposable::create(move || {
            // The thread can be ending when the last subscription is dropped.
            let _ = INVOKED.try_with(|handlers| handlers.borrow_mut().retain(|(k, _)| *k != key));
        }))
    }

    /// Calls the handlers of [`notification_invoked`](Self::notification_invoked) with `args`:
    /// what a platform calls, on the UI thread, when the user clicks a notification.
    pub fn raise_notification_invoked(args: &AppNotificationActivatedEventArgs) {
        // The handlers are copied out, so that a handler can subscribe or unsubscribe.
        let handlers: Vec<InvokedHandler> =
            INVOKED.with(|handlers| handlers.borrow().iter().map(|(_, handler)| handler.clone()).collect());
        for handler in handlers {
            handler(args);
        }
    }
}

fn supported() -> Option<Rc<dyn IAppNotificationManagerImpl>> {
    app_notification_manager_impl().filter(|service| service.is_supported())
}

/// Takes the click that started the application from `service`, keeps it and raises it.
fn raise_launch_activation(service: &dyn IAppNotificationManagerImpl) {
    if let Some(args) = service.take_launch_activation() {
        // What is kept does not keep the platform waiting.
        let kept = AppNotificationActivatedEventArgs { completion: Completion::default(), ..args.clone() };
        LAUNCH_ACTIVATION.with(|launch| launch.replace(Some(kept)));
        AppNotificationManager::raise_notification_invoked(&args);
    }
}
