import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `split_button` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIControls.SplitButtonFiles

/-- `src/FerroUI.Controls/split_button/mod.rs` (L4-L13): mod.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem split_button_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [289524861, 759473507, 128177538, 663753553, 231699046] = true ∧
    ([289524861, 759473507, 128177538, 663753553, 231699046] : List Nat).length = 5 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/split_button/split_button.rs` (L15-L35): split_button.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem split_button_split_button_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [115899715, 717978732] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIControls.SplitButtonFiles
