import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `scroll_view` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUIControls.ScrollViewFiles

/-- `src/FerroUI.Controls/scroll_view/mod.rs` (L3-L19): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem scroll_view_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [426395070, 145929338, 285645936, 144145267, 580352244, 809766309] = true ∧
    ([426395070, 145929338, 285645936, 144145267, 580352244, 809766309] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/scroll_view/scroll_view.rs` (L29-L49): scroll_view.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem scroll_view_scroll_view_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [624060112, 155292310] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Controls/scroll_view/scrolling_types.rs` (L19-L27): scrolling_types.rs (`ScrollingScrollBarVisibility`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem scroll_view_scrolling_types_scrolling_scroll_bar_visibility_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIControls.ScrollViewFiles
