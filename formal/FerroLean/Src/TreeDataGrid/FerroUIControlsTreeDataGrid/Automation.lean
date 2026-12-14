/-!
  # FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Automation
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Automation

def nextChk (v : Option Bool) (threeState : Bool) : Option Bool :=
  match v, threeState with
  | some false, _ => some true
  | some true, true => none
  | some true, false => some false
  | none, _ => some false

theorem tdg_checkbox_next_value_period2_and_three_state_cycle (b : Bool) (v : Option Bool) :
    nextChk (nextChk (some b) false) false = some b ∧
    nextChk (nextChk (nextChk v true) true) true = v := by
  cases b <;> cases v with
  | none => decide
  | some x => cases x <;> decide

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Automation
