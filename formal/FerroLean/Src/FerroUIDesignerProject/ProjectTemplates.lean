/-!
  # FerroLean.Src.FerroUIDesignerProject.ProjectTemplates
-/

namespace FerroLean.Src.FerroUIDesignerProject.ProjectTemplates

def rollbackFile (live : Option Nat) (authored : Nat) : Option Nat :=
  if live = some authored then none else live

theorem template_rollback_preserves_modified_user_files (live : Option Nat) (authored : Nat) :
    rollbackFile (some authored) authored = none ∧
    (live ≠ some authored → rollbackFile live authored = live) := by
  unfold rollbackFile
  refine ⟨by simp, fun h => by simp [h]⟩

end FerroLean.Src.FerroUIDesignerProject.ProjectTemplates
