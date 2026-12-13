/-!
  # FerroLean.Src.FerroUI.Controls.Templates
-/

namespace FerroLean.Controls.Templates

def selectTpl (withContainer itemOnly : Option Nat) : Option Nat :=
  match withContainer with
  | some t => some t
  | none => itemOnly

theorem data_template_selector_container_first_fallback (c i : Nat) (io : Option Nat) :
    selectTpl (some c) io = some c ∧
    selectTpl none (some i) = some i ∧
    selectTpl none none = none := by
  simp [selectTpl]

end FerroLean.Controls.Templates
