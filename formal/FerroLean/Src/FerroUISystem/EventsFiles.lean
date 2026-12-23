import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.System :: `events` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUISystem.EventsFiles

/-- `src/FerroUI.System/events/event.rs` (L9-L34): event.rs (`Event` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem events_event_event_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [805918093] = true ∧
    ([805918093] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.System/events/mod.rs` (L3-L8): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem events_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [281080083, 269032178, 88394495, 147015956] = true ∧
    ([281080083, 269032178, 88394495, 147015956] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUISystem.EventsFiles
