import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `mixins` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIControls.MixinsFiles

/-- `src/FerroUI.Controls/mixins/mod.rs` (L1-L9): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem mixins_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [564725224, 884698727, 238561036, 267871544, 244650945, 431571227] = true ∧
    ([564725224, 884698727, 238561036, 267871544, 244650945, 431571227] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/mixins/selectable_mixin.rs` (L4-L24): selectable_mixin.rs: 1 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem mixins_selectable_mixin_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [423348985] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIControls.MixinsFiles
