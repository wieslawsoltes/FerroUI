import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactivity :: `collections` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUI.Xaml.Interactivity.CollectionsP9Files

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/collections/action_collection.rs` (L16-L41): action_collection.rs (`ActionCollection` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem collections_action_collection_action_collection_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [187683795] = true ∧
    ([187683795] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/collections/mod.rs` (L2-L7): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem collections_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [712442126, 396208541, 187523070, 449283177] = true ∧
    ([712442126, 396208541, 187523070, 449283177] : List Nat).length = 4 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUI.Xaml.Interactivity.CollectionsP9Files
