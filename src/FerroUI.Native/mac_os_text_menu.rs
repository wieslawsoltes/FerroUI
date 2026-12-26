//! The context menu of a text view as the text menu of the platform (#1797, docs/porting/
//! native-text-services.md): an `NSMenu` of the native library (`IFrnTextMenu`, FrnTextMenu.mm)
//! shown as a context menu of the view of the top level at the request's anchor, with Look Up for
//! the selection, the standard edit items in the system's titles, Share and the Services of the
//! selected text. FerroUI keeps drawing the text and the selection; the items run the commands of
//! the request.

use crate::frn_string::to_c_string;
use crate::helpers::to_frn_rect;
use crate::interop::*;
use ferroui_windowing_contracts::platform::{ITextMenuImpl, TextMenuCommand, TextMenuCommands, TextMenuRequest};
use ferroui_geometry::Rect;
use ferroui_microcom::ComPtr;
use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::rc::{Rc, Weak};

/// The commands of the text menu and the items of the native menu that run them.
const COMMANDS: [(TextMenuCommands, FrnTextMenuCommand); 7] = [
    (TextMenuCommands::CUT, FrnTextMenuCommand::FrnTextMenuCommandCut),
    (TextMenuCommands::COPY, FrnTextMenuCommand::FrnTextMenuCommandCopy),
    (TextMenuCommands::PASTE, FrnTextMenuCommand::FrnTextMenuCommandPaste),
    (TextMenuCommands::SELECT_ALL, FrnTextMenuCommand::FrnTextMenuCommandSelectAll),
    (TextMenuCommands::UNDO, FrnTextMenuCommand::FrnTextMenuCommandUndo),
    (TextMenuCommands::REDO, FrnTextMenuCommand::FrnTextMenuCommandRedo),
    (TextMenuCommands::DELETE, FrnTextMenuCommand::FrnTextMenuCommandDelete),
];

/// The commands of a request as the native menu reads them: the bit `1 << item` of each.
pub(crate) fn native_commands(commands: TextMenuCommands) -> i32 {
    COMMANDS
        .iter()
        .filter(|(command, _)| commands.contains(*command))
        .fold(0, |bits, (_, item)| bits | 1 << item.0)
}

/// The command of an item of the native menu.
pub(crate) fn command_of(item: FrnTextMenuCommand) -> Option<TextMenuCommand> {
    Some(match item {
        FrnTextMenuCommand::FrnTextMenuCommandCut => TextMenuCommand::Cut,
        FrnTextMenuCommand::FrnTextMenuCommandCopy => TextMenuCommand::Copy,
        FrnTextMenuCommand::FrnTextMenuCommandPaste => TextMenuCommand::Paste,
        FrnTextMenuCommand::FrnTextMenuCommandSelectAll => TextMenuCommand::SelectAll,
        FrnTextMenuCommand::FrnTextMenuCommandUndo => TextMenuCommand::Undo,
        FrnTextMenuCommand::FrnTextMenuCommandRedo => TextMenuCommand::Redo,
        FrnTextMenuCommand::FrnTextMenuCommandDelete => TextMenuCommand::Delete,
        _ => return None,
    })
}

/// What the text menu asks of the native top level. The anchor is in device-independent pixels
/// of the top level, which are the points of its view.
pub(crate) trait INativeTextMenu {
    /// Opens the menu of `generation` on the next turn of the run loop; `false` when the view has
    /// no window.
    fn show(&self, anchor: Rect, commands: i32, selected_text: Option<&str>, editable: bool, generation: u64) -> bool;
    fn move_to(&self, anchor: Rect);
    /// Closes the menu without its `Closed`.
    fn hide(&self);
}

/// The text menu of the platform of a macOS top level.
pub(crate) struct MacTextMenu {
    native: Box<dyn INativeTextMenu>,
    /// The request of the open menu.
    request: RefCell<Option<TextMenuRequest>>,
    /// The number of the last menu shown: the events of an older menu are dropped.
    generation: Cell<u64>,
    /// The commands of the last menu shown: a command chosen in it and the text a service returns
    /// for its selection can come after it closed.
    invoked: RefCell<Option<Rc<dyn Fn(TextMenuCommand)>>>,
}

impl MacTextMenu {
    pub(crate) fn new(native: Box<dyn INativeTextMenu>) -> Self {
        Self { native, request: RefCell::new(None), generation: Cell::new(0), invoked: RefCell::new(None) }
    }

    /// The text menu over the native one of a top level.
    pub(crate) fn for_native(native: ComPtr<IFrnTextMenu>) -> Rc<Self> {
        Rc::new_cyclic(|menu| Self::new(Box::new(NativeTextMenu { native, menu: menu.clone() })))
    }

