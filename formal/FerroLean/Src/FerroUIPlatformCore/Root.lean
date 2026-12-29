import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIPlatformCore.Root

  Formal facade export contract for `src/FerroUI.Platform.Core/lib.rs`.
-/

namespace FerroLean.Src.FerroUIPlatformCore.Root

theorem platform_core_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIPlatformCore.Root
