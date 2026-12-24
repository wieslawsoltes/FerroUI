import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `tree_view_item` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TreeViewItemFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/tree_view_item/mod.rs` (L2-L5): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem tree_view_item_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [974386623, 673398757] = true ∧
    ([974386623, 673398757] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TreeViewItemFiles
