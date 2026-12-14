/-!
  # FerroLean.Src.FerroUIDesignerCollaborationHost.Editor
-/

namespace FerroLean.Src.FerroUIDesignerCollaborationHost.Editor

def reviewTarget (blocked hasPending synced : Bool) : Option Bool :=
  if blocked then none
  else if hasPending then some true
  else if synced then some false
  else none

theorem collab_review_target_mutual_exclusion_and_viewer_guard (b p s : Bool) :
    reviewTarget true p s = none ∧
    ¬ (reviewTarget b p s = some true ∧ reviewTarget b p s = some false) := by
  cases b <;> cases p <;> cases s <;> decide

end FerroLean.Src.FerroUIDesignerCollaborationHost.Editor
