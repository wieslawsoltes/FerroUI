/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Show
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Show

def showStep (en : Bool) (vis : Option Bool) : Bool × Option Bool :=
  if en && vis == some false then (true, some true) else (false, vis)

theorem show_behavior_monotone_and_second_call_false (en : Bool) (vis : Option Bool) :
    let (_, v1) := showStep en vis
    let (ok2, v2) := showStep en v1
    ok2 = false ∧ v2 = v1 := by
  cases en <;> cases vis with
  | none => decide
  | some b => cases b <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Show
