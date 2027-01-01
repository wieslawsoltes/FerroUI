//! The communication notifications of macOS: a notification of a conversation with the name and the
//! round picture of its sender (macOS 12 and later).
//!
//! Not from upstream. The notification center shows a sender for a content that an
//! `INSendMessageIntent` of the Intents framework was applied to
//! (`contentByUpdatingWithProvider:error:`): the sender of the last message of the conversation
//! with the picture, and the title and the picture of a group. The intent is donated as an incoming
//! message first, as the framework asks for, by which the system also learns the people the user
//! talks to. The system wants two declarations of the application for this: `INSendMessageIntent`
//! among the `NSUserActivityTypes` of its information property list, without which the service does
//! not come here, and the entitlement `com.apple.developer.usernotifications.communication`, without
//! which the notification is shown without the sender. The framework is opened for the first such
//! notification; the crate does not link it.
//!
//! The same module is in `ferroui-ios`, as the two platform crates share no crate for what
//! both have.

use crate::app_notification_manager::file_of_uri;
use ferroui_windowing_contracts::platform::notifications::{AppNotification, AppNotificationPerson};
use std::path::PathBuf;

#[cfg(target_os = "macos")]
pub(crate) use intents::{communication_content, declares_messages};

/// A person of a conversation as the framework takes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PersonPlan {
    id: String,
    name: String,
    image: Option<PathBuf>,
}

impl PersonPlan {
    fn of(person: &AppNotificationPerson) -> Self {
        Self {
            id: person.id().to_string(),
            name: person.name().to_string(),
            image: person.image().and_then(file_of_uri),
        }
    }
}

/// The incoming message of a notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConversationPlan {
    id: String,
    text: String,
    sender: PersonPlan,
    /// The title and the picture of a group; `None` for a conversation with one person.
    group: Option<(String, Option<PathBuf>)>,
    /// Who else wrote in a group, which the message is for too.
    others: Vec<PersonPlan>,
    /// The name of the user, whom the message is for.
    user_name: Option<String>,
}

/// The message of the conversation of a notification: the last one of someone other than the user.
/// `None` for a notification of no conversation, or of one that no one else wrote in.
pub(crate) fn conversation_plan(notification: &AppNotification) -> Option<ConversationPlan> {
    let conversation = notification.conversation()?;
    let (message, sender) =
        conversation.messages().iter().rev().find_map(|message| Some((message, message.sender()?)))?;
    let group = conversation
        .is_group_conversation()
        .then(|| (conversation.title().unwrap_or_default().to_string(), conversation.image().and_then(file_of_uri)));
    let mut others: Vec<PersonPlan> = Vec::new();
    if group.is_some() {
        for person in conversation.messages().iter().filter_map(|message| message.sender()) {
            if person.id() != sender.id() && others.iter().all(|other| other.id != person.id()) {
                others.push(PersonPlan::of(person));
            }
        }
    }
    let mut sender = PersonPlan::of(sender);
    if group.is_none() && sender.image.is_none() {
        sender.image = conversation.image().and_then(file_of_uri);
    }
    Some(ConversationPlan {
        id: conversation.id().to_string(),
        text: message.text().to_string(),
        sender,
        group,
        others,
        user_name: conversation.user_name().map(str::to_string),
    })
}

#[cfg(target_os = "macos")]
mod intents {
    use super::*;
    use objc2::rc::{Allocated, Retained};
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{msg_send, sel};
    use objc2_foundation::{NSArray, NSBundle, NSError, NSString};
    use std::sync::OnceLock;

    /// `INOutgoingMessageTypeOutgoingMessageText`.
    const MESSAGE_TEXT: isize = 1;
    /// `INInteractionDirectionIncoming`.
    const DIRECTION_INCOMING: isize = 2;
    /// `INPersonHandleTypeUnknown`: an id of the application.
    const HANDLE_UNKNOWN: isize = 0;

    extern "C" {
        fn dlopen(path: *const std::ffi::c_char, mode: std::ffi::c_int) -> *mut std::ffi::c_void;
    }

    /// `RTLD_LAZY | RTLD_GLOBAL`.
    const RTLD_LAZY_GLOBAL: std::ffi::c_int = 0x1 | 0x8;

    /// Loads the Intents framework the first time it is needed.
    fn framework_loaded() -> bool {
        static LOADED: OnceLock<bool> = OnceLock::new();
        *LOADED.get_or_init(|| {
            let path = c"/System/Library/Frameworks/Intents.framework/Intents";
            // SAFETY: a terminated path; the handle is kept for the life of the process.
            let handle = unsafe { dlopen(path.as_ptr(), RTLD_LAZY_GLOBAL) };
            !handle.is_null() && AnyClass::get(c"INSendMessageIntent").is_some()
        })
    }

