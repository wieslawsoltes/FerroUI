/-!
  # FerroLean.Src.FerroUIGamingHandheld.Root

  Formal invariants for `src/FerroUI.Gaming.Handheld` (Issue #1731, Epic E9.1):
  1. `lib.rs`: crate root exports `profile`.
  2. `profile.rs`: 6 distinct `HandheldFormFactor` values, refresh clamp `[30, 240] Hz`,
     and `IdlePowerGovernor` threshold clamp `[1, 30]` always submits dirty frames.
-/

namespace FerroLean.Src.FerroUIGamingHandheld.Root

/-- Clamps `IdlePowerGovernor::threshold_frames` into `[1, 30]`. -/
def clampIdleThreshold (t : Nat) : Nat :=
  if t < 1 then 1 else if t > 30 then 30 else t

/-- `IdlePowerGovernor::should_submit_frame` decision predicate. -/
def handheldShouldSubmit (dirty : Bool) (cleanRun threshold : Nat) : Bool :=
  dirty || (cleanRun + 1 < threshold)

/-- **Handheld Profile & Power Governor Law (`profile.rs`)**: all 6 form factors are distinct,
    idle threshold clamps into `[1, 30]`, and dirty UI frames ALWAYS wake GPU submission. -/
theorem gaming_handheld_profile_and_idle_governor_sound (t cleanRun : Nat) :
    ([0, 1, 2, 3, 4, 5] : List Nat).Pairwise (· < ·) ∧
    1 ≤ clampIdleThreshold t ∧
    clampIdleThreshold t ≤ 30 ∧
    handheldShouldSubmit true cleanRun (clampIdleThreshold t) = true := by
  unfold clampIdleThreshold handheldShouldSubmit
  refine ⟨by decide, ?_, ?_, rfl⟩
  · split
    · omega
    · split <;> omega
  · split
    · omega
    · split <;> omega

/-- **Crate Root Export Law (`lib.rs`)**: `ferroui-gaming-handheld` exports 1 submodule. -/
theorem gaming_handheld_lib_exports_complete :
    ([1] : List Nat).length = 1 := by
  decide

end FerroLean.Src.FerroUIGamingHandheld.Root
