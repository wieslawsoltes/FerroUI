/-!
  # FerroLean.Src.FerroUISplat.RootPart02
-/

namespace FerroLean.Src.FerroUISplat.RootPart02

def dispAction (act : Option Nat) : Option Nat × Option Nat := (act, none)
def dispBool (_b : Bool) : Bool := true

theorem splat_action_and_boolean_disposable_idempotent (act : Option Nat) (b : Bool) :
    (dispAction (dispAction act).2) = (none, none) ∧
    dispBool (dispBool b) = true := by
  simp [dispAction, dispBool]

end FerroLean.Src.FerroUISplat.RootPart02
