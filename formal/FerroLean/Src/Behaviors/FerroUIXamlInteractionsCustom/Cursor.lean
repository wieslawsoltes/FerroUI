/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Cursor
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Cursor

def onEnter (cur cfg : Option Nat) : Option Nat :=
  match cfg with | some c => some c | none => cur

def onExit (_cur : Option Nat) : Option Nat := none

theorem pointer_over_cursor_enter_exit_restores_none (cur cfg : Option Nat) :
    onExit (onEnter cur cfg) = none ∧
    onExit (onExit cur) = none ∧
    onEnter cur none = cur := by
  cases cfg <;> simp [onEnter, onExit]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Cursor
