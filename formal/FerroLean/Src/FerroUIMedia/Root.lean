/-!
  # FerroLean.Src.FerroUIMedia.Root
-/

namespace FerroLean.Src.FerroUIMedia.Root

-- 1. src/FerroUI.Media (`renderer.rs:L298-309`)
def projectTexPoint (m3 m7 m15 u v : Int) : Option (Int × Int) :=
  let w := m3 * u + m7 * v + m15
  if w > 0 then some (u, v) else none

theorem media_project_identity_and_behind_plane_rejected (u v : Int) :
    projectTexPoint 0 0 1 u v = some (u, v) ∧
    projectTexPoint 0 0 0 u v = none := by
  unfold projectTexPoint; simp

end FerroLean.Src.FerroUIMedia.Root
