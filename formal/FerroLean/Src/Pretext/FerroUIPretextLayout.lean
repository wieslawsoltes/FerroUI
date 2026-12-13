import FerroLean.Core.Models.DirectDesignerMarkupAndText

/-!
  # FerroLean.Src.Pretext.FerroUIPretextLayout
-/

namespace FerroLean.DirectToolingText

def filterSlots (slots : List LineSlot) (minW : Nat) : List LineSlot :=
  slots.filter (fun s => minW ≤ s.width)

theorem pretext_layout_carved_slots_meet_min_width (slots : List LineSlot) (minW : Nat) :
    (filterSlots slots minW).all (fun s => decide (minW ≤ s.width)) = true := by
  unfold filterSlots
  induction slots with
  | nil => rfl
  | cons s tl ih =>
    by_cases h : minW ≤ s.width <;> simp [List.filter, h, ih]

end FerroLean.DirectToolingText
