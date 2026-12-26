//! The context menu of a Windows edit control as the text menu of the platform (#1798,
//! docs/porting/native-text-services.md): a popup menu of the system with the items and the order
//! of the menu an edit control shows (Undo, Cut, Copy, Paste, Delete, Select All), each enabled
//! when the text control can run it, opened with `TrackPopupMenuEx` at the pointer, or below the
//! caret for the keyboard, and closed with the command chosen (`TPM_RETURNCMD`). FerroUI keeps
//! drawing the text and the selection; the system draws the menu.
//!
//! The titles are the system's own when it has them: the edit control's menu is a resource of
//! `user32.dll`, localized through its language resources, and its items are found by the
//! commands an edit control gives them. When one of the six is missing, every title comes from
//! the string resources of the application's theme (`StringTextFlyoutCutText` and the others,
//! which an application can translate), and from English when the theme has none.
//!
//! The plain data and the decisions (the items, the titles, the placement, the chosen command)
//! are compiled and tested on every host; the menu itself is compiled for Windows only, with the
//! `text-menu` feature of the crate (opt-in, also through `ferroui-desktop/text-menu`): without
//! it the window does not offer the menu and the text controls show the menus of the framework,
//! so an application that does not ask for it does not link it.

// Without the menu the plain data has no caller but the tests.
#![cfg_attr(not(feature = "text-menu"), allow(dead_code))]

use ferroui_geometry::Rect;
use ferroui_windowing_contracts::platform::{TextMenuCommand, TextMenuCommands};

/// The messages an edit control runs for the items of its context menu: the item identifiers of
/// its menu resource.
const WM_CUT: u32 = 0x0300;
const WM_COPY: u32 = 0x0301;
const WM_PASTE: u32 = 0x0302;
const WM_CLEAR: u32 = 0x0303;
const WM_UNDO: u32 = 0x0304;
const EM_SETSEL: u32 = 0x00B1;
const EM_UNDO: u32 = 0x00C7;

/// An item of the edit control's context menu.
pub(crate) struct EditMenuItem {
    /// The identifier of the item in the menu this backend builds: the command it returns.
    pub id: u32,
    /// The command of the text control the item runs, and the set it is enabled by.
    pub command: TextMenuCommand,
    pub set: TextMenuCommands,
    /// The identifiers the item may have in the system's menu resource (Undo is `WM_UNDO` or
    /// `EM_UNDO`, depending on the version of the system).
    pub system_ids: &'static [u32],
    /// The string resource of the theme with the item's title, and the title without one.
    pub resource_key: &'static str,
    pub fallback: &'static str,
}

/// The items of the edit control's context menu, in its order.
pub(crate) static EDIT_MENU_ITEMS: [EditMenuItem; 6] = [
    EditMenuItem {
        id: WM_UNDO,
        command: TextMenuCommand::Undo,
        set: TextMenuCommands::UNDO,
        system_ids: &[WM_UNDO, EM_UNDO],
        resource_key: "StringTextFlyoutUndoText",
        fallback: "Undo",
    },
    EditMenuItem {
        id: WM_CUT,
        command: TextMenuCommand::Cut,
        set: TextMenuCommands::CUT,
        system_ids: &[WM_CUT],
        resource_key: "StringTextFlyoutCutText",
        fallback: "Cut",
    },
    EditMenuItem {
        id: WM_COPY,
        command: TextMenuCommand::Copy,
        set: TextMenuCommands::COPY,
        system_ids: &[WM_COPY],
        resource_key: "StringTextFlyoutCopyText",
        fallback: "Copy",
    },
    EditMenuItem {
        id: WM_PASTE,
        command: TextMenuCommand::Paste,
        set: TextMenuCommands::PASTE,
        system_ids: &[WM_PASTE],
        resource_key: "StringTextFlyoutPasteText",
        fallback: "Paste",
    },
    EditMenuItem {
        id: WM_CLEAR,
        command: TextMenuCommand::Delete,
        set: TextMenuCommands::DELETE,
        system_ids: &[WM_CLEAR],
        resource_key: "StringTextFlyoutDeleteText",
        fallback: "Delete",
    },
    EditMenuItem {
        id: EM_SETSEL,
        command: TextMenuCommand::SelectAll,
        set: TextMenuCommands::SELECT_ALL,
        system_ids: &[EM_SETSEL],
        resource_key: "StringTextFlyoutSelectAllText",
        fallback: "Select All",
    },
];

