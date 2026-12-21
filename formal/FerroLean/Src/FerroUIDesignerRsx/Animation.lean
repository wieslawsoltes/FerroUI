/-!
  # FerroLean.Src.FerroUIDesignerRsx.Animation
-/

namespace FerroLean.Src.FerroUIDesignerRsx.Animation

def admitRetime (dur t : Nat) (seen : List (Nat × Nat)) (prop : Nat) : Option (List (Nat × Nat)) :=
  if t > dur ∨ (prop, t) ∈ seen then none else some ((prop, t) :: seen)

theorem rsx_animation_retime_bounds_and_collision_rejection
    (dur t prop : Nat) (seen next : List (Nat × Nat)) :
    admitRetime dur t seen prop = some next →
    t ≤ dur ∧ (prop, t) ∉ seen ∧ next.length = seen.length + 1 := by
  unfold admitRetime
  by_cases h : t > dur ∨ (prop, t) ∈ seen
  · simp [h]
  · simp only [h, ↓reduceIte, Option.some.injEq]
    intro hne; subst hne
    exact ⟨by omega, fun hm => h (Or.inr hm), rfl⟩

end FerroLean.Src.FerroUIDesignerRsx.Animation
