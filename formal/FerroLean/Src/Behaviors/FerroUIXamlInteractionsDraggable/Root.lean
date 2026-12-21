/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsDraggable.Root
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsDraggable.Root

-- 4. src/Behaviors/FerroUI.Xaml.Interactions.Draggable (`item_drag_behavior.rs:L158-217`)
inductive DragShift | none | backward | forward
  deriving Repr, DecidableEq

def dragTargetShift (targetStart draggedStart draggedEnd targetMid : Int) : DragShift :=
  if targetStart > draggedStart && draggedEnd ≥ targetMid then .backward
  else if targetStart < draggedStart && draggedStart ≤ targetMid then .forward
  else .none

theorem behaviors_draggable_shift_mutually_exclusive (ts ds de tm : Int) :
    ¬(ts > ds ∧ ts < ds) ∧
    (dragTargetShift ts ds de tm = .backward → ts > ds) ∧
    (dragTargetShift ts ds de tm = .forward → ts < ds) := by
  refine ⟨by omega, ?_, ?_⟩
  · unfold dragTargetShift; split
    · rename_i h; simp only [Bool.and_eq_true, decide_eq_true_eq] at h; intro _; exact h.1
    · split <;> intro h <;> contradiction
  · unfold dragTargetShift; split
    · intro h; contradiction
    · split
      · rename_i _ h; simp only [Bool.and_eq_true, decide_eq_true_eq] at h; intro _; exact h.1
      · intro h; contradiction

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsDraggable.Root
