/-!
  # FerroLean.Src.FerroUIDesignerAnimation.States
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.States

def synthIds (maxAuthored count : Nat) : List Nat :=
  (List.range count).map (fun i => maxAuthored + i + 1)

theorem synthetic_endpoint_ids_strictly_above_authored_max (m n : Nat) :
    (synthIds m n).length = n ∧
    ∀ id ∈ synthIds m n, m < id := by
  unfold synthIds
  refine ⟨by simp, ?_⟩
  intro id h
  rcases List.mem_map.mp h with ⟨i, _, rfl⟩
  omega

end FerroLean.Src.FerroUIDesignerAnimation.States
