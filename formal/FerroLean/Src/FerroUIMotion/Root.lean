/-!
  # FerroLean.Src.FerroUIMotion.Root
-/

namespace FerroLean.Src.FerroUIMotion.Root

-- ============================================================================
-- 7. FerroUI.Motion & FerroUI.Motion.Editor (`timer.rs`, `random.rs`, `stagger.rs`, `timeline_canvas.rs`)
-- ============================================================================
inductive MotionLoopSpec
  | once
  | count (extra : Nat)
  | infinite
  deriving Repr, DecidableEq

/-- Models `LoopSpec::total_iterations` with `u32::MAX` saturating addition (`timer.rs:88-94`). -/
def motionTotalIterations : MotionLoopSpec → Option Nat
  | .once => some 1
  | .count extra => some (min 4294967295 (extra + 1))
  | .infinite => none

/-- Law 22: `LoopSpec::total_iterations` is `none` iff infinite, and always `≥ 1` (never wraps to `0` at `u32::MAX`). -/
theorem motion_loop_total_iterations_pos_and_saturating (spec : MotionLoopSpec) :
    (motionTotalIterations spec).isNone = (spec == .infinite) ∧
    (∀ n, motionTotalIterations spec = some n → 1 ≤ n ∧ n ≤ 4294967295) := by
  cases spec with
  | once =>
    refine ⟨rfl, ?_⟩
    intro n hn; injection hn with h; omega
  | count extra =>
    refine ⟨rfl, ?_⟩
    intro n hn; injection hn with h; omega
  | infinite =>
    refine ⟨rfl, ?_⟩
    intro n hn; cases hn

/-- Models `RandomSpec` normalized bounds, 53-bit mantissa shift, and `decimals.min(6)` (`random.rs:45, 67-71`). -/
def motionRandomDecimals (d : Nat) : Nat := min d 6

def motionRandomBounds (a b : Int) : Int × Int := (min a b, max a b)

/-- Law 23: `RandomSpec` normalizes swapped `(min, max)` so `lo ≤ hi`, caps `decimals ≤ 6`,
    and `bits >> 11` for any 64-bit word strictly lies below `2^53`. -/
theorem motion_random_bounds_and_mantissa_safe (a b : Int) (d : Nat) (bits : UInt64) :
    (motionRandomBounds a b).1 ≤ (motionRandomBounds a b).2 ∧
    motionRandomDecimals d ≤ 6 ∧
    (bits.toNat / 2048) < 9007199254740992 := by
  unfold motionRandomBounds motionRandomDecimals
  have hlt : bits.toNat < 18446744073709551616 := bits.toBitVec.isLt
  omega

/-- Models `StaggerSpec::with_grid` clamping dimensions to `≥ 1` (`stagger.rs:95-98`). -/
def motionStaggerGrid (cols rows : Nat) : Nat × Nat := (max cols 1, max rows 1)

/-- Law 24: `StaggerSpec::with_grid` always produces strictly positive `(cols, rows) ≥ (1, 1)`,
    guaranteeing division-by-zero freedom in 2D grid index projection. -/
theorem motion_stagger_grid_positive (cols rows : Nat) :
    1 ≤ (motionStaggerGrid cols rows).1 ∧ 1 ≤ (motionStaggerGrid cols rows).2 := by
  unfold motionStaggerGrid
  omega

end FerroLean.Src.FerroUIMotion.Root
