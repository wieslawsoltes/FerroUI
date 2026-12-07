//! The system notifications of iOS (#1867): `INotificationImpl` over the
//! user notification center (`UNUserNotificationCenter`).
//!
//! A notification is a request delivered at once (no trigger). Its first
//! line of text is the title and the others the body; the attribution is the
//! subtitle; the group is the thread identifier, so the notification center
//! groups them; a muted notification has no sound; the urgent scenarios
//! (alarm, incoming call, urgent) are time sensitive where the application
//! has that capability (iOS 15 and later). The buttons are the actions of a
//! category made for the set of buttons, registered with the center the
//! first time it is used; a button with an input is a text input action.
//! The arguments of the notification and of each button travel in the user
//! info of the content and come back with the response.
//!
//! A delegate of the center shows the notifications while the application
//! is in front (banner, list, sound) and turns a response into an
//! activation: the arguments of the notification for a tap on it, those of
//! the button for a button, and the text of a text input action. An
//! activation before `register` (the one that launched the application) is
//! kept for `take_launch_activation`.
//!
//! Nothing runs at start-up for an application that never used
//! notifications: the service is created on first use, and it records that
//! the application uses notifications, after which the application delegate
//! sets the delegate of the center when the application launches, as UIKit
//! requires for the response that launches it. The classes of the
//! UserNotifications framework are found at run time (no bindings crate).

use ferroui_controls::app_notifications::{
    AppNotification, AppNotificationActivatedEventArgs, AppNotificationButtonStyle, AppNotificationScenario,
    AppNotificationSetting,
};
use ferroui_controls::platform::AppNotificationRemoval;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// The key of the user defaults that records that the application uses
/// notifications.
pub const USES_NOTIFICATIONS_KEY: &str = "org.ferroui.notifications.used";
/// The key of the user info that holds the arguments of the notification.
pub const ARGUMENT_KEY: &str = "org.ferroui.argument";
/// The key of the user info that holds the arguments of the buttons.
pub const BUTTON_ARGUMENTS_KEY: &str = "org.ferroui.buttons";
/// The key of the user info that holds the input id of each button.
pub const BUTTON_INPUTS_KEY: &str = "org.ferroui.inputs";
/// The prefix of the identifier of an action: the index of the button
/// follows.
pub const ACTION_PREFIX: &str = "org.ferroui.button.";
/// `UNNotificationDefaultActionIdentifier`: the notification itself was
/// tapped.
pub const DEFAULT_ACTION: &str = "com.apple.UNNotificationDefaultActionIdentifier";

/// The separator of the values of a button field of the user info (the
/// unit separator, which encoded arguments do not hold).
const VALUE_SEPARATOR: char = '\u{1f}';

/// The values of the buttons as one string of the user info.
pub fn join_values(values: &[String]) -> String {
    values.join(&VALUE_SEPARATOR.to_string())
}

/// The values of the buttons of a string of the user info.
pub fn split_values(joined: &str) -> Vec<String> {
    if joined.is_empty() {
        return Vec::new();
    }
    joined.split(VALUE_SEPARATOR).map(str::to_string).collect()
}

/// The identifier of the request of a notification: by its tag and group
/// when it has a tag, so a notification with the same tag and group replaces
/// it, by its identifier otherwise, in the session of the process (the
/// identifiers start again in every process).
pub fn request_identifier(session: &str, notification: &AppNotification) -> String {
    match notification.tag() {
        Some(tag) => tag_identifier(tag, notification.group()),
        None => id_identifier(session, notification.id()),
    }
}

fn tag_identifier(tag: &str, group: Option<&str>) -> String {
    format!("org.ferroui.tag.{}.{tag}", group.unwrap_or(""))
}

fn id_identifier(session: &str, id: u32) -> String {
    format!("org.ferroui.id.{session}.{id}")
}

/// The text of a notification: the title, the subtitle and the body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotificationText {
    pub title: String,
    pub subtitle: String,
    pub body: String,
}

/// The title (the first line), the subtitle (the attribution) and the body
/// (the other lines).
pub fn notification_text(notification: &AppNotification) -> NotificationText {
    let lines = notification.text();
    NotificationText {
        title: lines.first().cloned().unwrap_or_default(),
        subtitle: notification.attribution_text().unwrap_or_default().to_string(),
        body: lines.iter().skip(1).cloned().collect::<Vec<_>>().join("\n"),
    }
}

