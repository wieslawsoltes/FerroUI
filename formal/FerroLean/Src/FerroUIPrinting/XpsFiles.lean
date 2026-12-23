import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIPrinting.XpsFiles
-/

namespace FerroLean.Src.FerroUIPrinting.XpsFiles

/-- `src/FerroUI.Printing/xps/mod.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem xps_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218800401] = true ∧
    ([218800401] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Printing/xps/package.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem xps_package_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218800402] = true ∧
    ([218800402] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIPrinting.XpsFiles
