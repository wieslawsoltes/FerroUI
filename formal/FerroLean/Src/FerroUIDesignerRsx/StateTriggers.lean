/-!
  # FerroLean.Src.FerroUIDesignerRsx.StateTriggers
-/

namespace FerroLean.Src.FerroUIDesignerRsx.StateTriggers

def projectTriggers (isOpaque : Bool) (valid : Nat → Bool) (items : List Nat) : List Nat :=
  if isOpaque then [] else items.filter valid

theorem rsx_trigger_markup_opaque_empty_and_len_le (valid : Nat → Bool) (items : List Nat) (o : Bool) :
    projectTriggers true valid items = [] ∧
    (projectTriggers o valid items).length ≤ items.length ∧
    ∀ x ∈ projectTriggers o valid items, valid x = true := by
  cases o with
  | true => simp [projectTriggers]
  | false =>
    unfold projectTriggers
    refine ⟨rfl, List.length_filter_le _ _, ?_⟩
    intro x hx
    exact (List.mem_filter.mp hx).2

end FerroLean.Src.FerroUIDesignerRsx.StateTriggers