/// Whether the scenario asks for a time sensitive notification.
pub fn is_time_sensitive(scenario: AppNotificationScenario) -> bool {
    matches!(scenario, AppNotificationScenario::Alarm | AppNotificationScenario::IncomingCall | AppNotificationScenario::Urgent)
}

/// An action of the category of a notification.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ActionPlan {
    pub identifier: String,
    pub title: String,
    /// `UNNotificationActionOptions`: foreground, and destructive for a
    /// critical button.
    pub options: usize,
    /// The text input of the action: the title of its send button and its
    /// placeholder.
    pub text_input: Option<(String, String)>,
}

/// `UNNotificationActionOptionDestructive`.
pub const ACTION_DESTRUCTIVE: usize = 1 << 1;
/// `UNNotificationActionOptionForeground`.
pub const ACTION_FOREGROUND: usize = 1 << 2;

/// The actions of the buttons of a notification.
pub fn action_plans(notification: &AppNotification) -> Vec<ActionPlan> {
    notification
        .buttons()
        .iter()
        .enumerate()
        .map(|(index, button)| {
            let mut options = ACTION_FOREGROUND;
            if button.button_style() == AppNotificationButtonStyle::Critical {
                options |= ACTION_DESTRUCTIVE;
            }
            let text_input = button.input_id().map(|input_id| {
                let placeholder = notification
                    .text_boxes()
                    .iter()
                    .find(|text_box| text_box.id == input_id)
                    .and_then(|text_box| text_box.place_holder_text.clone().or_else(|| text_box.title.clone()))
                    .unwrap_or_default();
                (button.content().to_string(), placeholder)
            });
            ActionPlan { identifier: format!("{ACTION_PREFIX}{index}"), title: button.content().to_string(), options, text_input }
        })
        .collect()
}

/// The identifier of the category of a set of actions; the same set has
/// the same category. No category for a notification without buttons.
pub fn category_identifier(actions: &[ActionPlan]) -> Option<String> {
    if actions.is_empty() {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    actions.hash(&mut hasher);
    Some(format!("org.ferroui.category.{:016x}", hasher.finish()))
}

/// The activation of a response: the action the user chose, the arguments
/// of the notification and of its buttons, the input id of each button and
/// the text the user entered. Nothing for an action that is not an
/// activation (the notification was dismissed).
pub fn activation(
    action_identifier: &str,
    argument: &str,
    button_arguments: &[String],
    button_inputs: &[String],
    user_text: Option<String>,
) -> Option<AppNotificationActivatedEventArgs> {
    if action_identifier == DEFAULT_ACTION {
        return Some(AppNotificationActivatedEventArgs::new(argument, HashMap::new()));
    }
    let index: usize = action_identifier.strip_prefix(ACTION_PREFIX)?.parse().ok()?;
    let button_argument = button_arguments.get(index)?;
    let mut user_input = HashMap::new();
    if let (Some(text), Some(input_id)) = (user_text, button_inputs.get(index).filter(|id| !id.is_empty())) {
        user_input.insert(input_id.clone(), text);
    }
    Some(AppNotificationActivatedEventArgs::new(button_argument.clone(), user_input))
}

/// The setting of an authorization status of the center
/// (`UNAuthorizationStatus`).
pub fn setting_of_status(status: isize) -> AppNotificationSetting {
    match status {
        0 => AppNotificationSetting::NotDetermined,
        1 => AppNotificationSetting::DisabledForApplication,
        // Authorized, provisional, ephemeral.
        2..=4 => AppNotificationSetting::Enabled,
        _ => AppNotificationSetting::NotDetermined,
    }
}

/// How the notifications of a removal are found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemovalPlan {
    /// By the identifiers of their requests.
    Identifiers(Vec<String>),
    /// By the notifications that are shown: those whose request identifier
    /// starts with the prefix, or whose thread is the group.
    Matching { identifier_prefix: Option<String>, identifier_suffix: Option<String>, thread: Option<String> },
    All,
}

