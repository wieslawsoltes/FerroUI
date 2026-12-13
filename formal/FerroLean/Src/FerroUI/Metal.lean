/-!
  # FerroLean.Src.FerroUI.Metal
-/

namespace FerroLean.DirectMediaPlatform

-- 23. src/FerroUI.Metal (`scene3d.rs:L579-648`)
def metalTexDim (raw : Nat) : Nat := max 1 raw

def metalClampViewport (target tex : Nat) : Nat := max 1 (min target tex)

theorem metal_viewport_clamp_in_bounds (raw target : Nat) :
    let td := metalTexDim raw
    1 ≤ metalClampViewport target td ∧ metalClampViewport target td ≤ td := by
  unfold metalTexDim metalClampViewport
  dsimp only; omega

end FerroLean.DirectMediaPlatform
