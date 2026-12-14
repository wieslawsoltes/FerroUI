/-!
  # FerroLean.Src.FerroUIDesigner.WorkspaceTimeline
-/

namespace FerroLean.Src.FerroUIDesigner.WorkspaceTimeline

def timelineRuler (duration : Int) (stored : Option (Int × Int)) : Option (Int × Int) :=
  if duration ≤ 0 then none
  else match stored with
    | some (s, e) => if 0 ≤ s ∧ s < e ∧ e ≤ duration then some (s, e) else some (0, duration)
    | none => some (0, duration)

theorem timeline_viewport_positive_span_and_fallback (dur : Int) (st : Option (Int × Int)) :
    (dur ≤ 0 → timelineRuler dur st = none) ∧
    (∀ s e, timelineRuler dur st = some (s, e) → 0 ≤ s ∧ s < e ∧ e ≤ dur) := by
  unfold timelineRuler
  refine ⟨fun h => by simp [h], ?_⟩
  intro s e h
  by_cases hd : dur ≤ 0
  · simp [hd] at h
  · simp only [hd, ↓reduceIte] at h
    cases st with
    | none => simp only [Option.some.injEq, Prod.mk.injEq] at h; omega
    | some p =>
      rcases p with ⟨ps, pe⟩
      by_cases hv : 0 ≤ ps ∧ ps < pe ∧ pe ≤ dur
      · simp only [hv, ↓reduceIte, Option.some.injEq, Prod.mk.injEq] at h
        rcases h with ⟨rfl, rfl⟩; exact hv
      · simp only [hv, ↓reduceIte, Option.some.injEq, Prod.mk.injEq] at h
        rcases h with ⟨rfl, rfl⟩; omega

end FerroLean.Src.FerroUIDesigner.WorkspaceTimeline
