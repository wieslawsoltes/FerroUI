/-!
  # FerroLean.Src.FerroUIHotPatch.Root
-/

namespace FerroLean.Src.FerroUIHotPatch.Root

structure HotPatchState where
  revision        : Nat
  restartRequired : Bool
  deriving DecidableEq, Repr

/-- `PatchSupervisor::apply_with` transition:
    advances `revision` by `+1` IFF baseline matches, `!inCallback`, `!restartRequired`, `txOk`;
    on `txOk = false` with `rollbackOk = true`, preserves exact `revision`;
    on `rollbackOk = false`, latches sticky `restartRequired = true`. -/
def hotPatchApply (s : HotPatchState) (baseline : Nat) (inCallback txOk rollbackOk : Bool) : HotPatchState :=
  if s.restartRequired || inCallback || baseline != s.revision then s
  else if txOk then { s with revision := s.revision + 1 }
  else if rollbackOk then s
  else { s with restartRequired := true }

theorem hotpatch_revision_monotone_and_latch_absorbing
    (s : HotPatchState) (baseline : Nat) (inCb txOk rbOk : Bool) :
    let s' := hotPatchApply s baseline inCb txOk rbOk
    s.revision ≤ s'.revision ∧ (s.restartRequired = true → s' = s) := by
  unfold hotPatchApply
  dsimp only
  cases hR : s.restartRequired
  · simp only [Bool.false_or, Bool.false_eq_true, false_implies, and_true]
    split
    · omega
    · split
      · simp
      · split <;> simp
  · simp [hR]

end FerroLean.Src.FerroUIHotPatch.Root
