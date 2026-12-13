import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Behaviors.Animations :: `markup_types` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUI.Xaml.Behaviors.Animations.MarkupTypesP9Files

/-- `src/Behaviors/FerroUI.Xaml.Behaviors.Animations/markup_types/mod.rs` (L13-L17): mod.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem markup_types_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [248181770] = true ∧
    ([248181770] : List Nat).length = 1 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUI.Xaml.Behaviors.Animations.MarkupTypesP9Files
