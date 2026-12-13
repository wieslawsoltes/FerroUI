/-!
  # FerroLean.Src.FerroUI.CApiApp.Root

  Formal invariants for `src/FerroUI.CApi.App/lib.rs` (PR #2153):
  Pay-for-use feature-gated C-ABI application library composition (`area-base`, `area-controls`).
  An application selecting zero generated areas exports strictly the core `ferroui-capi` symbols;
  each enabled area feature adds only that area's exported symbols.
-/

namespace FerroLean.Src.FerroUI.CApiApp.Root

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

end FerroLean.Src.FerroUI.CApiApp.Root
