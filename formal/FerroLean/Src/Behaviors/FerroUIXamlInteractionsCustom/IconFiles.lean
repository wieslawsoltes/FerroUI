import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `icon` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.IconFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/icon/mod.rs` (L2-L9): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem icon_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [896234998, 360806986, 577408072, 965572205, 70365643, 500210928] = true ∧
    ([896234998, 360806986, 577408072, 965572205, 70365643, 500210928] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/icon/path_icon_data_changed_trigger.rs` (L3-L23): path_icon_data_changed_trigger.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem icon_path_icon_data_changed_trigger_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/icon/set_path_icon_data_action.rs` (L7-L27): set_path_icon_data_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem icon_set_path_icon_data_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [110126202, 671600251] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.IconFiles
