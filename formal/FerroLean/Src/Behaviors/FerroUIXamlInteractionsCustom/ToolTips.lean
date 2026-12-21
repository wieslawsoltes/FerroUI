/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ToolTips
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ToolTips

def showTip (en : Bool) (target sender : Option Nat) (curOpen : Bool) : Bool × Bool :=
  if !en then (false, curOpen)
  else match target.orElse (fun _ => sender) with
  | some _ => (true, true)
  | none => (false, curOpen)

theorem show_tooltip_target_priority_and_idempotent (en o : Bool) (t s : Option Nat) :
    showTip false t s o = (false, o) ∧
    showTip en none none o = (false, o) ∧
    (showTip en t s (showTip en t s o).2).2 = (showTip en t s o).2 := by
  cases en <;> cases t <;> cases s <;> cases o <;> simp [showTip, Option.orElse]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ToolTips