/// An entry of the menu: an item of [`EDIT_MENU_ITEMS`] by index, or a separator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuEntry {
    Item { index: usize, enabled: bool },
    Separator,
}

/// The entries of the menu for the commands a text control can run: every item of the edit
/// control, the ones it cannot run greyed, as an edit control shows them; a separator after
/// Undo and before Select All.
pub(crate) fn menu_entries(commands: TextMenuCommands) -> Vec<MenuEntry> {
    let item = |index: usize| MenuEntry::Item { index, enabled: commands.contains(EDIT_MENU_ITEMS[index].set) };
    vec![item(0), MenuEntry::Separator, item(1), item(2), item(3), item(4), MenuEntry::Separator, item(5)]
}

/// The command of the item `id` the menu returned, when the text control can run it; `None` for
/// a menu closed without a choice (0) or an item it cannot run.
pub(crate) fn command_for_id(id: u32, commands: TextMenuCommands) -> Option<TextMenuCommand> {
    EDIT_MENU_ITEMS
        .iter()
        .find(|item| item.id == id && id != 0)
        .filter(|item| commands.contains(item.set))
        .map(|item| item.command.clone())
}

/// The titles of the items, in the order of [`EDIT_MENU_ITEMS`]: the system's (`system` reads
/// the title of an identifier from its menu resource) when it has all of them, else the theme's
/// (`framework` reads a string resource) or English. A title of the theme is plain text: its `&`
/// is escaped so that the menu does not take it for a mnemonic.
pub(crate) fn menu_titles(
    system: impl Fn(u32) -> Option<String>,
    framework: impl Fn(&str) -> Option<String>,
) -> [String; 6] {
    let system_titles = EDIT_MENU_ITEMS.each_ref().map(|item| {
        item.system_ids.iter().find_map(|&id| system(id).filter(|title| !title.trim().is_empty()))
    });
    if system_titles.iter().all(Option::is_some) {
        return system_titles.map(Option::unwrap_or_default);
    }
    EDIT_MENU_ITEMS.each_ref().map(|item| {
        framework(item.resource_key)
            .filter(|title| !title.is_empty())
            .map(|title| title.replace('&', "&&"))
            .unwrap_or_else(|| item.fallback.to_owned())
    })
}

/// Where the menu opens, in client pixels of the window: `point` is the corner of the menu (the
/// pointer, or the bottom-left corner of the caret or the selection), and `exclude` the anchor,
/// which the system keeps the menu off when it moves it to fit the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MenuPlacement {
    pub point: (i32, i32),
    /// Left, top, right and bottom.
    pub exclude: (i32, i32, i32, i32),
}

/// The placement of the menu for an anchor in device-independent pixels of the top level at a
/// render scaling.
pub(crate) fn menu_placement(anchor: Rect, scaling: f64) -> MenuPlacement {
    let pixels = |value: f64| (value * scaling).round() as i32;
    let (left, top, right, bottom) = (pixels(anchor.x), pixels(anchor.y), pixels(anchor.right()), pixels(anchor.bottom()));
    MenuPlacement { point: (left, bottom), exclude: (left, top, right, bottom) }
}

#[cfg(all(windows, feature = "text-menu"))]
pub(crate) use native::Win32TextMenu;

#[cfg(all(windows, feature = "text-menu"))]
pub use native::register_text_menu_resource_lookup;

#[cfg(all(windows, feature = "text-menu"))]
mod native {
    use super::{command_for_id, menu_entries, menu_placement, menu_titles, MenuEntry, EDIT_MENU_ITEMS};
    use crate::window_impl::WindowImpl;
    use ferroui_geometry::Rect;
    use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
    use ferroui_windowing_contracts::platform::{ITextMenuImpl, ITopLevelImpl, TextMenuRequest};
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;

    type ResourceLookup = Rc<dyn Fn(&str) -> Option<String>>;

    ferroui_platform_core::ferro_thread_local! {
        static TEXT_MENU_RESOURCE_LOOKUP: RefCell<Option<ResourceLookup>> = const { RefCell::new(None) };
    }

