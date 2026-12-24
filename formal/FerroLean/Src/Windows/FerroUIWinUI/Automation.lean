/-!
  # FerroLean.Src.Windows.FerroUIWinUI.Automation
-/

namespace FerroLean.Src.Windows.FerroUIWinUI.Automation

inductive FerroLandmark | none | custom | form | main | navigation | search deriving DecidableEq

def landmarkToXaml : FerroLandmark → Nat
  | .none => 0
  | .custom => 1
  | .form => 2
  | .main => 3
  | .navigation => 4
  | .search => 5

def landmarkCustomName (l : FerroLandmark) : Option String :=
  match l with | .custom => some "custom" | _ => none

theorem winui_landmark_projection_range_and_custom_name_sound (l : FerroLandmark) :
    landmarkToXaml l ≤ 5 ∧
    ((landmarkCustomName l).isSome = true ↔ landmarkToXaml l = 1) := by
  cases l <;> decide

end FerroLean.Src.Windows.FerroUIWinUI.Automation