/// The removal of notifications in the session of the process.
pub fn removal_plan(session: &str, removal: &AppNotificationRemoval) -> RemovalPlan {
    match removal {
        AppNotificationRemoval::Id(id) => RemovalPlan::Identifiers(vec![id_identifier(session, *id)]),
        AppNotificationRemoval::TagAndGroup { tag, group } => RemovalPlan::Identifiers(vec![tag_identifier(tag, Some(group))]),
        AppNotificationRemoval::Tag(tag) => RemovalPlan::Matching {
            identifier_prefix: Some("org.ferroui.tag.".to_string()),
            identifier_suffix: Some(format!(".{tag}")),
            thread: None,
        },
        AppNotificationRemoval::Group(group) => {
            RemovalPlan::Matching { identifier_prefix: None, identifier_suffix: None, thread: Some(group.clone()) }
        }
        AppNotificationRemoval::All => RemovalPlan::All,
    }
}

impl RemovalPlan {
    /// Whether a notification that is shown, with this request identifier
    /// and thread, is removed.
    pub fn matches(&self, identifier: &str, thread: &str) -> bool {
        match self {
            Self::Identifiers(identifiers) => identifiers.iter().any(|candidate| candidate == identifier),
            Self::Matching { identifier_prefix, identifier_suffix, thread: group } => {
                identifier_prefix.as_deref().is_none_or(|prefix| identifier.starts_with(prefix))
                    && identifier_suffix.as_deref().is_none_or(|suffix| identifier.ends_with(suffix))
                    && group.as_deref().is_none_or(|group| group == thread)
            }
            Self::All => true,
        }
    }
}

#[cfg(target_os = "ios")]
pub use uikit::{install_center_delegate, IosNotifications};

#[cfg(target_os = "ios")]
mod uikit {
    use super::*;
    use block2::RcBlock;
    use ferroui_controls::app_notifications::AppNotificationError;
    use ferroui_controls::platform::INotificationImpl;
    use ferroui_system::task::oneshot;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
    use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
    use objc2_foundation::{NSArray, NSDictionary, NSError, NSObjectProtocol, NSSet, NSString, NSUserDefaults, NSUUID};
    use std::cell::RefCell;
    use std::ffi::CStr;
    use std::future::Future;
    use std::pin::Pin;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::{Arc, Mutex};

    /// `UNAuthorizationOptionBadge | Sound | Alert`.
    const AUTHORIZATION_OPTIONS: usize = 0b111;
    /// `UNNotificationPresentationOptionSound | List | Banner`.
    const PRESENTATION_OPTIONS: usize = (1 << 1) | (1 << 3) | (1 << 4);
    /// `UNNotificationInterruptionLevelTimeSensitive`.
    const TIME_SENSITIVE: usize = 2;

