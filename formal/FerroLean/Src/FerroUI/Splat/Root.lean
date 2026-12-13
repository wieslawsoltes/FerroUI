/-!
  # FerroLean.Src.FerroUI.Splat.Root
-/

namespace FerroLean.Splat.Root

def dispAction (act : Option Nat) : Option Nat × Option Nat := (act, none)
def dispBool (_b : Bool) : Bool := true

theorem splat_action_and_boolean_disposable_idempotent (act : Option Nat) (b : Bool) :
    (dispAction (dispAction act).2) = (none, none) ∧
    dispBool (dispBool b) = true := by
  simp [dispAction, dispBool]

end FerroLean.Splat.Root
