/-!
  # FerroLean.Src.FerroUIControls.Diagnostics
-/

namespace FerroLean.Src.FerroUIControls.Diagnostics

inductive ColTplMember | display | editing deriving DecidableEq, Repr

def ColTplMember.name : ColTplMember → String
  | .display => "CellTemplate" | .editing => "CellEditingTemplate"

theorem column_template_member_names_injective (a b : ColTplMember)
    (h : a.name = b.name) : a = b := by
  cases a <;> cases b <;> simp [ColTplMember.name] at h <;> rfl

end FerroLean.Src.FerroUIControls.Diagnostics
