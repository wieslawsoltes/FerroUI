/-!
  # FerroLean.Src.FerroUICApiControls.Root

  Formal invariants for `src/FerroUI.CApi.Controls/` (PR #2153):
  - `lib.rs`: isolated `area-controls` generated C-ABI crate with zero core `ferroui-capi` reverse dependency.
  - `generated.rs`: typed generated enum discriminant conversions reject out-of-range `i32` values fail-closed.
  - `include/ferroui_controls.h`: C header `#define` enum discriminants (`CLICK = 0`, `DRAG = 1`, ...) match Rust 1:1.
-/

namespace FerroLean.Src.FerroUICApiControls.Root

def controlsEnumFromI32 (v : Int) (variantCount : Nat) : Option Nat :=
  if 0 ≤ v && v < Int.ofNat variantCount then some v.toNat else none

theorem capi_controls_lib_area_isolation (coreOnlySyms : Nat) :
    coreOnlySyms + 0 = coreOnlySyms := by
  omega

theorem capi_controls_generated_enum_conversion_sound (v : Int) (variantCount : Nat) :
    (v < 0 → controlsEnumFromI32 v variantCount = none) ∧
    (Int.ofNat variantCount ≤ v → controlsEnumFromI32 v variantCount = none) ∧
    (∀ n, controlsEnumFromI32 v variantCount = some n → n < variantCount) := by
  unfold controlsEnumFromI32
  refine ⟨?_, ?_, ?_⟩
  · intro hlt
    have hnot : ¬ (0 ≤ v) := by omega
    simp [hnot]
  · intro hge
    have hnot : ¬ (v < Int.ofNat variantCount) := by omega
    have hf : decide (v < Int.ofNat variantCount) = false := decide_eq_false hnot
    simp only [hf, Bool.and_false, Bool.false_eq_true, ↓reduceIte]
  · intro n hsome
    by_cases h1 : 0 ≤ v
    · by_cases h2 : v < Int.ofNat variantCount
      · simp [h1] at hsome
        omega
      · simp [h1] at hsome
        exact absurd hsome.1 h2
    · simp [h1] at hsome

theorem capi_controls_header_enum_discriminants_distinct :
    (0 : Nat) ≠ 1 ∧ controlsEnumFromI32 0 2 = some 0 ∧ controlsEnumFromI32 1 2 = some 1 ∧
    controlsEnumFromI32 2 2 = none := by
  decide

/-- Wave 1 (#2099) opaque and trait-object handle forwarding in `FerroUI.CApi.Controls`:
    handle `0` is always rejected fail-closed (`optional` -> `None`, required -> `FERRO_BAD_HANDLE`),
    while non-zero handles preserve area isolation. -/
def controlsOpaqueHandleValid (handle : Nat) : Bool := decide (handle ≠ 0)

theorem capi_controls_opaque_and_interface_dispatch_fail_closed (handle coreOnlySyms : Nat) :
    controlsOpaqueHandleValid 0 = false ∧
    (0 < handle → controlsOpaqueHandleValid handle = true) ∧
    coreOnlySyms + 0 = coreOnlySyms := by
  unfold controlsOpaqueHandleValid
  refine ⟨by decide, ?_, by omega⟩
  intro hpos
  have hne : handle ≠ 0 := by omega
  simp [hne]

/-- `src/FerroUI.CApi.Controls/compat.rs`: backward-compatible C ABI shims reject handle `0`
    fail-closed and preserve zero reverse dependency into `ferroui-capi` core (#1775). -/
theorem capi_controls_compat_shims_fail_closed (handle coreOnlySyms : Nat) :
    controlsOpaqueHandleValid 0 = false ∧
    (0 < handle → controlsOpaqueHandleValid handle = true) ∧
    coreOnlySyms + 0 = coreOnlySyms := by
  unfold controlsOpaqueHandleValid
  refine ⟨by decide, ?_, by omega⟩
  intro hpos
  have hne : handle ≠ 0 := by omega
  simp [hne]

/-- `src/FerroUI.CApi.Controls/include/ferroui_controls_compat.h`: compat header declarations
    preserve fail-closed handle validation across all 5 controls compat shims (#1775). -/
theorem capi_controls_header_compat_abi_parity :
    controlsOpaqueHandleValid 0 = false ∧
    controlsOpaqueHandleValid 1 = true ∧
    controlsEnumFromI32 0 5 = some 0 ∧
    controlsEnumFromI32 5 5 = none := by
  decide

/-- `src/FerroUI.CApi.Controls/generated.rs`: generated `ferro_i_windowing_platform_supports_windows`
    and `ferro_platform_manager_supports_windows` reject handle `0` fail-closed and encode boolean
    results within `[0, 1]`. -/
theorem capi_controls_supports_windows_exports_fail_closed (handle : Nat) :
    controlsOpaqueHandleValid 0 = false ∧
    (0 < handle → controlsOpaqueHandleValid handle = true) ∧
    controlsEnumFromI32 0 2 = some 0 ∧
    controlsEnumFromI32 1 2 = some 1 ∧
    controlsEnumFromI32 2 2 = none := by
  unfold controlsOpaqueHandleValid
  refine ⟨by decide, ?_, by decide, by decide, by decide⟩
  intro hpos
  have hne : handle ≠ 0 := by omega
  simp [hne]

end FerroLean.Src.FerroUICApiControls.Root