    /// A class of the framework, which `framework_loaded` loaded, or of Foundation.
    fn class(name: &std::ffi::CStr) -> &'static AnyClass {
        AnyClass::get(name).unwrap_or_else(|| panic!("the class {name:?} of the Intents framework"))
    }

    /// Whether the application declares `INSendMessageIntent` among the activities of its
    /// information property list, which the system shows the sender of a message for only.
    pub(crate) fn declares_messages() -> bool {
        static DECLARED: OnceLock<bool> = OnceLock::new();
        *DECLARED.get_or_init(|| {
            let key = NSString::from_str("NSUserActivityTypes");
            let bundle = NSBundle::mainBundle();
            // SAFETY: `objectForInfoDictionaryKey:` takes a string and returns an object or nil.
            let types: Option<Retained<AnyObject>> = unsafe { msg_send![&bundle, objectForInfoDictionaryKey: &*key] };
            types.and_then(|types| types.downcast::<NSArray>().ok()).is_some_and(|types| {
                types.iter().any(|entry| {
                    entry.downcast::<NSString>().is_ok_and(|name| name.to_string() == "INSendMessageIntent")
                })
            })
        })
    }

    /// The image of a file; `None` when it cannot be read.
    fn image(file: Option<&PathBuf>) -> Option<Retained<AnyObject>> {
        let path = NSString::from_str(&file?.to_string_lossy());
        // SAFETY: `NSData` of Foundation reads a file, or returns nil; the class of the image is in
        // the framework, and its constructor takes the data.
        unsafe {
            let data: Option<Retained<AnyObject>> = msg_send![class(c"NSData"), dataWithContentsOfFile: &*path];
            Some(msg_send![class(c"INImage"), imageWithImageData: &*data?])
        }
    }

    /// A person; `is_me` for the user of the device.
    fn person(plan: &PersonPlan, is_me: bool) -> Retained<AnyObject> {
        let id = NSString::from_str(&plan.id);
        let image = image(plan.image.as_ref());
        // SAFETY: the classes are in the framework; their initializers take the strings, the handle
        // and the image, of which some may be nil.
        unsafe {
            let handle: Allocated<AnyObject> = msg_send![class(c"INPersonHandle"), alloc];
            let handle: Retained<AnyObject> = msg_send![handle, initWithValue: &*id, type: HANDLE_UNKNOWN];
            let person: Allocated<AnyObject> = msg_send![class(c"INPerson"), alloc];
            msg_send![
                person,
                initWithPersonHandle: &*handle,
                nameComponents: Option::<&AnyObject>::None,
                displayName: &*NSString::from_str(&plan.name),
                image: image.as_deref(),
                contactIdentifier: Option::<&NSString>::None,
                customIdentifier: &*id,
                isMe: is_me
            ]
        }
    }

    /// The content of a notification with the sender of its message. `None` on a system without
    /// communication notifications, and where the framework refuses the message: the notification
    /// is shown as the others then.
    pub(crate) fn communication_content(content: &AnyObject, plan: &ConversationPlan) -> Option<Retained<AnyObject>> {
        // SAFETY: a selector of any object.
        let updates: bool = unsafe { msg_send![content, respondsToSelector: sel!(contentByUpdatingWithProvider:error:)] };
        if !updates || !framework_loaded() {
            return None;
        }
        let sender = person(&plan.sender, false);
        let user = PersonPlan {
            id: "ferroui.user".to_string(),
            name: plan.user_name.clone().unwrap_or_default(),
            image: None,
        };
        let mut recipients = vec![person(&user, true)];
        recipients.extend(plan.others.iter().map(|other| person(other, false)));
        let recipients = NSArray::from_retained_slice(&recipients);
        let conversation = NSString::from_str(&plan.id);
        // SAFETY: the classes are in the framework; the initializers and setters take what the
        // framework declares: the people, the strings and the images, of which some may be nil, the
        // numbers of its enumerations, and no completion handler.
        let result: Result<Retained<AnyObject>, Retained<NSError>> = unsafe {
            let group: Option<Retained<AnyObject>> = plan.group.as_ref().map(|(title, _)| {
                let phrase: Allocated<AnyObject> = msg_send![class(c"INSpeakableString"), alloc];
                msg_send![phrase, initWithSpokenPhrase: &*NSString::from_str(title)]
            });
            let intent: Allocated<AnyObject> = msg_send![class(c"INSendMessageIntent"), alloc];
            let intent: Retained<AnyObject> = msg_send![
                intent,
                initWithRecipients: &*recipients,
                outgoingMessageType: MESSAGE_TEXT,
                content: &*NSString::from_str(&plan.text),
                speakableGroupName: group.as_deref(),
                conversationIdentifier: &*conversation,
                serviceName: Option::<&NSString>::None,
                sender: &*sender,
                attachments: Option::<&NSArray>::None
            ];
            if let Some(image) = plan.group.as_ref().and_then(|(_, file)| image(file.as_ref())) {
                let parameter = NSString::from_str("speakableGroupName");
                let _: () = msg_send![&intent, setImage: &*image, forParameterNamed: &*parameter];
            }
            let interaction: Allocated<AnyObject> = msg_send![class(c"INInteraction"), alloc];
            let interaction: Retained<AnyObject> =
                msg_send![interaction, initWithIntent: &*intent, response: Option::<&AnyObject>::None];
            let _: () = msg_send![&interaction, setDirection: DIRECTION_INCOMING];
            let _: () = msg_send![&interaction, setGroupIdentifier: &*conversation];
            let completion = Option::<&block2::Block<dyn Fn(*mut NSError)>>::None;
            let _: () = msg_send![&interaction, donateInteractionWithCompletion: completion];
            msg_send![content, contentByUpdatingWithProvider: &*intent, error: _]
        };
        result.ok()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Against the system: the framework has the classes and takes the people.
        #[test]
        fn the_framework_makes_a_person() {
            assert!(framework_loaded());
            let plan = PersonPlan { id: "7".to_string(), name: "Ada".to_string(), image: None };
            let person = person(&plan, false);
            // SAFETY: properties of `INPerson`.
            let (name, id, is_me): (Retained<NSString>, Option<Retained<NSString>>, bool) = unsafe {
                (msg_send![&person, displayName], msg_send![&person, customIdentifier], msg_send![&person, isMe])
            };
            assert_eq!(name.to_string(), "Ada");
            assert_eq!(id.map(|id| id.to_string()).as_deref(), Some("7"));
            assert!(!is_me);
        }

        /// The test executable declares no activities.
        #[test]
        fn an_application_without_the_declaration_shows_no_sender() {
            assert!(!declares_messages());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_windowing_contracts::platform::notifications::{
        AppNotificationBuilder, AppNotificationConversation, AppNotificationMessage,
    };

    fn plan(conversation: AppNotificationConversation) -> Option<ConversationPlan> {
        conversation_plan(&AppNotificationBuilder::new().set_conversation(conversation).build_notification())
    }

    fn message(text: &str, id: &str) -> AppNotificationMessage {
        AppNotificationMessage::new(text).set_sender(AppNotificationPerson::new(id, format!("Person {id}")))
    }

    #[test]
    fn a_notification_without_a_message_of_someone_else_has_no_sender() {
        assert_eq!(None, conversation_plan(&AppNotificationBuilder::new().add_text("A").build_notification()));
        assert_eq!(None, plan(AppNotificationConversation::new("9")));
        assert_eq!(None, plan(AppNotificationConversation::new("9").add_message(AppNotificationMessage::new("Mine"))));
    }

    #[test]
    fn the_last_message_of_someone_else_is_the_message() {
        let plan = plan(
            AppNotificationConversation::new("9")
                .set_user_name("You")
                .set_title("Ada")
                .add_message(message("First", "1"))
                .add_message(message("Second", "1"))
                .add_message(AppNotificationMessage::new("Mine")),
        )
        .unwrap();
        assert_eq!(("9", "Second", "1"), (plan.id.as_str(), plan.text.as_str(), plan.sender.id.as_str()));
        assert_eq!(Some("You"), plan.user_name.as_deref());
        // A conversation with one person is no group, whatever its title.
        assert_eq!(None, plan.group);
        assert!(plan.others.is_empty());
    }

    #[test]
    fn a_group_has_its_title_and_the_others_who_wrote() {
        let plan = plan(
            AppNotificationConversation::new("9")
                .set_title("Walkers")
                .set_group_conversation(true)
                .add_message(message("One", "1"))
                .add_message(message("Two", "2"))
                .add_message(message("Three", "1"))
                .add_message(message("Four", "3")),
        )
        .unwrap();
        assert_eq!("3", plan.sender.id);
        assert_eq!(Some(("Walkers".to_string(), None)), plan.group);
        assert_eq!(vec!["1", "2"], plan.others.iter().map(|other| other.id.as_str()).collect::<Vec<_>>());
    }

    /// The URIs are of absolute paths without a drive, which are paths of the file system on Unix
    /// only.
    #[cfg(unix)]
    #[test]
    fn the_picture_is_that_of_the_sender_else_of_the_conversation() {
        let ada = AppNotificationPerson::new("1", "Ada").set_image("file:///images/ada.png");
        let conversation = AppNotificationConversation::new("9").set_image("file:///images/chat.png");
        let with_sender =
            plan(conversation.clone().add_message(AppNotificationMessage::new("A").set_sender(ada))).unwrap();
        assert_eq!(Some(PathBuf::from("/images/ada.png")), with_sender.sender.image);
        let without = plan(conversation.clone().add_message(message("A", "1"))).unwrap();
        assert_eq!(Some(PathBuf::from("/images/chat.png")), without.sender.image);
        let group = plan(conversation.set_group_conversation(true).add_message(message("A", "1"))).unwrap();
        assert_eq!(None, group.sender.image);
        assert_eq!(Some((String::new(), Some(PathBuf::from("/images/chat.png")))), group.group);
    }
}
