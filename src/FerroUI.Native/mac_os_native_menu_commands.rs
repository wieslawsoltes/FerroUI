use crate::helpers::ComResultExt;
use crate::interop::*;
use ferroui_microcom::ComPtr;
use ferroui_windowing_contracts::platform::INativeApplicationCommands;

/// The application-level commands of the macOS application menu.
pub struct MacOSNativeMenuCommands {
    commands: ComPtr<IFrnApplicationCommands>,
}

impl MacOSNativeMenuCommands {
    pub(crate) fn new(commands: ComPtr<IFrnApplicationCommands>) -> Self {
        Self { commands }
    }
}

impl INativeApplicationCommands for MacOSNativeMenuCommands {
    fn show_app(&self) {
        self.commands.unhide_app().check();
    }

    fn hide_app(&self) {
        self.commands.hide_app().check();
    }

    fn show_all(&self) {
        self.commands.show_all().check();
    }

    fn hide_others(&self) {
        self.commands.hide_others().check();
    }
}