    pub fn register_text_menu_resource_lookup(lookup: Option<ResourceLookup>) {
        TEXT_MENU_RESOURCE_LOOKUP.with(|slot| *slot.borrow_mut() = lookup);
    }

    /// The identifier of the edit control's context menu among the menu resources of
    /// `user32.dll`.
    const EDIT_MENU_RESOURCE: usize = 1;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The titles of the system's edit control menu, read by item identifier from the menu
    /// resource of `user32.dll` in the language of the user interface.
    fn titles() -> [String; 6] {
        let module_name = wide("user32.dll");
        // SAFETY: a null-terminated name; `user32.dll` is loaded in every process with windows.
        let module = unsafe { GetModuleHandleW(module_name.as_ptr()) };
        let resource = if module.is_null() {
            std::ptr::null_mut()
        } else {
            // SAFETY: a loaded module and an integer resource identifier, as `MAKEINTRESOURCE`
            // makes it.
            unsafe { wm::LoadMenuW(module, EDIT_MENU_RESOURCE as *const u16) }
        };
        let system = |id: u32| {
            if resource.is_null() {
                return None;
            }
            let mut buffer = [0u16; 128];
            // SAFETY: a live menu and a buffer of the length given.
            let length =
                unsafe { wm::GetMenuStringW(resource, id, buffer.as_mut_ptr(), buffer.len() as i32, wm::MF_BYCOMMAND) };
            (length > 0).then(|| String::from_utf16_lossy(&buffer[..length as usize]))
        };
        let lookup = TEXT_MENU_RESOURCE_LOOKUP.with(|slot| slot.borrow().clone());
        let framework = |key: &str| lookup.as_ref().and_then(|f| f(key));
        let titles = menu_titles(system, framework);
        if !resource.is_null() {
            // SAFETY: the menu loaded above, not shown.
            unsafe { wm::DestroyMenu(resource) };
        }
        titles
    }

    /// The text menu of the platform of a Win32 window (and of a popup, which is one).
    pub(crate) struct Win32TextMenu {
        this: Weak<Win32TextMenu>,
        window: Weak<WindowImpl>,
        /// The request of the menu that is about to open or is open.
        request: RefCell<Option<TextMenuRequest>>,
        /// Counts the requests and the closes, so that a menu that a newer request or `hide`
        /// replaced while it was open does not run its choice.
        generation: Cell<u64>,
        /// Whether the system's menu loop runs (`TrackPopupMenuEx` has not returned).
        tracking: Cell<bool>,
    }

    impl Win32TextMenu {
        pub(crate) fn new(window: Weak<WindowImpl>) -> Rc<Self> {
            Rc::new_cyclic(|this| Self {
                this: this.clone(),
                window,
                request: RefCell::new(None),
                generation: Cell::new(0),
                tracking: Cell::new(false),
            })
        }

        /// Closes the request that is pending or open: the system's menu loop ends, and the
        /// request's `closed` runs.
        fn close_current(&self) {
            self.generation.set(self.generation.get().wrapping_add(1));
            if self.tracking.get() {
                // SAFETY: no arguments; ends the menu loop of this thread.
                unsafe { wm::EndMenu() };
            }
            let request = self.request.borrow_mut().take();
            if let Some(request) = request {
                (request.closed)();
            }
        }

