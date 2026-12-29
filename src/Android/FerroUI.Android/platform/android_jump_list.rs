//! The jump list of the application as the dynamic shortcuts of the launcher on Android (#1276).
//!
//! Not from upstream. The items of `JumpList` become the dynamic shortcuts of the application
//! (`ShortcutManager.setDynamicShortcuts`, `ShortcutHelper.java`): the groups in their order,
//! then the tasks, as the launcher has no groups; the display name is the short label and the
//! description the long label; a separator is left out. The launcher shows as many as
//! `getMaxShortcutCountPerActivity` allows (the first ones) and has no list of the system. A
//! shortcut starts the launch activity with the item's arguments in an extra of its intent, which
//! the activity reports with `JumpList::raise_item_invoked`, also for the shortcut that started
//! the application.

use crate::ferro_android_application::FerroAndroidApplication;
use crate::interop::java::{call_static_boolean, call_static_object, new_string_array, string_of, JavaClass, JavaValue};
use crate::interop::natives::register_shortcut_natives;
use ferroui_windowing_contracts::platform::jump_list::{IJumpListImpl, JumpList, JumpListError, JumpListItemKind};

/// The Java side of the jump list.
pub(crate) const SHORTCUT_HELPER: &str = "org/ferroui/android/ShortcutHelper";

/// The shortcuts of `list`: the arguments, the short label and the long label of each, in their
/// order.
pub(crate) fn shortcuts(list: &JumpList) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut arguments = Vec::new();
    let mut labels = Vec::new();
    let mut long_labels = Vec::new();
    for item in list.groups().into_iter().flat_map(|group| group.items) {
        if item.kind() != JumpListItemKind::Arguments {
            continue;
        }
        arguments.push(item.arguments().to_string());
        labels.push(item.display_name().to_string());
        let long_label = if item.description().is_empty() { item.display_name() } else { item.description() };
        long_labels.push(long_label.to_string());
    }
    (arguments, labels, long_labels)
}

/// The jump list service of Android: the dynamic shortcuts of the launcher. Registered by
/// `use_platform_jump_list()` of the Android platform.
#[derive(Default)]
pub struct AndroidJumpList;

impl AndroidJumpList {
    /// The service of the application's shortcuts.
    pub fn new() -> Self {
        Self
    }

    /// Registers the dynamic shortcuts as the jump list service of the application, and has the
    /// activity report the shortcut the user chooses (the one that started the application
    /// first, when there is one).
    pub fn register() {
        let helper = JavaClass::find(SHORTCUT_HELPER);
        register_shortcut_natives(&helper);
        ferroui_windowing_contracts::platform::jump_list::register_jump_list_impl(std::rc::Rc::new(Self::new()));
        if let Some(arguments) = call_static_object(&helper, "enable", "()Ljava/lang/String;", &[]) {
            JumpList::raise_item_invoked(&string_of(&arguments));
        }
    }
}

impl IJumpListImpl for AndroidJumpList {
    fn is_supported(&self) -> bool {
        FerroAndroidApplication::try_context().is_some_and(|context| {
            call_static_boolean(
                &JavaClass::find(SHORTCUT_HELPER),
                "isSupported",
                "(Landroid/content/Context;)Z",
                &[JavaValue::Object(Some(&context))],
            )
        })
    }

    fn save(&self, list: &JumpList) -> Result<(), JumpListError> {
        let context = FerroAndroidApplication::try_context().ok_or(JumpListError::NotSupported)?;
        let (arguments, labels, long_labels) = shortcuts(list);
        let (arguments, labels, long_labels) =
            (new_string_array(&arguments), new_string_array(&labels), new_string_array(&long_labels));
        let saved = call_static_boolean(
            &JavaClass::find(SHORTCUT_HELPER),
            "setShortcuts",
            "(Landroid/content/Context;[Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;)Z",
            &[
                JavaValue::Object(Some(&context)),
                JavaValue::Object(Some(&arguments)),
                JavaValue::Object(Some(&labels)),
                JavaValue::Object(Some(&long_labels)),
            ],
        );
        if saved {
            Ok(())
        } else {
            Err(JumpListError::Failed("the shortcut manager refused the shortcuts".into()))
        }
    }
}
