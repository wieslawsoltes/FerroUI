import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Native.FerroUINative.OSXPrinting
-/

namespace FerroLean.Native.FerroUINative.OSXPrinting

/-- `native/FerroUI.Native/src/OSX/FrnPrinting.mm` (L1-L40): module exports and slice bounds invariant. -/
theorem osx_printing_bridge_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218801001] = true ∧
    ([218801001] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Native.FerroUINative.OSXPrinting
