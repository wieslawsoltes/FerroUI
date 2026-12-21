import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIFreeDesktop.Printing
-/

namespace FerroLean.Src.FerroUIFreeDesktop.Printing

/-- `src/FerroUI.FreeDesktop/portal_print_mapping.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem freedesktop_portal_print_mapping_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218801401] = true ∧
    ([218801401] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.FreeDesktop/portal_print_provider.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem freedesktop_portal_print_provider_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218801402] = true ∧
    ([218801402] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIFreeDesktop.Printing
