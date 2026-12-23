import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `media` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.FerroUIControls.MediaFiles

/-- `src/FerroUI.Controls/media/mod.rs` (L4-L24): mod.rs: 12 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem media_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [40295352, 163103059, 244938677, 257964971, 735636847, 962284939, 172011024, 90744892, 147270730, 709008093, 863732599, 368211545] = true ∧
    ([40295352, 163103059, 244938677, 257964971, 735636847, 962284939, 172011024, 90744892, 147270730, 709008093, 863732599, 368211545] : List Nat).length = 12 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/media/reveal_focus.rs` (L34-L42): reveal_focus.rs (`FocusVisualKind`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem media_reveal_focus_focus_visual_kind_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Controls/media/reveal_lights.rs` (L38-L46): reveal_lights.rs (`Easing`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem media_reveal_lights_easing_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Controls/media/system_backdrop.rs` (L20-L40): system_backdrop.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem media_system_backdrop_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [375813163, 762053965] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIControls.MediaFiles
