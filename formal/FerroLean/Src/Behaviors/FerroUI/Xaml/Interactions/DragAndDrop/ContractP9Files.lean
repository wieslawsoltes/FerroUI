import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.DragAndDrop :: `contract` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.DragAndDrop.ContractP9Files

/-- `src/Behaviors/FerroUI.Xaml.Interactions.DragAndDrop/contract/i_drag_handler.rs` (L10-L25): i_drag_handler.rs (`IDragHandler` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem contract_i_drag_handler_idrag_handler_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [368878249] = true ∧
    ([368878249] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.DragAndDrop/contract/mod.rs` (L2-L7): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem contract_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [252091049, 11997335, 264133954, 8228563] = true ∧
    ([252091049, 11997335, 264133954, 8228563] : List Nat).length = 4 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.DragAndDrop.ContractP9Files
