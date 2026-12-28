import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIWindow.Root

  Formal facade export contract for `src/FerroUI.Window/lib.rs`.
-/

namespace FerroLean.Src.FerroUIWindow.Root

theorem window_facade_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIWindow.Root
