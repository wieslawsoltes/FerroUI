/-!
  # FerroLean.Components.FerroBoard.FerroBoardCoreFerro.Root
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCoreFerro.Root

/-- Clamps a candidate index into `[0, count - 1]` when `count > 0`. -/
def clampCandidateIndex (idx count : Nat) : Option Nat :=
  if count == 0 then none
  else some (min idx (count - 1))

theorem candidate_index_clamp_in_bounds (idx count res : Nat)
    (h : clampCandidateIndex idx count = some res) :
    res < count := by
  unfold clampCandidateIndex at h
  cases count with
  | zero => simp at h
  | succ n =>
    simp only [beq_iff_eq, Nat.succ_ne_zero, ↓reduceIte, Option.some.injEq] at h
    omega

end FerroLean.Components.FerroBoard.FerroBoardCoreFerro.Root
