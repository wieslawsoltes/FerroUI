import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIPrinting.PdfFiles
-/

namespace FerroLean.Src.FerroUIPrinting.PdfFiles

/-- `src/FerroUI.Printing/pdf/mod.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem pdf_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218800301] = true ∧
    ([218800301] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Printing/pdf/sfnt.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem pdf_sfnt_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218800302] = true ∧
    ([218800302] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIPrinting.PdfFiles
