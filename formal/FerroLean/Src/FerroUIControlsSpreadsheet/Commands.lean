/-!
  # FerroUI.Controls.Spreadsheet: the keys of commands

  The keys in the table of `commands.rs`, with the modifiers in one order. The command for a key that
  is pressed is the first one of the table that has it.
-/

namespace FerroLean.Src.FerroUIControlsSpreadsheet.Commands

def shortcuts : List String := [
  "Ctrl+N", "Ctrl+O", "Ctrl+S", "Ctrl+Shift+S", "F12", "Ctrl+P", "Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z",
  "Ctrl+Shift+V", "Alt+Ctrl+V", "Ctrl+B", "Ctrl+D2", "Ctrl+I", "Ctrl+D3", "Ctrl+U", "Ctrl+D4", "Ctrl+D5",
  "Ctrl+Shift+OemMinus", "Ctrl+Shift+D7", "Alt+Ctrl+Tab", "Alt+Ctrl+Shift+Tab", "Ctrl+Shift+Oem3",
  "Ctrl+Shift+D1", "Ctrl+Shift+D4", "Ctrl+Shift+D3", "Ctrl+Shift+D2", "Ctrl+Shift+D5", "Ctrl+Shift+D6",
  "Ctrl+Shift+OemPlus", "Ctrl+Add", "Ctrl+OemMinus", "Ctrl+Subtract", "Ctrl+D9", "Ctrl+Shift+D9", "Ctrl+D0",
  "Ctrl+Shift+D0", "Ctrl+D1", "Shift+F11", "Ctrl+PageDown", "Ctrl+PageUp", "Alt+OemPlus", "Ctrl+D", "Ctrl+R",
  "Ctrl+E", "Ctrl+Shift+L", "Alt+Ctrl+L", "Ctrl+F", "Ctrl+H", "Shift+F4", "Ctrl+G", "F5", "Ctrl+Shift+O",
  "Alt+OemSemicolon", "Ctrl+Shift+D8", "Ctrl+Multiply", "Ctrl+OemOpenBrackets", "Ctrl+OemCloseBrackets",
  "Ctrl+T", "Ctrl+L", "Alt+F1", "Ctrl+K", "Shift+F3", "Ctrl+F3", "Ctrl+Shift+F3", "Ctrl+Oem3", "F9",
  "Alt+Ctrl+F9", "Alt+Shift+Right", "Alt+Shift+Left", "Shift+F2", "Ctrl+Shift+U", "Alt+Ctrl+OemPlus",
  "Alt+Ctrl+OemMinus", "Ctrl+Shift+T", "Alt+F5", "Alt+Ctrl+F5"]

/-- `commands.rs`: no two spreadsheet commands have the same keys, so none of the 77 shortcuts is hidden by
    another one. -/
theorem spreadsheet_shortcuts_are_all_reached (index : Nat) (h : index < shortcuts.length) :
    shortcuts.idxOf shortcuts[index] = index :=
  List.Nodup.idxOf_getElem (by decide) index h

end FerroLean.Src.FerroUIControlsSpreadsheet.Commands
