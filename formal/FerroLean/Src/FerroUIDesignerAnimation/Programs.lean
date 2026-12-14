/-!
  # FerroLean.Src.FerroUIDesignerAnimation.Programs
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.Programs

structure ProgMeta where
  name : Nat
  sig : Nat
  srcKey : Option Nat
  deriving DecidableEq

def isAnnRename (p q : ProgMeta) : Bool :=
  decide (p.name ≠ q.name) && decide (p.sig = q.sig) && (p.srcKey.isNone || q.srcKey.isNone)

theorem annotation_rename_irreflexive_and_symmetric (p q : ProgMeta) :
    isAnnRename p p = false ∧ isAnnRename p q = isAnnRename q p := by
  unfold isAnnRename
  refine ⟨by simp, ?_⟩
  simp [ne_comm, eq_comm, Bool.or_comm]

end FerroLean.Src.FerroUIDesignerAnimation.Programs
