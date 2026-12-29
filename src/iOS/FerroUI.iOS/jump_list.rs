//! The jump list of the application as the quick actions of its home screen icon on iOS (#1276).
//!
//! Not from upstream. The items of `JumpList` become the dynamic shortcut items of the
//! application (`UIApplication.shortcutItems`): the groups in their order, then the tasks, as iOS
//! has no groups; the display name is the title of the action and the description its subtitle;
//! a separator is left out. The type of a shortcut item is the item's arguments. The home screen
//! shows the first items only (four, with the static items of the application's Info.plist first)
//! and has no list of the system.
//!
//! An action the user chooses while the application runs comes to the scene delegate
//! (`windowScene:performActionForShortcutItem:completionHandler:`), which the service adds to the
//! delegate's class when the application registers it, so that an application without the jump
//! list has no handler; an action that starts the application comes with the options the scene is
//! connected with. Both report the item's arguments with `JumpList::raise_item_invoked`.

use crate::ferro_scene_delegate::{FerroSceneDelegate, CONNECTION_OPTIONS_OBSERVER};
use ferroui_windowing_contracts::platform::jump_list::{IJumpListImpl, JumpList, JumpListError, JumpListItemKind};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{msg_send, sel, ClassType, MainThreadMarker};
use objc2_foundation::{NSArray, NSString};
use objc2_ui_kit::{UIApplication, UISceneConnectionOptions};

/// The items of `list` as iOS shows them: the type (the arguments), the title and the subtitle of
/// each action, in their order.
pub(crate) fn shortcut_items(list: &JumpList) -> Vec<(&str, &str, &str)> {
    list.groups()
        .into_iter()
        .flat_map(|group| group.items)
        .filter(|item| item.kind() == JumpListItemKind::Arguments)
        .map(|item| (item.arguments(), item.display_name(), item.description()))
        .collect()
}

/// Reports the shortcut item the user chose.
fn invoked(item: &AnyObject) {
    // SAFETY: `type` of `UIApplicationShortcutItem`, a string.
    let arguments: Retained<NSString> = unsafe { msg_send![item, type] };
    JumpList::raise_item_invoked(&arguments.to_string());
}

/// `windowScene:performActionForShortcutItem:completionHandler:` of the scene delegate.
unsafe extern "C-unwind" fn perform_action(
    _this: &AnyObject,
    _cmd: Sel,
    _scene: &AnyObject,
    item: &AnyObject,
    completion: &block2::DynBlock<dyn Fn(Bool)>,
) {
    invoked(item);
    completion.call((Bool::YES,));
}

/// The shortcut item a scene is connected with: the action that started the application.
fn connected_with(options: &UISceneConnectionOptions) {
    // SAFETY: `shortcutItem` of the connection options, an item or nil.
    let item: Option<Retained<AnyObject>> = unsafe { msg_send![options, shortcutItem] };
    if let Some(item) = item {
        invoked(&item);
    }
}

/// The jump list service of iOS: the quick actions of the home screen icon. Registered by
/// `use_platform_jump_list()` of the iOS platform.
#[derive(Default)]
pub struct IosJumpList;

impl IosJumpList {
    /// The service of the application's quick actions.
    pub fn new() -> Self {
        Self
    }

    /// Registers the quick actions as the jump list service of the application, and has the
    /// scene delegate report the actions the user chooses.
    pub fn register() {
        let selector = sel!(windowScene:performActionForShortcutItem:completionHandler:);
        // SAFETY: the function has the parameters of the method (the object, the selector, the
        // scene, the item and the block), which the types say: no result, three objects and a
        // block. A class that has the method already keeps it.
        unsafe {
            let imp: Imp = std::mem::transmute(perform_action as *const ());
            let class = FerroSceneDelegate::class() as *const AnyClass as *mut AnyClass;
            objc2::ffi::class_addMethod(class, selector, imp, c"v@:@@@?".as_ptr());
        }
        let _ = CONNECTION_OPTIONS_OBSERVER.set(connected_with);
        ferroui_windowing_contracts::platform::jump_list::register_jump_list_impl(std::rc::Rc::new(Self::new()));
    }
}

impl IJumpListImpl for IosJumpList {
    fn is_supported(&self) -> bool {
        AnyClass::get(c"UIApplicationShortcutItem").is_some()
    }

    fn save(&self, list: &JumpList) -> Result<(), JumpListError> {
        let mtm = MainThreadMarker::new().ok_or(JumpListError::Failed("not on the main thread".into()))?;
        let class = AnyClass::get(c"UIApplicationShortcutItem").ok_or(JumpListError::NotSupported)?;
        let items: Vec<Retained<AnyObject>> = shortcut_items(list)
            .into_iter()
            .filter_map(|(kind, title, subtitle)| {
                let (kind, title) = (NSString::from_str(kind), NSString::from_str(title));
                let subtitle = (!subtitle.is_empty()).then(|| NSString::from_str(subtitle));
                let no_object: Option<&AnyObject> = None;
                // SAFETY: the initializer of `UIApplicationShortcutItem`: a type and a title,
                // a subtitle or nil, no icon and no user information.
                unsafe {
                    let item: Allocated<AnyObject> = msg_send![class, alloc];
                    msg_send![item, initWithType: &*kind, localizedTitle: &*title,
                        localizedSubtitle: subtitle.as_deref(), icon: no_object, userInfo: no_object]
                }
            })
            .collect();
        let array = NSArray::from_retained_slice(&items);
        let application = UIApplication::sharedApplication(mtm);
        // SAFETY: `setShortcutItems:` takes an array of shortcut items, on the main thread.
        unsafe {
            let _: () = msg_send![&application, setShortcutItems: &*array];
        }
        Ok(())
    }
}
