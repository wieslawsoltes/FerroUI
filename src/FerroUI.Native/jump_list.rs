//! The jump list of the application as its dock menu on macOS (#1276).
//!
//! Not from upstream. The items of `JumpList` become the dock menu of the application
//! (`NativeDock.Menu`), which the dock menu exporter of the platform gives to the Dock: each group
//! below a disabled header with its name, then the tasks, after a separator when there are
//! groups; a separator of the list is a separator of the menu, and the description of an item is
//! its tool tip. Choosing an item reports its arguments with `JumpList::raise_item_invoked`: the
//! application is running when its dock menu is used. The jump list replaces the dock menu the
//! application set; the Dock adds its own items below it. The list of the system
//! (`SystemGroupKind`) is the Dock's list of recent documents, which the application's document
//! controller keeps: it is not set here.

use ferroui_base::platform::jump_list::{IJumpListImpl, JumpList, JumpListError, JumpListItem, JumpListItemKind};
use ferroui_base::Ref;
use ferroui_controls::{Application, NativeDock, NativeMenu, NativeMenuItem, NativeMenuItemSeparator};

/// The dock menu of `list`.
pub(crate) fn dock_menu(list: &JumpList) -> Ref<NativeMenu> {
    let menu = NativeMenu::new();
    let groups = list.groups();
    let has_named_groups = groups.iter().any(|group| group.name.is_some());
    for group in &groups {
        match group.name {
            Some(name) => {
                let header = NativeMenuItem::with_header(name);
                header.set_is_enabled(false);
                menu.add(header);
            }
            None if has_named_groups => menu.add(NativeMenuItemSeparator::new()),
            None => {}
        }
        for item in &group.items {
            match item.kind() {
                JumpListItemKind::Separator => menu.add(NativeMenuItemSeparator::new()),
                JumpListItemKind::Arguments => menu.add(menu_item(item)),
            }
        }
    }
    menu
}

fn menu_item(item: &JumpListItem) -> Ref<NativeMenuItem> {
    let menu_item = NativeMenuItem::with_header(item.display_name());
    if !item.description().is_empty() {
        menu_item.set_tool_tip(Some(item.description().to_string()));
    }
    let arguments = item.arguments().to_string();
    menu_item.click(move |_| JumpList::raise_item_invoked(&arguments)).detach();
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
        ferroui_base::platform::jump_list::register_jump_list_impl(std::rc::Rc::new(Self::new()));
    }
}

impl IJumpListImpl for MacOSJumpList {
    fn is_supported(&self) -> bool {
        Application::current().is_some()
    }

    fn save(&self, list: &JumpList) -> Result<(), JumpListError> {
        let application = Application::current().ok_or(JumpListError::NotSupported)?;
        let menu = (!list.items().is_empty()).then(|| dock_menu(list));
        NativeDock::set_menu(&application, menu);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(menu: &NativeMenu) -> Vec<String> {
        menu.iter()
            .map(|item| {
                if item.clone().cast::<NativeMenuItemSeparator>().is_some() {
                    return "-".to_string();
                }
                let item = item.cast::<NativeMenuItem>().expect("a menu item");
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
        let menu = dock_menu(&list);
        assert_eq!(headers(&menu), ["[Projects]", "Project Alpha", "-", "New Message", "-", "Search"]);
        let compose = menu.iter().nth(3).and_then(|item| item.cast::<NativeMenuItem>()).unwrap().tool_tip();
        assert_eq!(compose.as_deref(), Some("Compose"));
    }

    #[test]
    fn tasks_alone_have_no_separator_before_them() {
        let mut list = JumpList::default();
        list.items_mut().push(JumpListItem::create_with_arguments("/compose", "New Message"));
        list.items_mut().push(JumpListItem::create_with_arguments("/search", "Search"));
        assert_eq!(headers(&dock_menu(&list)), ["New Message", "Search"]);
    }
}
