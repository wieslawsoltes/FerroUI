import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIRenderingContracts.Root

  Formal facade export contract for `src/FerroUI.Rendering.Contracts/lib.rs`.
-/

namespace FerroLean.Src.FerroUIRenderingContracts.Root

theorem rendering_contracts_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIRenderingContracts.Root
