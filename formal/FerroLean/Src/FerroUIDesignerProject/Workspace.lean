/-!
  # FerroLean.Src.FerroUIDesignerProject.Workspace
-/

namespace FerroLean.Src.FerroUIDesignerProject.Workspace

def publishCreate (dst : Option Nat) (val : Nat) : Bool × Option Nat :=
  match dst with
  | some old => (false, some old)
  | none => (true, some val)

theorem atomic_publish_create_new_preserves_existing_slot (old val : Nat) :
    publishCreate (some old) val = (false, some old) ∧
    publishCreate none val = (true, some val) := by
  simp [publishCreate]

end FerroLean.Src.FerroUIDesignerProject.Workspace