    /// The native menu of `generation` closed.
    pub(crate) fn closed(&self, generation: u64) {
        if generation != self.generation.get() {
            return;
        }
        let request = self.request.borrow_mut().take();
        if let Some(request) = request {
            (request.closed)();
        }
    }

    /// An item of the native menu of `generation` was chosen.
    pub(crate) fn command_invoked(&self, generation: u64, item: FrnTextMenuCommand) {
        if let Some(command) = command_of(item) {
            self.invoke(generation, command);
        }
    }

    /// A service returned `text` for the selection of the native menu of `generation`.
    pub(crate) fn replace_selection(&self, generation: u64, text: String) {
        self.invoke(generation, TextMenuCommand::Replace(text));
    }

    fn invoke(&self, generation: u64, command: TextMenuCommand) {
        if generation != self.generation.get() {
            return;
        }
        let invoked = self.invoked.borrow().clone();
        if let Some(invoked) = invoked {
            invoked(command);
        }
    }
}

impl ITextMenuImpl for MacTextMenu {
    fn show(&self, request: TextMenuRequest) -> bool {
        let commands = native_commands(request.commands);
        if commands == 0 && request.selected_text.is_none() {
            return false;
        }
        // A new request replaces the open one: the old one is told it closed, and the events of
        // its native menu are dropped.
        let previous = self.request.borrow_mut().take();
        if let Some(previous) = previous {
            (previous.closed)();
        }
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        *self.invoked.borrow_mut() = None;
        let shown = self.native.show(
            request.anchor,
            commands,
            request.selected_text.as_deref(),
            !request.is_read_only,
            generation,
        );
        if shown {
            *self.invoked.borrow_mut() = Some(request.invoked.clone());
            *self.request.borrow_mut() = Some(request);
        }
        shown
    }

    fn update_anchor(&self, anchor: Rect) {
        if self.is_open() {
            self.native.move_to(anchor);
        }
    }

    fn hide(&self) {
        let request = self.request.borrow_mut().take();
        if let Some(request) = request {
            self.native.hide();
            (request.closed)();
        }
    }

    fn is_open(&self) -> bool {
        self.request.borrow().is_some()
    }
}

/// The native menu of a top level (`IFrnTextMenu`).
struct NativeTextMenu {
    native: ComPtr<IFrnTextMenu>,
    menu: Weak<MacTextMenu>,
}

impl INativeTextMenu for NativeTextMenu {
    fn show(&self, anchor: Rect, commands: i32, selected_text: Option<&str>, editable: bool, generation: u64) -> bool {
        let events = IFrnTextMenuEvents::from_impl(TextMenuEvents { menu: self.menu.clone(), generation });
        let selected_text = selected_text.map(to_c_string);
        self.native
            .show_text_menu(to_frn_rect(anchor), commands, selected_text.as_deref(), editable, Some(&events))
            .is_ok()
    }

    fn move_to(&self, anchor: Rect) {
        self.native.move_text_menu(to_frn_rect(anchor));
    }

    fn hide(&self) {
        self.native.hide_text_menu();
    }
}

/// Receives the events of one native menu.
struct TextMenuEvents {
    menu: Weak<MacTextMenu>,
    generation: u64,
}

impl IFrnTextMenuEventsImpl for TextMenuEvents {
    fn closed(&self) {
        crate::callback_base::guard((), || {
            if let Some(menu) = self.menu.upgrade() {
                menu.closed(self.generation);
            }
        })
    }

    fn command_invoked(&self, command: FrnTextMenuCommand) {
        crate::callback_base::guard((), || {
            if let Some(menu) = self.menu.upgrade() {
                menu.command_invoked(self.generation, command);
            }
        })
    }

