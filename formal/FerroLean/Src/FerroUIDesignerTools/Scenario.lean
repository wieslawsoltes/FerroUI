/-!
  # FerroLean.Src.FerroUIDesignerTools.Scenario
-/

namespace FerroLean.Src.FerroUIDesignerTools.Scenario

inductive CompStatus | missing | resized | matched | changed deriving DecidableEq

def classifyBaseline (actual : Nat × Nat) (expected : Option (Nat × Nat))
    (diffPx maxPx : Nat) : CompStatus :=
  match expected with
  | none => .missing
  | some exp =>
    if actual ≠ exp then .resized
    else if diffPx ≤ maxPx then .matched
    else .changed

theorem scenario_baseline_comparison_four_way_monotone_tolerance
    (act : Nat × Nat) (exp : Option (Nat × Nat)) (d m1 m2 : Nat) (hm : m1 ≤ m2) :
    classifyBaseline act none d m1 = .missing ∧
    (classifyBaseline act exp d m1 = .matched → classifyBaseline act exp d m2 = .matched) := by
  refine ⟨rfl, ?_⟩
  cases exp with
  | none => simp [classifyBaseline]
  | some e =>
    unfold classifyBaseline
    by_cases he : act ≠ e
    · simp [he]
    · simp only [he, ↓reduceIte]
      by_cases h1 : d ≤ m1
      · have h2 : d ≤ m2 := Nat.le_trans h1 hm
        simp [h1, h2]
      · simp [h1]

end FerroLean.Src.FerroUIDesignerTools.Scenario