        /// Opens the menu of the request `generation`, runs the system's menu loop, and runs the
        /// chosen command, then `closed`.
        fn track(&self, generation: u64) {
            if self.generation.get() != generation {
                return;
            }
            let Some((anchor, commands)) = self.request.borrow().as_ref().map(|request| (request.anchor, request.commands))
            else {
                return;
            };
            let Some(window) = self.window.upgrade().filter(|window| window.hwnd() != 0) else {
                self.close_current();
                return;
            };
            let hwnd = window.hwnd();
            let placement = menu_placement(anchor, window.render_scaling());
            drop(window);

            // SAFETY: no arguments.
            let menu = unsafe { wm::CreatePopupMenu() };
            if menu.is_null() {
                self.close_current();
                return;
            }
            let titles = titles();
            for entry in menu_entries(commands) {
                match entry {
                    MenuEntry::Separator => {
                        // SAFETY: a live menu; a separator has no title.
                        unsafe { wm::AppendMenuW(menu, wm::MF_SEPARATOR, 0, std::ptr::null()) };
                    }
                    MenuEntry::Item { index, enabled } => {
                        let title = wide(&titles[index]);
                        let flags = wm::MF_STRING | if enabled { wm::MF_ENABLED } else { wm::MF_GRAYED };
                        // SAFETY: a live menu and a null-terminated title, copied by the call.
                        unsafe { wm::AppendMenuW(menu, flags, EDIT_MENU_ITEMS[index].id as usize, title.as_ptr()) };
                    }
                }
            }

            let to_screen = |x: i32, y: i32| {
                let mut point = POINT { x, y };
                // SAFETY: a window of this thread and a point the call rewrites.
                unsafe { ClientToScreen(hwnd as _, &mut point) };
                point
            };
            let point = to_screen(placement.point.0, placement.point.1);
            let (left, top, right, bottom) = placement.exclude;
            let (top_left, bottom_right) = (to_screen(left, top), to_screen(right, bottom));
            let params = wm::TPMPARAMS {
                cbSize: std::mem::size_of::<wm::TPMPARAMS>() as u32,
                rcExclude: RECT { left: top_left.x, top: top_left.y, right: bottom_right.x, bottom: bottom_right.y },
            };
            // The menu opens below the anchor (above it where the screen has no room), aligned
            // as the system aligns drop-down menus for the user's handedness.
            // SAFETY: a system metric.
            let align = if unsafe { wm::GetSystemMetrics(wm::SM_MENUDROPALIGNMENT) } != 0 {
                wm::TPM_RIGHTALIGN
            } else {
                wm::TPM_LEFTALIGN
            };
            let flags =
                wm::TPM_RETURNCMD | wm::TPM_NONOTIFY | wm::TPM_RIGHTBUTTON | wm::TPM_TOPALIGN | wm::TPM_VERTICAL | align;

            self.tracking.set(true);
            // SAFETY: a live menu and window of this thread; the window procedure and the
            // dispatcher run during the call, which may call `show` or `hide` (handled through
            // `generation`); no borrow of the request is held.
            let chosen = unsafe { wm::TrackPopupMenuEx(menu, flags, point.x, point.y, hwnd as _, &params) };
            self.tracking.set(false);
            // SAFETY: the menu created above, closed.
            unsafe { wm::DestroyMenu(menu) };

            if self.generation.get() != generation {
                // `hide` or a newer request closed it and ran its `closed`.
                return;
            }
            self.generation.set(generation.wrapping_add(1));
            let Some(request) = self.request.borrow_mut().take() else {
                return;
            };
            if let Some(command) = command_for_id(chosen as u32, request.commands) {
                (request.invoked)(command);
            }
            (request.closed)();
        }
    }

    impl ITextMenuImpl for Win32TextMenu {
        /// Opens the menu after the context request returns (the system's menu loop is modal):
        /// the text control records the open menu first, and runs the command after.
        fn show(&self, request: TextMenuRequest) -> bool {
            if !self.window.upgrade().is_some_and(|window| window.hwnd() != 0) {
                return false;
            }
            // A new request replaces the open one: the old one is told it closed.
            self.close_current();
            *self.request.borrow_mut() = Some(request);
            let generation = self.generation.get();
            let this = self.this.clone();
            Dispatcher::ui_thread().post_local(
                move || {
                    if let Some(this) = this.upgrade() {
                        this.track(generation);
                    }
                },
                DispatcherPriority::NORMAL,
            );
            true
        }

        /// A menu of the system does not move once open; a menu about to open opens at the new
        /// anchor.
        fn update_anchor(&self, anchor: Rect) {
            if self.tracking.get() {
                return;
            }
            if let Some(request) = self.request.borrow_mut().as_mut() {
                request.anchor = anchor;
            }
        }

        fn hide(&self) {
            if self.request.borrow().is_some() {
                self.close_current();
            }
        }

