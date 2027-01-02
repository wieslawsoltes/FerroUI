/-!
  # FerroUI.Controls.Word: the keys of commands

  The keys in the table of `commands.rs`, with the modifiers in one order. The command for a key that
  is pressed is the first one of the table that has it.
-/

namespace FerroLean.Src.FerroUIControlsWord.Commands

def shortcuts : List String := [
  "Ctrl+O", "Ctrl+S", "F12", "Ctrl+Z", "Ctrl+Y", "F4", "Ctrl+X", "Ctrl+C", "Ctrl+V", "Ctrl+Shift+V",
  "Ctrl+Shift+C", "Alt+Ctrl+V", "Ctrl+A", "Ctrl+B", "Ctrl+I", "Ctrl+U", "Ctrl+Shift+D", "Ctrl+Shift+W",
  "Ctrl+OemPlus", "Ctrl+Shift+OemPlus", "Ctrl+Shift+K", "Ctrl+Shift+A", "Ctrl+Shift+H", "Ctrl+Shift+OemPeriod",
  "Ctrl+Shift+OemComma", "Ctrl+OemCloseBrackets", "Ctrl+OemOpenBrackets", "Shift+F3", "Ctrl+Space", "Ctrl+L",
  "Ctrl+E", "Ctrl+R", "Ctrl+J", "Ctrl+Shift+J", "Ctrl+D1", "Ctrl+D5", "Ctrl+D2", "Ctrl+D0", "Ctrl+M",
  "Ctrl+Shift+M", "Ctrl+T", "Ctrl+Shift+T", "Ctrl+Q", "Ctrl+Shift+L", "Alt+Shift+Up", "Alt+Shift+Down",
  "Alt+Shift+Left", "Alt+Shift+Right", "Ctrl+Shift+N", "Alt+Ctrl+D1", "Alt+Ctrl+D2", "Alt+Ctrl+D3",
  "Ctrl+Enter", "Ctrl+Shift+Enter", "Ctrl+Shift+Space", "Ctrl+Shift+OemMinus", "Ctrl+OemMinus", "Alt+Ctrl+F",
  "Alt+Ctrl+D", "Alt+Ctrl+M", "Ctrl+Shift+E", "F9", "Alt+F9", "Ctrl+Shift+F9", "Ctrl+Shift+D8", "Ctrl+F",
  "Shift+F4", "Ctrl+H", "Ctrl+G", "Ctrl+D", "Ctrl+K", "Ctrl+Shift+F5", "Alt+Shift+X", "Ctrl+Shift+G",
  "Alt+OemPlus", "Alt+Ctrl+Shift+S"]

/-- `commands.rs`: no two word commands have the same keys, so none of the 76 shortcuts is hidden by
    another one. -/
theorem word_shortcuts_are_all_reached (index : Nat) (h : index < shortcuts.length) :
    shortcuts.idxOf shortcuts[index] = index :=
  List.Nodup.idxOf_getElem (by decide) index h

end FerroLean.Src.FerroUIControlsWord.Commands
