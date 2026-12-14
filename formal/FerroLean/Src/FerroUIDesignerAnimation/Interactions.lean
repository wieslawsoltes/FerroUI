/-!
  # FerroLean.Src.FerroUIDesignerAnimation.Interactions
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.Interactions

def setKeys (old next : Nat → Option Nat) (keys : List Nat) : List Nat :=
  keys.filter (fun k => decide (next k ≠ none) && decide (old k ≠ next k))

def remKeys (next : Nat → Option Nat) (keys : List Nat) : List Nat :=
  keys.filter (fun k => decide (next k = none))

theorem interaction_property_edits_minimal_and_disjoint
    (old next : Nat → Option Nat) (keys : List Nat) (k : Nat) :
    setKeys old old keys = [] ∧
    ¬ (k ∈ setKeys old next keys ∧ k ∈ remKeys next keys) := by
  unfold setKeys remKeys
  refine ⟨?_, ?_⟩
  · rw [List.filter_eq_nil_iff]; intro x _; simp
  · rintro ⟨h1, h2⟩
    simp only [List.mem_filter, Bool.and_eq_true, decide_eq_true_eq] at h1 h2
    exact h1.2.1 h2.2

end FerroLean.Src.FerroUIDesignerAnimation.Interactions
