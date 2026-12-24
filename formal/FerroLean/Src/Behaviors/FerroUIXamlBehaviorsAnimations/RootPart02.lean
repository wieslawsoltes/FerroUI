/-!
  # FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.RootPart02
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.RootPart02

def acceptGe (v b : Int) : Bool := decide (b ≤ v)
def acceptLe (v b : Int) : Bool := decide (v ≤ b)

theorem argument_out_of_range_bounds_and_trichotomy (v lo hi b : Int) :
    ((acceptGe v lo && acceptLe v hi) = true ↔ lo ≤ v ∧ v ≤ hi) ∧
    ((acceptGe v b || acceptLe v b) = true) ∧
    ((acceptGe v b && acceptLe v b) = true ↔ v = b) := by
  refine ⟨?_, ?_, ?_⟩
  · simp [acceptGe, acceptLe]
  · simp only [acceptGe, acceptLe, Bool.or_eq_true, decide_eq_true_eq]; omega
  · simp only [acceptGe, acceptLe, Bool.and_eq_true, decide_eq_true_eq]; omega

end FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.RootPart02
