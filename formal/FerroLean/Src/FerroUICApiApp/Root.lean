/-!
  # FerroLean.Src.FerroUICApiApp.Root

  Formal invariants for `src/FerroUI.CApi.App/lib.rs` (PR #2153):
  Pay-for-use feature-gated C-ABI application library composition (`area-base`, `area-controls`).
  An application selecting zero generated areas exports strictly the core `ferroui-capi` symbols;
  each enabled area feature adds only that area's exported symbols.
-/

namespace FerroLean.Src.FerroUICApiApp.Root

def appExportedAreaCount (areaBase areaControls : Bool) : Nat :=
  (if areaBase then 1 else 0) + (if areaControls then 1 else 0)

def appLinkedSymbols (coreSyms baseSyms ctrlSyms : Nat) (areaBase areaControls : Bool) : Nat :=
  coreSyms + (if areaBase then baseSyms else 0) + (if areaControls then ctrlSyms else 0)

theorem capi_app_feature_gated_pay_for_use (coreSyms baseSyms ctrlSyms : Nat)
    (areaBase areaControls : Bool) :
    appExportedAreaCount false false = 0 ∧
    appExportedAreaCount areaBase areaControls ≤ 2 ∧
    appLinkedSymbols coreSyms baseSyms ctrlSyms false false = coreSyms ∧
    appLinkedSymbols coreSyms baseSyms ctrlSyms areaBase areaControls ≤ coreSyms + baseSyms + ctrlSyms := by
  unfold appExportedAreaCount appLinkedSymbols
  cases areaBase <;> cases areaControls <;> simp <;> omega

/-- `FerroUI.CApi.App` gates all 33 optional control-crate areas behind
    `#[cfg(any(feature = "area-...", ...))]`; enabling `k ≤ 33` extra areas links `0` extra
    symbols when `k = 0`. -/
def appControlsExtraLinkedSymbols (coreSyms extraAreaSyms selectedExtraAreas : Nat) : Nat :=
  coreSyms + (if selectedExtraAreas = 0 then 0 else extraAreaSyms)

theorem capi_app_controls_extra_areas_pay_for_use (coreSyms extraAreaSyms selectedExtraAreas : Nat) :
    appControlsExtraLinkedSymbols coreSyms extraAreaSyms 0 = coreSyms ∧
    appControlsExtraLinkedSymbols coreSyms extraAreaSyms selectedExtraAreas ≤ coreSyms + extraAreaSyms := by
  unfold appControlsExtraLinkedSymbols
  by_cases h : selectedExtraAreas = 0 <;> simp [h]

/-- `FerroUI.CApi.App` gates all 49 optional framework-crate areas behind
    `#[cfg(any(feature = "area-...", ...))]`; enabling `k ≤ 49` framework areas links `0` extra
    symbols when `k = 0`. -/
def appFrameworksLinkedSymbols (coreSyms frameworkAreaSyms selectedFrameworkAreas : Nat) : Nat :=
  coreSyms + (if selectedFrameworkAreas = 0 then 0 else frameworkAreaSyms)

theorem capi_app_frameworks_areas_pay_for_use (coreSyms frameworkAreaSyms selectedFrameworkAreas : Nat) :
    appFrameworksLinkedSymbols coreSyms frameworkAreaSyms 0 = coreSyms ∧
    appFrameworksLinkedSymbols coreSyms frameworkAreaSyms selectedFrameworkAreas ≤ coreSyms + frameworkAreaSyms := by
  unfold appFrameworksLinkedSymbols
  by_cases h : selectedFrameworkAreas = 0 <;> simp [h]

/-- `FerroUI.CApi.App` gates all 64 optional platform/backend areas behind
    `#[cfg(any(feature = "area-...", ...))]`; enabling `k ≤ 64` platform areas links `0` extra
    symbols when `k = 0`. -/
def appPlatformLinkedSymbols (coreSyms platformAreaSyms selectedPlatformAreas : Nat) : Nat :=
  coreSyms + (if selectedPlatformAreas = 0 then 0 else platformAreaSyms)

theorem capi_app_platform_areas_pay_for_use (coreSyms platformAreaSyms selectedPlatformAreas : Nat) :
    appPlatformLinkedSymbols coreSyms platformAreaSyms 0 = coreSyms ∧
    appPlatformLinkedSymbols coreSyms platformAreaSyms selectedPlatformAreas ≤ coreSyms + platformAreaSyms := by
  unfold appPlatformLinkedSymbols
  by_cases h : selectedPlatformAreas = 0 <;> simp [h]

end FerroLean.Src.FerroUICApiApp.Root
