//! The jump list of the application as its dock menu on macOS (#1276).
//!
//! Not from upstream. The items of `JumpList` become the dock menu model of the application,
//! which the dock menu exporter of the platform (or a registered dock-menu hook) gives to the Dock:
//! each group below a disabled header with its name, then the tasks, after a separator when there
//! are groups; a separator of the list is a separator of the menu, and the description of an item is
//! its tool tip. Choosing an item reports its arguments with `JumpList::raise_item_invoked`: the
//! application is running when its dock menu is used.

use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_windowing_contracts::menu::{INativeMenuExporter, INativeMenuModel, NativeMenuItemModel, NativeMenuModel};
use ferroui_windowing_contracts::platform::jump_list::{
    IJumpListImpl, JumpList, JumpListError, JumpListItem, JumpListItemKind,
};
use std::cell::RefCell;
use std::rc::Rc;

type DockMenuHook = Rc<dyn Fn(Option<Rc<dyn INativeMenuModel>>) -> bool>;

ferroui_platform_core::ferro_thread_local! {
    static DOCK_MENU_HOOK: RefCell<Option<DockMenuHook>> = const { RefCell::new(None) };
}

/// Registers an optional host hook (e.g. `NativeDock::set_menu` in `ferroui-platform-integration`)
/// that receives dock menus produced by [`MacOSJumpList`].
pub fn register_jump_list_dock_menu_hook(hook: Option<DockMenuHook>) {
    DOCK_MENU_HOOK.with(|slot| *slot.borrow_mut() = hook);
}

/// The dock menu model of `list`.
pub fn dock_menu_model(list: &JumpList) -> Rc<NativeMenuModel> {
    let menu = Rc::new(NativeMenuModel::new());
    let groups = list.groups();
    let has_named_groups = groups.iter().any(|group| group.name.is_some());
    for group in &groups {
        match group.name {
            Some(name) => {
                let header = Rc::new(NativeMenuItemModel::new(name));
                header.set_is_enabled(false);
                menu.add_item(header);
            }
            None if has_named_groups => menu.add_item(Rc::new(NativeMenuItemModel::separator())),
            None => {}
        }
        for item in &group.items {
            match item.kind() {
                JumpListItemKind::Separator => menu.add_item(Rc::new(NativeMenuItemModel::separator())),
                JumpListItemKind::Arguments => menu.add_item(menu_item(item)),
            }
        }
    }
    menu
}

fn menu_item(item: &JumpListItem) -> Rc<NativeMenuItemModel> {
    let menu_item = Rc::new(NativeMenuItemModel::new(item.display_name()));
    if !item.description().is_empty() {
        menu_item.set_tool_tip(Some(item.description().to_string()));
    }
    let arguments = item.arguments().to_string();
    menu_item.set_on_click(Some(Rc::new(move || JumpList::raise_item_invoked(&arguments))));
    menu_item
}

/// The jump list service of macOS: the dock menu of the application. Registered by
/// `use_platform_jump_list()` of the desktop platform.
#[derive(Default)]
pub struct MacOSJumpList;

impl MacOSJumpList {
    /// The service of the application's dock menu.
    pub fn new() -> Self {
        Self
    }

    /// Registers the dock menu as the jump list service of the application.
    pub fn register() {
        ferroui_windowing_contracts::platform::jump_list::register_jump_list_impl(Rc::new(Self::new()));
    }
}

impl IJumpListImpl for MacOSJumpList {
    fn is_supported(&self) -> bool {
        DOCK_MENU_HOOK.with(|slot| slot.borrow().is_some())
            || FerroLocator::current()
                .get_service::<crate::FerroNativePlatform>()
                .and_then(|platform| platform.dock_menu_exporter())
                .is_some()
    }

    fn save(&self, list: &JumpList) -> Result<(), JumpListError> {
        let menu: Option<Rc<dyn INativeMenuModel>> =
            (!list.items().is_empty()).then(|| dock_menu_model(list) as Rc<dyn INativeMenuModel>);
        if let Some(hook) = DOCK_MENU_HOOK.with(|slot| slot.borrow().clone()) {
            if hook(menu.clone()) {
                return Ok(());
            }
        }
        if let Some(exporter) = FerroLocator::current()
            .get_service::<crate::FerroNativePlatform>()
            .and_then(|platform| platform.dock_menu_exporter())
        {
            exporter.set_native_menu(menu);
            return Ok(());
        }
        Err(JumpListError::NotSupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(menu: &NativeMenuModel) -> Vec<String> {
        menu.items()
            .into_iter()
            .map(|item| {
                if item.is_separator() {
                    return "-".to_string();
                }
                let header = item.header().unwrap_or_default();
                if item.is_enabled() {
                    header
                } else {
                    format!("[{header}]")
                }
            })
            .collect()
    }

    #[test]
    fn the_groups_are_below_their_headers_and_the_tasks_after_a_separator() {
        let mut list = JumpList::default();
        list.items_mut().push(JumpListItem::create_with_arguments("/compose", "New Message").with_description("Compose"));
        list.items_mut().push(JumpListItem::create_with_arguments("/alpha", "Project Alpha").with_group_name("Projects"));
        list.items_mut().push(JumpListItem::create_separator());
        list.items_mut().push(JumpListItem::create_with_arguments("/search", "Search"));
        let menu = dock_menu_model(&list);
        assert_eq!(headers(&menu), ["[Projects]", "Project Alpha", "-", "New Message", "-", "Search"]);
        let compose = menu.items().into_iter().nth(3).unwrap().tool_tip();
        assert_eq!(compose.as_deref(), Some("Compose"));
    }

    #[test]
    fn tasks_alone_have_no_separator_before_them() {
        let mut list = JumpList::default();
        list.items_mut().push(JumpListItem::create_with_arguments("/compose", "New Message"));
        list.items_mut().push(JumpListItem::create_with_arguments("/search", "Search"));
        assert_eq!(headers(&dock_menu_model(&list)), ["New Message", "Search"]);
    }
}
