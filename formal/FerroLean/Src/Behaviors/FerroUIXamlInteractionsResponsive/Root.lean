/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsResponsive.Root
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsResponsive.Root

/-- Models `AdaptiveBehavior` threshold qualification (`adaptive_behavior.rs:260`). -/
def adaptiveQualifies (hasWidth hasHeight : Bool) (w minW maxW : Int) : Bool :=
  if !hasWidth && !hasHeight then false
  else if hasWidth then decide (minW ≤ w ∧ w < maxW)
  else true

/-- Law 21: `AdaptiveBehavior` never qualifies when both width and height thresholds are unset,
    and width breakpoints form a convex interval (empty whenever `minW ≥ maxW`). -/
theorem responsive_adaptive_interval_and_unset_guard (w w1 w2 minW maxW : Int) :
    adaptiveQualifies false false w minW maxW = false ∧
    (minW ≥ maxW → adaptiveQualifies true false w minW maxW = false) ∧
    (adaptiveQualifies true false w1 minW maxW = true →
     adaptiveQualifies true false w2 minW maxW = true →
     w1 ≤ w → w ≤ w2 →
     adaptiveQualifies true false w minW maxW = true) := by
  unfold adaptiveQualifies
  refine ⟨rfl, ?_, ?_⟩
  · intro hge
    simp only [Bool.not_true, Bool.false_and, Bool.false_eq_true, ↓reduceIte]
    rw [decide_eq_false_iff_not]
    omega
  · intro h1 h2 hw1 hw2
    simp only [Bool.not_true, Bool.false_and, Bool.false_eq_true, ↓reduceIte, decide_eq_true_eq] at h1 h2 ⊢
    omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsResponsive.Root
