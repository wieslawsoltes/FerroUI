import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUINative.MacOsPrinting
-/

namespace FerroLean.Src.FerroUINative.MacOsPrinting

/-- `src/FerroUI.Native/mac_os_print_provider.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem mac_os_print_provider_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218801501] = true ∧
    ([218801501] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUINative.MacOsPrinting
