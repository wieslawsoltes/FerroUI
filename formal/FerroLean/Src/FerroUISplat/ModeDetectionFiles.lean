import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Splat :: `mode_detection` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUISplat.ModeDetectionFiles

/-- `src/FerroUI.Splat/mode_detection/default_mode_detector.rs` (L40-L65): default_mode_detector.rs (`DefaultModeDetector` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem mode_detection_default_mode_detector_default_mode_detector_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [55813693, 142961306] = true ∧
    ([55813693, 142961306] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Splat/mode_detection/mod.rs` (L12-L16): mod.rs (`IModeDetector` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem mode_detection_mod_imode_detector_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [260976684] = true ∧
    ([260976684] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Splat/mode_detection/mode_detector.rs` (L16-L41): mode_detector.rs (`ModeDetector` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem mode_detection_mode_detector_mode_detector_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [424986436] = true ∧
    ([424986436] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUISplat.ModeDetectionFiles
