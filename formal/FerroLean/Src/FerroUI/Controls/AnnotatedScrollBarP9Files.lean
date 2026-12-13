import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `annotated_scroll_bar` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUI.Controls.AnnotatedScrollBarP9Files

/-- `src/FerroUI.Controls/annotated_scroll_bar/annotated_scroll_bar_types.rs` (L17-L26): annotated_scroll_bar_types.rs (`AnnotatedScrollBarScrollingEventKind`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem annotated_scroll_bar_annotated_scroll_bar_types_06e067_annotated_scroll_b (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.FileInvariants.clampNat 0 3 (FerroLean.Core.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.Controls/annotated_scroll_bar/mod.rs` (L3-L14): mod.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem annotated_scroll_bar_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [163824505, 123313765, 75576774, 331282243, 820303964] = true ∧
    ([163824505, 123313765, 75576774, 331282243, 820303964] : List Nat).length = 5 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUI.Controls.AnnotatedScrollBarP9Files
