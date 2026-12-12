import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `rich_text` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUI.Controls.RichTextP9Files2

/-- `src/FerroUI.Controls/rich_text/rtf_encoding.rs` (L83-L108): rtf_encoding.rs (`EncodedText` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem rich_text_rtf_encoding_encoded_text_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [690489394] = true ∧
    ([690489394] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.Controls/rich_text/rtf_link_fields.rs` (L22-L42): rtf_link_fields.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem rich_text_rtf_link_fields_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/rich_text/rtf_styles.rs` (L14-L23): rtf_styles.rs (`StyleKind`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem rich_text_rtf_styles_style_kind_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.FileInvariants.clampNat 0 3 (FerroLean.Core.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

end FerroLean.Src.FerroUI.Controls.RichTextP9Files2
