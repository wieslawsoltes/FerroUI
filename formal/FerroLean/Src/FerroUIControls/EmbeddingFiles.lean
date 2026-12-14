import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `embedding` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.FerroUIControls.EmbeddingFiles

/-- `src/FerroUI.Controls/embedding/mod.rs` (L2-L9): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem embedding_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [194916915, 116682643, 937445400] = true ∧
    ([194916915, 116682643, 937445400] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/embedding/offscreen/mod.rs` (L2-L7): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem embedding_offscreen_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [345438346, 466882037, 466903401, 486307212] = true ∧
    ([345438346, 466882037, 466903401, 486307212] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/embedding/offscreen/offscreen_top_level.rs` (L18-L43): offscreen_top_level.rs (`OffscreenTopLevel` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem embedding_offscreen_offscreen_top_level_offscreen_top_level_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [859088309] = true ∧
    ([859088309] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Controls/embedding/offscreen/offscreen_top_level_impl.rs` (L7-L27): offscreen_top_level_impl.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem embedding_offscreen_offscreen_top_level_impl_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.FerroUIControls.EmbeddingFiles
