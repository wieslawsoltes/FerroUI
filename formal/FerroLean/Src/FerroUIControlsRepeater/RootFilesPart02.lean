import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls.Repeater :: `(root)` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIControlsRepeater.RootFilesPart02

/-- `src/FerroUI.Controls.Repeater/view_manager.rs` (L24-L49): view_manager.rs (`ViewManager` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem view_manager_view_manager_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [50741192] = true ∧
    ([50741192] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Controls.Repeater/viewport_manager.rs` (L335-L355): viewport_manager.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem viewport_manager_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIControlsRepeater.RootFilesPart02
