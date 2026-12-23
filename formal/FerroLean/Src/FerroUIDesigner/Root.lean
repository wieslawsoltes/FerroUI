import FerroLean.Core.Models.LayoutPanels

/-!
  # FerroLean.Src.FerroUIDesigner.Root
-/

namespace FerroLean.Src.FerroUIDesigner.Root
open FerroLean.Core.Models.LayoutPanels

-- 1. src/FerroUI.Designer (`canvas_snapping.rs:L29-42`)
def canvasSnapTolScaled (tol zoom100 : Nat) : Nat := (tol * 100) / max 1 zoom100

theorem designer_snap_tolerance_bounded_and_antitone (tol z1 z2 : Nat) (hle : z1 ≤ z2) :
    canvasSnapTolScaled tol z1 ≤ tol * 100 ∧
    canvasSnapTolScaled tol z2 ≤ canvasSnapTolScaled tol z1 := by
  unfold canvasSnapTolScaled
  have hz1 : 0 < max 1 z1 := by omega
  have hz12 : max 1 z1 ≤ max 1 z2 := by omega
  constructor
  · exact Nat.div_le_self _ _
  · rw [Nat.le_div_iff_mul_le hz1]
    calc (tol * 100) / max 1 z2 * max 1 z1
        ≤ (tol * 100) / max 1 z2 * max 1 z2 := Nat.mul_le_mul_left _ hz12
      _ ≤ tol * 100 := Nat.div_mul_le_self _ _

end FerroLean.Src.FerroUIDesigner.Root