    /// A class of the UserNotifications framework, loaded on first use.
    fn class(name: &CStr) -> Option<&'static AnyClass> {
        AnyClass::get(name).or_else(|| {
            // SAFETY: the path of a framework of the system, opened lazily;
            // the handle stays open for the process.
            unsafe {
                libc::dlopen(c"/System/Library/Frameworks/UserNotifications.framework/UserNotifications".as_ptr(), libc::RTLD_LAZY);
            }
            AnyClass::get(name)
        })
    }

    /// `UNUserNotificationCenter.currentNotificationCenter`.
    fn center() -> Option<Retained<AnyObject>> {
        let class = class(c"UNUserNotificationCenter")?;
        // SAFETY: the class method of the center, which returns the center
        // of the application.
        unsafe { msg_send![class, currentNotificationCenter] }
    }

    fn string(text: &str) -> Retained<NSString> {
        NSString::from_str(text)
    }

    fn strings(texts: &[String]) -> Retained<NSArray<NSString>> {
        let texts: Vec<_> = texts.iter().map(|text| string(text)).collect();
        NSArray::from_retained_slice(&texts)
    }

    /// The string of a value of the user info.
    fn string_of(object: Option<Retained<AnyObject>>) -> String {
        object.and_then(|object| object.downcast::<NSString>().ok()).map(|text| text.to_string()).unwrap_or_default()
    }

    struct State {
        /// The activation callback of `register`.
        invoked: RefCell<Option<Rc<dyn Fn(AppNotificationActivatedEventArgs)>>>,
        /// An activation before `register`: the one that launched the
        /// application.
        launch_activation: RefCell<Option<AppNotificationActivatedEventArgs>>,
        /// The categories registered with the center.
        categories: RefCell<Vec<(String, Retained<AnyObject>)>>,
    }

    ferroui_base::ferro_thread_local! {
        static STATE: State = State {
            invoked: RefCell::new(None),
            launch_activation: RefCell::new(None),
            categories: RefCell::new(Vec::new()),
        };
        /// The delegate of the center, set once.
        static DELEGATE: RefCell<Option<Retained<CenterDelegate>>> = const { RefCell::new(None) };
    }

    /// The last authorization status of the center (`UNAuthorizationStatus`),
    /// which the completion handlers of the center set from their threads.
    static STATUS: AtomicIsize = AtomicIsize::new(0);

    /// Asks the center for its settings; the status is kept when it answers.
    fn refresh_status() {
        let Some(center) = center() else { return };
        let handler = RcBlock::new(|settings: *mut AnyObject| {
            // SAFETY: the settings of the center, valid for the call.
            if let Some(settings) = unsafe { settings.as_ref() } {
                // SAFETY: `authorizationStatus` of `UNNotificationSettings`.
                let status: isize = unsafe { msg_send![settings, authorizationStatus] };
                STATUS.store(status, Ordering::Relaxed);
            }
        });
        // SAFETY: the method of the center, with a handler that takes the
        // settings; the center copies the block.
        let _: () = unsafe { msg_send![&*center, getNotificationSettingsWithCompletionHandler: &*handler] };
    }

    /// Delivers an activation on the main thread: to `register`'s callback,
    /// or kept for `take_launch_activation`.
    fn deliver(activation: AppNotificationActivatedEventArgs) {
        let invoked = STATE.with(|state| state.invoked.borrow().clone());
        match invoked {
            Some(invoked) => invoked(activation),
            None => STATE.with(|state| *state.launch_activation.borrow_mut() = Some(activation)),
        }
    }

    /// The activation of a response of the center.
    fn activation_of(response: &AnyObject) -> Option<AppNotificationActivatedEventArgs> {
        // SAFETY: the properties of `UNNotificationResponse`,
        // `UNNotification`, `UNNotificationRequest` and
        // `UNNotificationContent`, and `userText` of a text input response.
        unsafe {
            let action: Retained<NSString> = msg_send![response, actionIdentifier];
            let notification: Retained<AnyObject> = msg_send![response, notification];
            let request: Retained<AnyObject> = msg_send![&*notification, request];
            let content: Retained<AnyObject> = msg_send![&*request, content];
            let user_info: Retained<NSDictionary<AnyObject, AnyObject>> = msg_send![&*content, userInfo];
            let value = |key: &str| user_info.objectForKey(&*string(key));
            let argument = string_of(value(ARGUMENT_KEY));
            let button_arguments = split_values(&string_of(value(BUTTON_ARGUMENTS_KEY)));
            let button_inputs = split_values(&string_of(value(BUTTON_INPUTS_KEY)));
            let responds: bool = msg_send![response, respondsToSelector: sel!(userText)];
            let user_text = if responds {
                let text: Option<Retained<NSString>> = msg_send![response, userText];
                text.map(|text| text.to_string())
            } else {
                None
            };
            activation(&action.to_string(), &argument, &button_arguments, &button_inputs, user_text)
        }
    }

    define_class!(
        // SAFETY: `NSObject` may be subclassed; the class does not
        // implement `Drop`. The methods have the signatures of the
        // `UNUserNotificationCenterDelegate` protocol.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroNotificationCenterDelegate"]
        struct CenterDelegate;

        impl CenterDelegate {
            /// Shows a notification while the application is in front.
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &AnyObject,
                _notification: &AnyObject,
                handler: &block2::DynBlock<dyn Fn(usize)>,
            ) {
                handler.call((PRESENTATION_OPTIONS,));
            }

            /// The user activated a notification or one of its buttons.
            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(&self, _center: &AnyObject, response: &AnyObject, handler: &block2::DynBlock<dyn Fn()>) {
                if let Some(activation) = activation_of(response) {
                    deliver(activation);
                }
                handler.call(());
            }
        }

        unsafe impl NSObjectProtocol for CenterDelegate {}
    );

    /// Sets the delegate of the center, once: from the launch of the
    /// application when it used notifications before (the response that
    /// launches it is delivered right after the launch), and from the
    /// first use of the service.
    pub fn install_center_delegate(mtm: MainThreadMarker, at_launch: bool) {
        if DELEGATE.with(|delegate| delegate.borrow().is_some()) {
            return;
        }
        if at_launch && !NSUserDefaults::standardUserDefaults().boolForKey(&string(USES_NOTIFICATIONS_KEY)) {
            return;
        }
        let Some(center) = center() else { return };
        // SAFETY: `init` of `NSObject` on a new object of the class.
        let delegate: Retained<CenterDelegate> = unsafe { msg_send![mtm.alloc::<CenterDelegate>(), init] };
        // SAFETY: the delegate answers the methods of the protocol; the
        // center refers to it weakly, and the thread keeps it.
        let _: () = unsafe { msg_send![&*center, setDelegate: &*delegate] };
        DELEGATE.with(|slot| *slot.borrow_mut() = Some(delegate));
        refresh_status();
    }

    /// The system notifications of the application.
    pub struct IosNotifications {
        /// The session of the identifiers of this process.
        session: String,
    }

    impl IosNotifications {
        /// The service: records that the application uses notifications and
        /// sets the delegate of the center.
        pub fn new() -> Rc<Self> {
            if let Some(mtm) = MainThreadMarker::new() {
                NSUserDefaults::standardUserDefaults().setBool_forKey(true, &string(USES_NOTIFICATIONS_KEY));
                install_center_delegate(mtm, false);
            }
            Rc::new(Self { session: NSUUID::UUID().UUIDString().to_string() })
        }

        /// The category of the actions, registered with the center the
        /// first time it is used.
        fn category(&self, actions: &[ActionPlan]) -> Result<Option<String>, AppNotificationError> {
            let Some(identifier) = category_identifier(actions) else { return Ok(None) };
            let known = STATE.with(|state| state.categories.borrow().iter().any(|(known, _)| *known == identifier));
            if known {
                return Ok(Some(identifier));
            }
            let missing = || AppNotificationError::Platform("The UserNotifications framework is missing.".to_string());
            let action_class = class(c"UNNotificationAction").ok_or_else(missing)?;
            let input_class = class(c"UNTextInputNotificationAction").ok_or_else(missing)?;
            let category_class = class(c"UNNotificationCategory").ok_or_else(missing)?;
            let ui_actions: Vec<Retained<AnyObject>> = actions
                .iter()
                .map(|action| -> Retained<AnyObject> {
                    let id = string(&action.identifier);
                    let title = string(&action.title);
                    // SAFETY: the class methods of the actions, with an
                    // identifier, a title, options and the texts of the
                    // input.
                    unsafe {
                        match &action.text_input {
                            Some((button, placeholder)) => msg_send![
                                input_class,
                                actionWithIdentifier: &*id,
                                title: &*title,
                                options: action.options,
                                textInputButtonTitle: &*string(button),
                                textInputPlaceholder: &*string(placeholder)
                            ],
                            None => msg_send![action_class, actionWithIdentifier: &*id, title: &*title, options: action.options],
                        }
                    }
                })
                .collect();
            let ui_actions = NSArray::from_retained_slice(&ui_actions);
            let intents: Retained<NSArray<NSString>> = NSArray::new();
            // SAFETY: the class method of the category, with its identifier,
            // its actions, no intents and no options.
            let category: Retained<AnyObject> = unsafe {
                msg_send![
                    category_class,
                    categoryWithIdentifier: &*string(&identifier),
                    actions: &*ui_actions,
                    intentIdentifiers: &*intents,
                    options: 0usize
                ]
            };
            let all = STATE.with(|state| {
                let mut categories = state.categories.borrow_mut();
                categories.push((identifier.clone(), category));
                categories.iter().map(|(_, category)| category.clone()).collect::<Vec<_>>()
            });
            let center = center().ok_or_else(missing)?;
            let set = NSSet::from_retained_slice(&all);
            // SAFETY: the set holds categories of the center.
            let _: () = unsafe { msg_send![&*center, setNotificationCategories: &*set] };
            Ok(Some(identifier))
        }
    }

    impl INotificationImpl for IosNotifications {
        fn register(&self, invoked: Rc<dyn Fn(AppNotificationActivatedEventArgs)>) -> Result<(), AppNotificationError> {
            STATE.with(|state| *state.invoked.borrow_mut() = Some(invoked));
            Ok(())
        }

        fn unregister(&self) {
            STATE.with(|state| state.invoked.borrow_mut().take());
        }

        fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
            STATE.with(|state| state.launch_activation.borrow_mut().take())
        }

        fn setting(&self) -> AppNotificationSetting {
            refresh_status();
            setting_of_status(STATUS.load(Ordering::Relaxed))
        }

        fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
            let Some(center) = center() else { return Box::pin(std::future::ready(false)) };
            let (sender, receiver) = oneshot::channel::<bool>();
            let sender = Arc::new(Mutex::new(Some(sender)));
            let handler = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
                let sender = sender.lock().ok().and_then(|mut sender| sender.take());
                if let Some(sender) = sender {
                    let _ = sender.send(granted.as_bool());
                }
            });
            // SAFETY: the method of the center, with the options and a
            // handler that takes whether permission was granted and the
            // error; the center copies the block.
            let _: () = unsafe {
                msg_send![&*center, requestAuthorizationWithOptions: AUTHORIZATION_OPTIONS, completionHandler: &*handler]
            };
            Box::pin(async move {
                let granted = receiver.await.unwrap_or(false);
                refresh_status();
                granted
            })
        }

        fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
            let missing = || AppNotificationError::Platform("The UserNotifications framework is missing.".to_string());
            let content_class = class(c"UNMutableNotificationContent").ok_or_else(missing)?;
            let sound_class = class(c"UNNotificationSound").ok_or_else(missing)?;
            let request_class = class(c"UNNotificationRequest").ok_or_else(missing)?;
            let center = center().ok_or_else(missing)?;

            let actions = action_plans(notification);
            let category = self.category(&actions)?;
            let text = notification_text(notification);
            let button_arguments: Vec<String> = notification.buttons().iter().map(|button| button.argument()).collect();
            let button_inputs: Vec<String> =
                notification.buttons().iter().map(|button| button.input_id().unwrap_or_default().to_string()).collect();
            let keys = [string(ARGUMENT_KEY), string(BUTTON_ARGUMENTS_KEY), string(BUTTON_INPUTS_KEY)];
            let argument = string(&notification.argument());
            let button_arguments = string(&join_values(&button_arguments));
            let button_inputs = string(&join_values(&button_inputs));
            let values: [&AnyObject; 3] = [&argument, &button_arguments, &button_inputs];
            let keys: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
            let user_info = NSDictionary::<NSString, AnyObject>::from_slices(&keys, &values);

            // SAFETY: the class method `new` of the mutable content, and its
            // setters with strings, the user info dictionary and a sound;
            // `setInterruptionLevel:` is asked for first (iOS 15 and later).
            unsafe {
                let content: Retained<AnyObject> = msg_send![content_class, new];
                let _: () = msg_send![&*content, setTitle: &*string(&text.title)];
                let _: () = msg_send![&*content, setSubtitle: &*string(&text.subtitle)];
                let _: () = msg_send![&*content, setBody: &*string(&text.body)];
                let _: () = msg_send![&*content, setUserInfo: &*user_info];
                if let Some(group) = notification.group() {
                    let _: () = msg_send![&*content, setThreadIdentifier: &*string(group)];
                }
                if let Some(category) = &category {
                    let _: () = msg_send![&*content, setCategoryIdentifier: &*string(category)];
                }
                if !notification.is_audio_muted() {
                    let sound: Retained<AnyObject> = msg_send![sound_class, defaultSound];
                    let _: () = msg_send![&*content, setSound: &*sound];
                }
                let has_levels: bool = msg_send![&*content, respondsToSelector: sel!(setInterruptionLevel:)];
                if has_levels && is_time_sensitive(notification.scenario()) {
                    let _: () = msg_send![&*content, setInterruptionLevel: TIME_SENSITIVE];
                }
                let identifier = string(&request_identifier(&self.session, notification));
                let trigger: Option<&AnyObject> = None;
                let request: Retained<AnyObject> =
                    msg_send![request_class, requestWithIdentifier: &*identifier, content: &*content, trigger: trigger];
                let handler: Option<&block2::DynBlock<dyn Fn(*mut NSError)>> = None;
                let _: () = msg_send![&*center, addNotificationRequest: &*request, withCompletionHandler: handler];
            }
            Ok(())
        }

        fn remove(&self, removal: AppNotificationRemoval) -> Result<(), AppNotificationError> {
            let center = center()
                .ok_or_else(|| AppNotificationError::Platform("The UserNotifications framework is missing.".to_string()))?;
            match removal_plan(&self.session, &removal) {
                RemovalPlan::All => {
                    // SAFETY: methods of the center without arguments.
                    unsafe {
                        let _: () = msg_send![&*center, removeAllDeliveredNotifications];
                        let _: () = msg_send![&*center, removeAllPendingNotificationRequests];
                    }
                }
                RemovalPlan::Identifiers(identifiers) => {
                    let identifiers = strings(&identifiers);
                    // SAFETY: methods of the center with an array of
                    // request identifiers.
                    unsafe {
                        let _: () = msg_send![&*center, removeDeliveredNotificationsWithIdentifiers: &*identifiers];
                        let _: () = msg_send![&*center, removePendingNotificationRequestsWithIdentifiers: &*identifiers];
                    }
                }
                plan @ RemovalPlan::Matching { .. } => {
                    let target = center.clone();
                    // The center answers on a thread of its own: the handler
                    // reads the shown notifications and removes the ones of
                    // the plan there, with nothing of the UI thread.
                    let handler = RcBlock::new(move |notifications: *mut NSArray<AnyObject>| {
                        // SAFETY: the shown notifications, valid for the
                        // call, and the properties of `UNNotification`,
                        // `UNNotificationRequest` and `UNNotificationContent`.
                        unsafe {
                            let Some(notifications) = notifications.as_ref() else { return };
                            let mut identifiers = Vec::new();
                            for notification in notifications.iter() {
                                let request: Retained<AnyObject> = msg_send![&*notification, request];
                                let identifier: Retained<NSString> = msg_send![&*request, identifier];
                                let content: Retained<AnyObject> = msg_send![&*request, content];
                                let thread: Retained<NSString> = msg_send![&*content, threadIdentifier];
                                if plan.matches(&identifier.to_string(), &thread.to_string()) {
                                    identifiers.push(identifier.to_string());
                                }
                            }
                            if !identifiers.is_empty() {
                                let identifiers = strings(&identifiers);
                                let _: () = msg_send![&*target, removeDeliveredNotificationsWithIdentifiers: &*identifiers];
                            }
                        }
                    });
                    // SAFETY: the method of the center with a handler that
                    // takes the shown notifications; the center copies it.
                    let _: () = unsafe { msg_send![&*center, getDeliveredNotificationsWithCompletionHandler: &*handler] };
                }
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_controls::app_notifications::{AppNotificationBuilder, AppNotificationButton};

    fn notification() -> AppNotification {
        AppNotificationBuilder::new()
            .add_argument("conversation", "42")
            .add_text("New message")
            .add_text("Are we still on for lunch?")
            .add_text("Reply soon")
            .set_attribution_text("via Chat")
            .add_button(AppNotificationButton::new("Reply").add_argument("action", "reply").set_input_id("reply"))
            .add_button(
                AppNotificationButton::new("Block")
                    .add_argument("action", "block")
                    .set_button_style(AppNotificationButtonStyle::Critical),
            )
            .build_notification()
            .unwrap()
    }

    #[test]
    fn the_first_line_is_the_title_and_the_others_the_body() {
        let text = notification_text(&notification());
        assert_eq!("New message", text.title);
        assert_eq!("via Chat", text.subtitle);
        assert_eq!("Are we still on for lunch?\nReply soon", text.body);
    }

    #[test]
    fn a_tag_replaces_by_tag_and_group_and_the_id_is_of_the_session() {
        let without_tag = notification();
        assert_eq!("org.ferroui.id.s1.0", request_identifier("s1", &without_tag));
        let mut tagged = notification();
        tagged.set_tag(Some("t".to_string()));
        tagged.set_group(Some("g".to_string()));
        assert_eq!("org.ferroui.tag.g.t", request_identifier("s1", &tagged));
    }

    #[test]
    fn the_buttons_are_actions_of_one_category() {
        let actions = action_plans(&notification());
        assert_eq!(2, actions.len());
        assert_eq!("org.ferroui.button.0", actions[0].identifier);
        assert_eq!(Some(("Reply".to_string(), String::new())), actions[0].text_input);
        assert_eq!(ACTION_FOREGROUND, actions[0].options);
        assert_eq!(ACTION_FOREGROUND | ACTION_DESTRUCTIVE, actions[1].options);
        let category = category_identifier(&actions).unwrap();
        assert_eq!(Some(category), category_identifier(&action_plans(&notification())));
        assert_eq!(None, category_identifier(&[]));
    }

    #[test]
    fn a_response_is_the_activation_of_the_notification_or_of_its_button() {
        let arguments = vec!["action=reply".to_string(), "action=block".to_string()];
        let inputs = vec!["reply".to_string(), String::new()];
        let tap = activation(DEFAULT_ACTION, "conversation=42", &arguments, &inputs, None).unwrap();
        assert_eq!("conversation=42", tap.argument());
        assert_eq!(Some(&"42".to_string()), tap.arguments().get("conversation"));

        let reply = activation("org.ferroui.button.0", "conversation=42", &arguments, &inputs, Some("Yes".to_string())).unwrap();
        assert_eq!("action=reply", reply.argument());
        assert_eq!(Some(&"Yes".to_string()), reply.user_input().get("reply"));

        let block = activation("org.ferroui.button.1", "", &arguments, &inputs, None).unwrap();
        assert!(block.user_input().is_empty());

        assert_eq!(None, activation("com.apple.UNNotificationDismissActionIdentifier", "", &arguments, &inputs, None));
        assert_eq!(None, activation("org.ferroui.button.7", "", &arguments, &inputs, None));
    }

    #[test]
    fn the_authorization_status_is_the_setting() {
        assert_eq!(AppNotificationSetting::NotDetermined, setting_of_status(0));
        assert_eq!(AppNotificationSetting::DisabledForApplication, setting_of_status(1));
        assert_eq!(AppNotificationSetting::Enabled, setting_of_status(2));
        assert_eq!(AppNotificationSetting::Enabled, setting_of_status(3));
    }

    #[test]
    fn removals_find_their_notifications() {
        let by_id = removal_plan("s1", &AppNotificationRemoval::Id(3));
        assert_eq!(RemovalPlan::Identifiers(vec!["org.ferroui.id.s1.3".to_string()]), by_id);
        let by_tag = removal_plan("s1", &AppNotificationRemoval::Tag("t".to_string()));
        assert!(by_tag.matches("org.ferroui.tag.g.t", "g"));
        assert!(by_tag.matches("org.ferroui.tag..t", ""));
        assert!(!by_tag.matches("org.ferroui.tag.g.other", "g"));
        let by_group = removal_plan("s1", &AppNotificationRemoval::Group("g".to_string()));
        assert!(by_group.matches("org.ferroui.id.s1.1", "g"));
        assert!(!by_group.matches("org.ferroui.id.s1.1", "h"));
        assert!(removal_plan("s1", &AppNotificationRemoval::All).matches("anything", ""));
    }

    #[test]
    fn the_values_of_the_buttons_round_trip() {
        let values = vec!["action=reply".to_string(), String::new(), "a=b%3Bc".to_string()];
        assert_eq!(values, split_values(&join_values(&values)));
        assert!(split_values("").is_empty());
    }

    #[test]
    fn the_urgent_scenarios_are_time_sensitive() {
        assert!(is_time_sensitive(AppNotificationScenario::Alarm));
        assert!(is_time_sensitive(AppNotificationScenario::Urgent));
        assert!(!is_time_sensitive(AppNotificationScenario::Reminder));
        assert!(!is_time_sensitive(AppNotificationScenario::Default));
    }
}
