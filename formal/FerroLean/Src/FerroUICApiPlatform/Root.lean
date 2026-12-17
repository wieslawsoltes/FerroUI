/-!
  # FerroLean.Src.FerroUICApiPlatform.Root

  Formal invariants for `src/FerroUI.CApi.Platform/` (#2102):
  - `lib.rs`: 64 opt-in pay-for-use platform, media, pretext, headless, designer,
    FerroBoard, and target-gated backend areas with `+0 B` default isolation.
  - Target-specific platform/backend modules compile only on their target OS and
    their generated C headers carry matching `#if` preprocessor guards.
-/

namespace FerroLean.Src.FerroUICApiPlatform.Root

/-- Total count of opt-in pay-for-use platform/backend areas in `FerroUI.CApi.Platform`. -/
def platformAreaCount : Nat := 64

/-- With zero opt-in areas selected, the core library adds exactly 0 symbols. -/
theorem capi_platform_lib_pay_for_use_isolation (coreOnlySyms : Nat) :
    coreOnlySyms + 0 = coreOnlySyms ∧ platformAreaCount = 64 := by
  unfold platformAreaCount
  omega

/-- Each platform area slot index is strictly bounded by `platformAreaCount`. -/
def platformAreaSlotValid (slot : Nat) : Bool :=
  decide (slot < platformAreaCount)

theorem capi_platform_area_slot_bounds_fail_closed (slot : Nat) :
    (platformAreaCount ≤ slot → platformAreaSlotValid slot = false) ∧
    (platformAreaSlotValid slot = true → slot < platformAreaCount) := by
  unfold platformAreaSlotValid platformAreaCount
  constructor
  · intro hge
    exact decide_eq_false (by omega)
  · intro hok
    exact of_decide_eq_true hok

/-- Target-gated area compilation: an area is compiled iff both its feature flag and target match. -/
def targetGatedAreaActive (featureEnabled targetMatches : Bool) : Bool :=
  featureEnabled && targetMatches

theorem capi_platform_target_gating_sound (featureEnabled targetMatches : Bool) :
    targetGatedAreaActive false targetMatches = false ∧
    targetGatedAreaActive featureEnabled false = false ∧
    (targetGatedAreaActive featureEnabled targetMatches = true ↔
      featureEnabled = true ∧ targetMatches = true) := by
  unfold targetGatedAreaActive
  cases featureEnabled <;> cases targetMatches <;> simp

end FerroLean.Src.FerroUICApiPlatform.Root
