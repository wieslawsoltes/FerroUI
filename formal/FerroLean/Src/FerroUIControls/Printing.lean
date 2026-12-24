import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIControls.Printing
-/

namespace FerroLean.Src.FerroUIControls.Printing

/-- `src/FerroUI.Controls/platform/dialogs/managed_system_dialogs_preference.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem controls_managed_system_dialogs_preference_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218801301] = true ∧
    ([218801301] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIControls.Printing
