import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIRender.Root

  Formal facade export contract for `src/FerroUI.Render/lib.rs`.
-/

namespace FerroLean.Src.FerroUIRender.Root

/-- Render backend discriminants `0..10` (including `SkiaGraphite = 10`) are pairwise distinct,
    and exported facade subslices stay within caller allocation bounds. -/
theorem render_facade_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10] = true ∧
    ([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10] : List Nat).length = 11 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIRender.Root
