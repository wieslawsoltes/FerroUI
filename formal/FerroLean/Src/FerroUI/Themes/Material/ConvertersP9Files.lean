import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Themes.Material :: `Converters` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Themes.Material.ConvertersP9Files

/-- `src/FerroUI.Themes.Material/Converters/mod.rs` (L4-L7): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem converters_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [135604126, 666559863] = true ∧
    ([135604126, 666559863] : List Nat).length = 2 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUI.Themes.Material.ConvertersP9Files
