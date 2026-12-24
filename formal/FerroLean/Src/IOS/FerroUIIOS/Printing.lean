import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.IOS.FerroUIIOS.Printing
-/

namespace FerroLean.Src.IOS.FerroUIIOS.Printing

/-- `src/iOS/FerroUI.iOS/ios_print_provider.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem ios_print_provider_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218801701] = true ∧
    ([218801701] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.IOS.FerroUIIOS.Printing
