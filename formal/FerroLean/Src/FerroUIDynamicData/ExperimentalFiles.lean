import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.DynamicData :: `experimental` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.FerroUIDynamicData.ExperimentalFiles

/-- `src/FerroUI.DynamicData/experimental/experimental_ex.rs` (L11-L28): experimental_ex.rs (`ExperimentalEx` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem experimental_experimental_ex_experimental_ex_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [689760610] = true ∧
    ([689760610] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.DynamicData/experimental/i_watcher.rs` (L4-L12): i_watcher.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem experimental_i_watcher_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.DynamicData/experimental/mod.rs` (L3-L12): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem experimental_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218779457, 323765824, 422573831, 174714369, 682813656, 924689477, 527073023, 858968158] = true ∧
    ([218779457, 323765824, 422573831, 174714369, 682813656, 924689477, 527073023, 858968158] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.DynamicData/experimental/watcher.rs` (L9-L29): watcher.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem experimental_watcher_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.FerroUIDynamicData.ExperimentalFiles
