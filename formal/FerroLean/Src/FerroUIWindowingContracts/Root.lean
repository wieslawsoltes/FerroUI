import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIWindowingContracts.Root

  Formal facade export contract for `src/FerroUI.Windowing.Contracts/lib.rs`.
-/

namespace FerroLean.Src.FerroUIWindowingContracts.Root

theorem windowing_contracts_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIWindowingContracts.Root
