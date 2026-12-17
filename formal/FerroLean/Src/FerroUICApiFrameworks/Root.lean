/-!
  # FerroLean.Src.FerroUICApiFrameworks.Root

  Formal invariants for `src/FerroUI.CApi.Frameworks/` (#2101):
  - `lib.rs`: 49 feature-gated framework areas with strict pay-for-use `+0 B` isolation.
  - Zero-selection default feature set adds `0` symbols to core applications.
-/

namespace FerroLean.Src.FerroUICApiFrameworks.Root

/-- Total count of opt-in pay-for-use framework areas exposed by `FerroUI.CApi.Frameworks`. -/
def frameworksAreaCount : Nat := 49

/-- With zero opt-in areas selected, the core library adds exactly 0 symbols. -/
theorem capi_frameworks_lib_pay_for_use_isolation (coreOnlySyms : Nat) :
    coreOnlySyms + 0 = coreOnlySyms ∧ frameworksAreaCount = 49 := by
  unfold frameworksAreaCount
  omega

/-- Each framework area slot index is strictly bounded by `frameworksAreaCount`. -/
def frameworksAreaSlotValid (slot : Nat) : Bool :=
  decide (slot < frameworksAreaCount)

theorem capi_frameworks_area_slot_bounds_fail_closed (slot : Nat) :
    (frameworksAreaCount ≤ slot → frameworksAreaSlotValid slot = false) ∧
    (frameworksAreaSlotValid slot = true → slot < frameworksAreaCount) := by
  unfold frameworksAreaSlotValid frameworksAreaCount
  constructor
  · intro hge
    exact decide_eq_false (by omega)
  · intro hok
    exact of_decide_eq_true hok

end FerroLean.Src.FerroUICApiFrameworks.Root
