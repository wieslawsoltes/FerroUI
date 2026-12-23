/-!
  # FerroLean.Src.FerroUIReactiveUI.ReactiveCommand
-/

namespace FerroLean.Src.FerroUIReactiveUI.ReactiveCommand

/-- `ReactiveCommand` state (`userCanExecute`, `inFlight`):
    `isExecuting ↔ inFlight > 0`, `canExecute ↔ userCanExecute ∧ inFlight = 0`. -/
def rxCmdIsExecuting (inFlight : Nat) : Bool := inFlight > 0

def rxCmdCanExecute (userCan : Bool) (inFlight : Nat) : Bool := userCan && (inFlight == 0)

/-- **ReactiveCommand Mutual Exclusivity Theorem**: `canExecute` and `isExecuting` can NEVER both be true! -/
theorem rxui_command_mutual_exclusivity (userCan : Bool) (inFlight : Nat) :
    ¬(rxCmdCanExecute userCan inFlight = true ∧ rxCmdIsExecuting inFlight = true) := by
  unfold rxCmdCanExecute rxCmdIsExecuting
  cases inFlight <;> cases userCan <;> simp

end FerroLean.Src.FerroUIReactiveUI.ReactiveCommand
