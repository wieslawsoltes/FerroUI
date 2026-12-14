/-!
  # FerroLean.Src.FerroUIOpenGL.Features
-/

namespace FerroLean.Src.FerroUIOpenGL.Features

def fdHandleCounts (hasMemFd hasSemFd : Bool) : Nat × Nat :=
  if hasMemFd && hasSemFd then (1, 1) else (0, 0)

theorem gl_external_objects_fd_extension_gating_balanced (m s : Bool) :
    let (imgCnt, semCnt) := fdHandleCounts m s
    imgCnt = semCnt ∧ imgCnt ≤ 1 ∧ (imgCnt = 1 ↔ m = true ∧ s = true) := by
  cases m <;> cases s <;> decide

end FerroLean.Src.FerroUIOpenGL.Features
