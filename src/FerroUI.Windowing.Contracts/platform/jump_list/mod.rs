//! The jump list of the application: the shortcuts the platform shows on the application's icon
//! (#1276).
//!
//! Not from upstream: the names are those of the jump lists of WinUI (`JumpList`,
//! `JumpListItem`, `JumpListItemKind`, `JumpListSystemGroupKind`). An application loads its list
//! with [`JumpList::load_current`], changes its [`items`](JumpList::items_mut) and
//! [`saves`](JumpList::save) it; the platform shows the items where it shows the shortcuts of an
//! application:
//!
//! - Windows: the jump list of the taskbar button and the Start menu entry (the custom
//!   destination list of the shell): the tasks, and a category for each group.
//! - macOS: the dock menu of the application.
//! - Android: the dynamic shortcuts of the launcher (`ShortcutManager`).
//! - iOS: the quick actions of the home screen icon.
//!
//! Linux and the browser have no list an application changes while it runs (the actions of a
//! desktop entry and the shortcuts of a web manifest are static): [`JumpList::is_supported`] is
//! `false` there.
//!
//! The platforms implement [`IJumpListImpl`], which the application registers in the
//! [`FerroLocator`](ferroui_platform_core::FerroLocator) with `use_platform_jump_list()` of its platform.
//! Nothing registers one unless the application asks for it. When the user chooses an item, the
//! platform reports its arguments with [`JumpList::raise_item_invoked`], and the application
//! receives them through [`JumpList::item_invoked`].

mod list;

pub use list::{
    jump_list_impl, register_jump_list_impl, IJumpListImpl, JumpList, JumpListError, JumpListGroup, JumpListItem,
    JumpListItemInvokedEventArgs, JumpListItemKind, JumpListSystemGroupKind,
};

#[cfg(test)]
mod jump_list_tests;
