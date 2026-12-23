/-!
  # FerroLean.Src.FerroUIReactive.Subjects
-/

namespace FerroLean.Src.FerroUIReactive.Subjects

def trimCap (cap : Nat) (xs : List Nat) : List Nat :=
  xs.drop (xs.length - cap)

theorem replay_subject_trim_enforces_capacity_and_window (cap : Nat) (xs : List Nat) :
    (trimCap cap xs).length ≤ cap ∧
    (xs.length ≤ cap → trimCap cap xs = xs) := by
  unfold trimCap
  refine ⟨by simp; omega, ?_⟩
  intro h
  have hz : xs.length - cap = 0 := by omega
  simp [hz]

end FerroLean.Src.FerroUIReactive.Subjects
