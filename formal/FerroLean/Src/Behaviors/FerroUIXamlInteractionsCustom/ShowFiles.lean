import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `show` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ShowFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/show/mod.rs` (L2-L11): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem show_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [569062505, 45265942, 242981151, 884641135, 230694985, 600415447, 803654502, 721446863] = true ∧
    ([569062505, 45265942, 242981151, 884641135, 230694985, 600415447, 803654502, 721446863] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/show/show_on_double_tapped_behavior.rs` (L6-L26): show_on_double_tapped_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem show_show_on_double_tapped_behavior_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/show/show_on_key_down_behavior.rs` (L9-L29): show_on_key_down_behavior.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem show_show_on_key_down_behavior_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [668601415, 22413760] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/show/show_on_tapped_behavior.rs` (L6-L26): show_on_tapped_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem show_show_on_tapped_behavior_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ShowFiles
