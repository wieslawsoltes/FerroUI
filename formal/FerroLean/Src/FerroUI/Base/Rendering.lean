import FerroLean.Core.Models.HitTestAndPointer

/-!
  # FerroLean.Src.FerroUI.Base.Rendering
-/

namespace FerroLean.Input

structure HitNode where
  id : Nat
  isVisible : Bool
  transformInvertible : Bool
  clipToBounds : Bool
  pointInBounds : Bool
  isHitTestVisible : Bool
  deriving Repr, DecidableEq

/-- Single-node hit-test gate matching `ManagedHitTester::hit_test_core`. -/
def canTraverseSubtree (n : HitNode) : Bool :=
  n.isVisible && n.transformInvertible && (!n.clipToBounds || n.pointInBounds)

def hitsSelf (n : HitNode) : Bool :=
  canTraverseSubtree n && n.isHitTestVisible && n.pointInBounds

theorem hitTest_invisible_blocks_all (n : HitNode) (h : n.isVisible = false) :
    canTraverseSubtree n = false ∧ hitsSelf n = false := by
  simp [canTraverseSubtree, hitsSelf, h]

theorem hitTest_singular_transform_blocks_all (n : HitNode) (h : n.transformInvertible = false) :
    canTraverseSubtree n = false ∧ hitsSelf n = false := by
  simp [canTraverseSubtree, hitsSelf, h]

theorem hitTest_clip_blocks_outside (n : HitNode)
    (hclip : n.clipToBounds = true) (hout : n.pointInBounds = false) :
    canTraverseSubtree n = false ∧ hitsSelf n = false := by
  simp [canTraverseSubtree, hitsSelf, hclip, hout]

end FerroLean.Input
