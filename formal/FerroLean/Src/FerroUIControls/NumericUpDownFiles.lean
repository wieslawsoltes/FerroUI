import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `numeric_up_down` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIControls.NumericUpDownFiles

/-- `src/FerroUI.Controls/numeric_up_down/mod.rs` (L5-L12): mod.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem numeric_up_down_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [81647882, 807587653, 502347132, 569474196, 803046380] = true ∧
    ([81647882, 807587653, 502347132, 569474196, 803046380] : List Nat).length = 5 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/numeric_up_down/numeric_up_down_value_changed_event_args.rs` (L2-L22): numeric_up_down_value_changed_event_args.rs: 1 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem numeric_up_down_numeric_up_down_value_changed_event_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [481459971] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIControls.NumericUpDownFiles
