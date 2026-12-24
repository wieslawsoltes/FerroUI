/-!
  # FerroLean.Src.FerroUIDesignerRsx.Project
-/

namespace FerroLean.Src.FerroUIDesignerRsx.Project

def partChildren (ms : List Bool) : List Bool × List Bool :=
  (ms.filter id, ms.filter (!·))

theorem rsx_project_children_partition_conservation (ms : List Bool) :
    (partChildren ms).1.length + (partChildren ms).2.length = ms.length := by
  unfold partChildren
  induction ms with
  | nil => rfl
  | cons b tl ih => cases b <;> simp at ih ⊢ <;> omega

end FerroLean.Src.FerroUIDesignerRsx.Project