    fn replace_selection(&self, text: Option<&CStr>) {
        crate::callback_base::guard((), || {
            if let (Some(menu), Some(text)) = (self.menu.upgrade(), text) {
                menu.replace_selection(self.generation, text.to_string_lossy().into_owned());
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_windowing_contracts::platform::TextMenuKind;

    type Log = Rc<RefCell<Vec<String>>>;

    struct Native(Log, bool);

    impl INativeTextMenu for Native {
        fn show(&self, anchor: Rect, commands: i32, selected_text: Option<&str>, editable: bool, generation: u64) -> bool {
            self.0.borrow_mut().push(format!(
                "show {},{} {commands:b} {selected_text:?} editable={editable} #{generation}",
                anchor.x, anchor.y
            ));
            self.1
        }
        fn move_to(&self, anchor: Rect) {
            self.0.borrow_mut().push(format!("move {},{}", anchor.x, anchor.y));
        }
        fn hide(&self) {
            self.0.borrow_mut().push("hide".into());
        }
    }

    fn request(log: &Log, commands: TextMenuCommands, text: Option<&str>, is_read_only: bool) -> TextMenuRequest {
        let invoked_log = log.clone();
        let closed_log = log.clone();
        TextMenuRequest {
            anchor: Rect::new(10.0, 20.0, 0.0, 0.0),
            kind: TextMenuKind::Context,
            commands,
            selected_text: text.map(str::to_owned),
            is_read_only,
            invoked: Rc::new(move |command| invoked_log.borrow_mut().push(format!("invoked {command:?}"))),
            closed: Rc::new(move || closed_log.borrow_mut().push("closed".into())),
        }
    }

    #[test]
    fn the_commands_map_to_the_native_items_and_back() {
        let all = COMMANDS.iter().fold(TextMenuCommands::NONE, |set, (command, _)| set | *command);
        assert_eq!(native_commands(all), 0b1111_1110);
        assert_eq!(native_commands(TextMenuCommands::NONE), 0);
        assert_eq!(native_commands(TextMenuCommands::PASTE | TextMenuCommands::DELETE), 1 << 3 | 1 << 7);
        for (command, item) in COMMANDS {
            assert_eq!(native_commands(command), 1 << item.0);
            let back = command_of(item).expect("an item of a command");
            let expected = match item.0 {
                1 => TextMenuCommand::Cut,
                2 => TextMenuCommand::Copy,
                3 => TextMenuCommand::Paste,
                4 => TextMenuCommand::SelectAll,
                5 => TextMenuCommand::Undo,
                6 => TextMenuCommand::Redo,
                7 => TextMenuCommand::Delete,
                _ => unreachable!(),
            };
            assert_eq!(back, expected);
        }
        assert_eq!(command_of(FrnTextMenuCommand::FrnTextMenuCommandNone), None);
        assert_eq!(command_of(FrnTextMenuCommand(42)), None);
    }

    #[test]
    fn a_chosen_item_runs_its_command_after_the_close() {
        let log = Log::default();
        let menu = MacTextMenu::new(Box::new(Native(log.clone(), true)));
        let commands = TextMenuCommands::CUT | TextMenuCommands::COPY | TextMenuCommands::SELECT_ALL;
        assert!(menu.show(request(&log, commands, Some("word"), false)));
        assert!(menu.is_open());
        menu.update_anchor(Rect::new(5.0, 6.0, 0.0, 0.0));
        menu.closed(1);
        assert!(!menu.is_open());
        menu.command_invoked(1, FrnTextMenuCommand::FrnTextMenuCommandCopy);
        menu.command_invoked(1, FrnTextMenuCommand::FrnTextMenuCommandNone);
        // A service returns its text after the close.
        menu.replace_selection(1, "WORD".into());
        // Moving a closed menu does nothing.
        menu.update_anchor(Rect::new(7.0, 8.0, 0.0, 0.0));
        assert_eq!(
            *log.borrow(),
            [
                "show 10,20 10110 Some(\"word\") editable=true #1",
                "move 5,6",
                "closed",
                "invoked Copy",
                "invoked Replace(\"WORD\")",
            ]
        );
    }

    #[test]
    fn hiding_closes_once_and_the_late_close_of_the_native_menu_changes_nothing() {
        let log = Log::default();
        let menu = MacTextMenu::new(Box::new(Native(log.clone(), true)));
        assert!(menu.show(request(&log, TextMenuCommands::PASTE, None, true)));
        menu.hide();
        menu.hide();
        menu.closed(1);
        assert!(!menu.is_open());
        assert_eq!(*log.borrow(), ["show 10,20 1000 None editable=false #1", "hide", "closed"]);
    }

    #[test]
    fn a_new_request_replaces_the_open_one_and_drops_the_events_of_its_menu() {
        let log = Log::default();
        let menu = MacTextMenu::new(Box::new(Native(log.clone(), true)));
        assert!(menu.show(request(&log, TextMenuCommands::PASTE, None, false)));
        assert!(menu.show(request(&log, TextMenuCommands::COPY, Some("a"), false)));
        assert_eq!(log.borrow()[1], "closed");
        // The first menu's events come too late.
        menu.closed(1);
        menu.command_invoked(1, FrnTextMenuCommand::FrnTextMenuCommandPaste);
        assert!(menu.is_open());
        assert_eq!(log.borrow().len(), 3);

        // Nothing to show at all, and a top level without a window.
        assert!(!menu.show(request(&log, TextMenuCommands::NONE, None, false)));
        let refused = MacTextMenu::new(Box::new(Native(log.clone(), false)));
        assert!(!refused.show(request(&log, TextMenuCommands::COPY, None, false)));
        assert!(!refused.is_open());
        refused.command_invoked(1, FrnTextMenuCommand::FrnTextMenuCommandCopy);
        assert!(!log.borrow().iter().any(|line| line == "invoked Copy"));
    }
}