        fn is_open(&self) -> bool {
            self.request.borrow().is_some()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles_of(entries: &[MenuEntry]) -> Vec<Option<(&'static str, bool)>> {
        entries
            .iter()
            .map(|entry| match *entry {
                MenuEntry::Item { index, enabled } => Some((EDIT_MENU_ITEMS[index].fallback, enabled)),
                MenuEntry::Separator => None,
            })
            .collect()
    }

    #[test]
    fn the_menu_has_the_items_and_order_of_an_edit_control() {
        let commands = TextMenuCommands::COPY | TextMenuCommands::SELECT_ALL | TextMenuCommands::REDO;
        assert_eq!(
            titles_of(&menu_entries(commands)),
            vec![
                Some(("Undo", false)),
                None,
                Some(("Cut", false)),
                Some(("Copy", true)),
                Some(("Paste", false)),
                Some(("Delete", false)),
                None,
                Some(("Select All", true)),
            ]
        );
        let all = TextMenuCommands::UNDO
            | TextMenuCommands::CUT
            | TextMenuCommands::COPY
            | TextMenuCommands::PASTE
            | TextMenuCommands::DELETE
            | TextMenuCommands::SELECT_ALL;
        assert!(menu_entries(all).iter().all(|entry| !matches!(entry, MenuEntry::Item { enabled: false, .. })));
    }

    #[test]
    fn the_chosen_item_is_the_command_of_the_text_control() {
        let all = TextMenuCommands::UNDO
            | TextMenuCommands::CUT
            | TextMenuCommands::COPY
            | TextMenuCommands::PASTE
            | TextMenuCommands::DELETE
            | TextMenuCommands::SELECT_ALL;
        assert_eq!(command_for_id(0x0304, all), Some(TextMenuCommand::Undo));
        assert_eq!(command_for_id(0x0300, all), Some(TextMenuCommand::Cut));
        assert_eq!(command_for_id(0x0301, all), Some(TextMenuCommand::Copy));
        assert_eq!(command_for_id(0x0302, all), Some(TextMenuCommand::Paste));
        assert_eq!(command_for_id(0x0303, all), Some(TextMenuCommand::Delete));
        assert_eq!(command_for_id(0x00B1, all), Some(TextMenuCommand::SelectAll));
        // Closed without a choice, an identifier of no item, an item the control cannot run.
        assert_eq!(command_for_id(0, all), None);
        assert_eq!(command_for_id(0x00C7, all), None);
        assert_eq!(command_for_id(0x0300, TextMenuCommands::COPY), None);
        // Redo is not an item of an edit control's menu.
        assert!(EDIT_MENU_ITEMS.iter().all(|item| item.command != TextMenuCommand::Redo));
    }

    #[test]
    fn the_titles_are_the_systems_when_it_has_all_of_them() {
        // A system whose Undo item is `EM_UNDO`.
        let system = |id: u32| match id {
            0x00C7 => Some("&Rückgängig".to_owned()),
            0x0300 => Some("&Ausschneiden".to_owned()),
            0x0301 => Some("&Kopieren".to_owned()),
            0x0302 => Some("&Einfügen".to_owned()),
            0x0303 => Some("&Löschen".to_owned()),
            0x00B1 => Some("&Alles markieren".to_owned()),
            _ => None,
        };
        let titles = menu_titles(system, |_| Some("theme".to_owned()));
        assert_eq!(titles[0], "&Rückgängig");
        assert_eq!(titles[5], "&Alles markieren");
    }

    #[test]
    fn the_titles_are_the_themes_when_the_system_lacks_one() {
        let system = |id: u32| (id == 0x0300).then(|| "Cu&t".to_owned());
        let framework = |key: &str| match key {
            "StringTextFlyoutCutText" => Some("Cut & keep".to_owned()),
            "StringTextFlyoutCopyText" => Some(String::new()),
            _ => None,
        };
        let titles = menu_titles(system, framework);
        assert_eq!(titles, ["Undo", "Cut && keep", "Copy", "Paste", "Delete", "Select All"].map(str::to_owned));
        assert_eq!(menu_titles(|_| None, |_| None)[4], "Delete");
    }

    #[test]
    fn the_menu_opens_at_the_pointer_or_below_the_caret_in_pixels() {
        // A pointer: a point.
        let at_pointer = menu_placement(Rect::new(10.0, 20.0, 0.0, 0.0), 1.5);
        assert_eq!(at_pointer, MenuPlacement { point: (15, 30), exclude: (15, 30, 15, 30) });
        // The caret: below it, with the caret kept clear.
        let at_caret = menu_placement(Rect::new(10.0, 20.0, 1.0, 16.0), 1.25);
        assert_eq!(at_caret, MenuPlacement { point: (13, 45), exclude: (13, 25, 14, 45) });
    }
}
