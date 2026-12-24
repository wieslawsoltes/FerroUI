/-!
  # native/FerroUI.Native :: `src/OSX/TopLevelImpl.mm` (#1837)

  `TopLevelImpl::PerformHapticFeedback` of the `haptics` feature: the three values of
  `FrnHapticFeedbackPattern` map one to one to `NSHapticFeedbackPatternGeneric`, `Alignment` and
  `LevelChange` (0, 1, 2 in AppKit) and are played; any other value is refused with
  `E_INVALIDARG` before the system is asked.
-/

namespace FerroLean.Native.FerroUINative.OSXHaptics

/-- What `PerformHapticFeedback` does: plays an `NSHapticFeedbackPattern`, or refuses. -/
inductive Outcome
  | played (nsPattern : Nat)
  | invalidArg
  deriving DecidableEq, Repr

/-- The `switch` of `PerformHapticFeedback`. -/
def performHapticFeedback (pattern : Int) : Outcome :=
  if pattern = 0 then .played 0
  else if pattern = 1 then .played 1
  else if pattern = 2 then .played 2
  else .invalidArg

/-- `TopLevelImpl.mm` (L398-L425): each of the three patterns plays the pattern of AppKit with the
    same value, distinct patterns play distinct ones, and any other value is refused without
    playing; the patterns the Rust side sends (1 and 2) are always played. -/
theorem native_haptic_pattern_switch (p : Int) (h : p < 0 ∨ 2 < p) :
    performHapticFeedback 0 = .played 0 ∧ performHapticFeedback 1 = .played 1 ∧
    performHapticFeedback 2 = .played 2 ∧
    performHapticFeedback p = .invalidArg ∧
    (∀ a b : Int, 0 ≤ a → a ≤ 2 → 0 ≤ b → b ≤ 2 →
      performHapticFeedback a = performHapticFeedback b → a = b) := by
  refine ⟨rfl, rfl, rfl, ?_, ?_⟩
  · unfold performHapticFeedback
    simp [show p ≠ 0 by omega, show p ≠ 1 by omega, show p ≠ 2 by omega]
  · intro a b ha1 ha2 hb1 hb2 he
    have : a = 0 ∨ a = 1 ∨ a = 2 := by omega
    have : b = 0 ∨ b = 1 ∨ b = 2 := by omega
    rcases ‹a = 0 ∨ a = 1 ∨ a = 2› with rfl | rfl | rfl <;>
      rcases ‹b = 0 ∨ b = 1 ∨ b = 2› with rfl | rfl | rfl <;> simp_all [performHapticFeedback]

end FerroLean.Native.FerroUINative.OSXHaptics
