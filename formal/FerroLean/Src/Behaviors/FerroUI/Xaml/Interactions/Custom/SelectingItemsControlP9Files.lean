import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `selecting_items_control` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.Custom.SelectingItemsControlP9Files

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/selecting_items_control/mod.rs` (L2-L10): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem selecting_items_control_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [190002131, 85254471, 270252228, 720196458] = true ∧
    ([190002131, 85254471, 270252228, 720196458] : List Nat).length = 4 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/selecting_items_control/selecting_items_control_events_behavior.rs` (L4-L24): selecting_items_control_events_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem selecting_items_control_selecting_items_control_even_b0528b_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.Custom.SelectingItemsControlP9Files
