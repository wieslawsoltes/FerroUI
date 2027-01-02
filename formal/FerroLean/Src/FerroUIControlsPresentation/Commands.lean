/-!
  # FerroUI.Controls.Presentation: the keys of commands

  The keys in the table of `commands.rs`, with the modifiers in one order. The command for a key that
  is pressed is the first one of the table that has it.
-/

namespace FerroLean.Src.FerroUIControlsPresentation.Commands

def shortcuts : List String := [
  "Ctrl+N", "Ctrl+O", "Ctrl+S", "Ctrl+Shift+S", "F12", "Ctrl+P", "Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z", "Ctrl+X",
  "Ctrl+C", "Ctrl+V", "Ctrl+Shift+V", "Ctrl+D", "Ctrl+A", "Ctrl+Shift+C", "Alt+Ctrl+V", "Ctrl+F", "Ctrl+H",
  "Ctrl+M", "Ctrl+Shift+D", "Ctrl+B", "Ctrl+I", "Ctrl+U", "Ctrl+Shift+OemPlus", "Ctrl+OemPlus",
  "Ctrl+Shift+OemPeriod", "Ctrl+OemCloseBrackets", "Ctrl+Shift+OemComma", "Ctrl+OemOpenBrackets", "Ctrl+Space",
  "Shift+F3", "Ctrl+L", "Ctrl+E", "Ctrl+R", "Ctrl+J", "Ctrl+Shift+L", "Alt+Shift+Right", "Alt+Shift+Left",
  "Alt+Shift+Up", "Alt+Shift+Down", "Ctrl+K", "Alt+OemPlus", "Ctrl+Shift+OemCloseBrackets",
  "Ctrl+Shift+OemOpenBrackets", "Ctrl+G", "Ctrl+Shift+G", "F7", "Alt+Ctrl+M", "Alt+Shift+F9", "Shift+F9",
  "Alt+F9", "Ctrl+Add", "Ctrl+Subtract", "Alt+Ctrl+O", "Ctrl+T", "Alt+F10", "F5", "Shift+F5", "Alt+F5"]

/-- `commands.rs`: no two presentation commands have the same keys, so none of the 60 shortcuts is hidden by
    another one. -/
theorem presentation_shortcuts_are_all_reached (index : Nat) (h : index < shortcuts.length) :
    shortcuts.idxOf shortcuts[index] = index :=
  List.Nodup.idxOf_getElem (by decide) index h

end FerroLean.Src.FerroUIControlsPresentation.Commands
