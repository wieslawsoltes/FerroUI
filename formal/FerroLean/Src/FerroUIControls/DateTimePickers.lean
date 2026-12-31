/-!
  # FerroLean.Src.FerroUIControls.DateTimePickers
-/

namespace FerroLean.Src.FerroUIControls.DateTimePickers

theorem date_time_picker_viewport_pool_bounds (k sel total : Nat) (hsel : sel < total) :
    (2 * k + 1) % 2 = 1 ∧ 1 ≤ 2 * k + 1 ∧
    let nonLoop := min k sel + min k (total - 1 - sel) + 1
    1 ≤ nonLoop ∧ nonLoop ≤ total ∧ nonLoop ≤ 2 * k + 1 := by
  dsimp
  omega

/-- Clamps a scroll slot to `[0, total - 1]` for non-looping `DateTimePickerPanel` selectors
    (`date_time_picker_panel.rs`, #2619). -/
def clampSlotNonLoop (slot total : Int) : Int :=
  max 0 (min slot (total - 1))

/-- **DateTimePickerPanel Euclidean Loop & Non-Loop Clamp Law (`date_time_picker_panel.rs`, #2619)**:
    1. Euclidean division and remainder reconstruct every looping slot identically
       (`total * (slot.ediv total) + slot.emod total = slot`) with remainder strictly in
       `[0, total)`, eliminating single-cycle jumps across loop wrap boundaries.
    2. Non-looping panels clamp every slot (including negative/overscrolled offsets) into
       `[0, total - 1]`. -/
theorem date_time_picker_euclidean_slot_and_clamp_sound
    (slot total : Int) (ht : 0 < total) :
    total * (slot.ediv total) + slot.emod total = slot ∧
    0 ≤ slot.emod total ∧ slot.emod total < total ∧
    0 ≤ clampSlotNonLoop slot total ∧ clampSlotNonLoop slot total < total := by
  refine ⟨Int.mul_ediv_add_emod slot total, Int.emod_nonneg slot (by omega), Int.emod_lt_of_pos slot ht, ?_, ?_⟩
  · dsimp [clampSlotNonLoop]; omega
  · dsimp [clampSlotNonLoop]; omega

end FerroLean.Src.FerroUIControls.DateTimePickers
