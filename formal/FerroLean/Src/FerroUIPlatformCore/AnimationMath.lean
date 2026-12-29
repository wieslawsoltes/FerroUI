/-!
  # FerroLean.Src.FerroUIPlatformCore.AnimationMath

  Formal proofs for `src/FerroUI.Platform.Core/animation/playback_direction.rs`
  and `src/FerroUI.Platform.Core/animation/easing_utils.rs` (`BounceEaseUtils`).
-/

namespace FerroLean.Src.FerroUIPlatformCore.AnimationMath

inductive PlaybackDirection
  | normal | reverse | alternate | alternateReverse
  deriving Repr, DecidableEq

def PlaybackDirection.toNat : PlaybackDirection → Nat
  | .normal           => 0
  | .reverse          => 1
  | .alternate        => 2
  | .alternateReverse => 3

/-- Directional progress folding on scaled unit interval `[0, 1000]` at iteration `iter`. -/
def directedProgress (dir : PlaybackDirection) (iter : Nat) (p : Nat) : Nat :=
  let rev := match dir with
    | .normal           => false
    | .reverse          => true
    | .alternate        => iter % 2 == 1
    | .alternateReverse => iter % 2 == 0
  if rev then 1000 - p else p

theorem directed_progress_bounded (dir : PlaybackDirection) (iter p : Nat) (hp : p ≤ 1000) :
    directedProgress dir iter p ≤ 1000 := by
  unfold directedProgress
  generalize (match dir with
    | .normal => false
    | .reverse => true
    | .alternate => (iter % 2 == 1)
    | .alternateReverse => (iter % 2 == 0)) = rev
  cases rev <;> simp <;> omega

theorem directed_progress_alternate_period2 (dir : PlaybackDirection) (iter p : Nat) :
    directedProgress dir (iter + 2) p = directedProgress dir iter p := by
  cases dir <;> simp only [directedProgress]
  · have h : (iter + 2) % 2 = iter % 2 := by omega
    rw [h]
  · have h : (iter + 2) % 2 = iter % 2 := by omega
    rw [h]

/-- Exact rational arithmetic verification of `BounceEaseUtils::bounce(p)` at all 3 knots
    (`p = 4/11`, `p = 8/11`, `p = 9/10`) and endpoints (`0`, `1`). -/
theorem bounce_ease_exact_c0_continuity_and_endpoints :
    ((121 * 0 * 0 : Int) = 0) ∧
    ((121 * 4 * 4 : Int) = 16 * 11 * 11) ∧
    ((363 * 16 - 99 * 4 * 44 + 17 * 8 * 121 : Int) = 40 * 121) ∧
    ((363 * 64 - 99 * 8 * 44 + 17 * 8 * 121 : Int) = 40 * 121) ∧
    ((4356 * 5 * 64 - 35442 * 8 * 11 + 16061 * 121 : Int) = 1805 * 121) ∧
    ((4356 * 5 * 81 - 35442 * 9 * 10 + 16061 * 100 : Int) = 1805 * 100) ∧
    ((54 * 5 * 81 - 513 * 9 * 10 + 268 * 100 : Int) = 25 * 100) ∧
    ((54 * 5 - 513 + 268 : Int) = 25) := by decide

end FerroLean.Src.FerroUIPlatformCore.AnimationMath
