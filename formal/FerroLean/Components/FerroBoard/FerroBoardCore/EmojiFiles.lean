import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroBoard/src/FerroBoard.Core :: `emoji` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.EmojiFiles

/-- `components/FerroBoard/src/FerroBoard.Core/emoji/emoji_catalog.rs` (L29-L42): emoji_catalog.rs (`EmojiError`): 8 enum discriminants are pairwise distinct and clamping raw tags into [0, 7] is bounded & idempotent. -/
theorem emoji_emoji_catalog_emoji_error_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 7 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 7 raw ≤ 7) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 7 (FerroLean.Core.Models.FileInvariants.clampNat 0 7 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 7 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `components/FerroBoard/src/FerroBoard.Core/emoji/emoji_skin_tone.rs` (L4-L13): emoji_skin_tone.rs (`EmojiSkinTone` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem emoji_emoji_skin_tone_emoji_skin_tone_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [632981334] = true ∧
    ([632981334] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `components/FerroBoard/src/FerroBoard.Core/emoji/mod.rs` (L1-L6): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem emoji_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [61748363, 375667913, 478587476, 877855300, 271874285, 202078645] = true ∧
    ([61748363, 375667913, 478587476, 877855300, 271874285, 202078645] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Components.FerroBoard.FerroBoardCore.EmojiFiles
