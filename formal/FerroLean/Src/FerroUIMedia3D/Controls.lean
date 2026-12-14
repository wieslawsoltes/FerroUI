/-!
  # FerroLean.Src.FerroUIMedia3D.Controls
-/

namespace FerroLean.Src.FerroUIMedia3D.Controls

def diffExited (prev over : List Nat) : List Nat :=
  prev.filter (fun x => decide (x ∉ over))

def diffEntered (prev over : List Nat) : List Nat :=
  over.reverse.filter (fun x => decide (x ∉ prev))

theorem viewport3d_pointer_over_diff_disjoint_and_noop (prev over : List Nat) (x : Nat) :
    ¬ (x ∈ diffExited prev over ∧ x ∈ diffEntered prev over) ∧
    diffExited prev prev = [] ∧
    diffEntered prev prev = [] := by
  unfold diffExited diffEntered
  refine ⟨?_, ?_, ?_⟩
  · rintro ⟨h1, h2⟩
    simp only [List.mem_filter, decide_eq_true_eq] at h1 h2
    exact h2.2 h1.1
  · rw [List.filter_eq_nil_iff]
    intro a ha
    simp [ha]
  · rw [List.filter_eq_nil_iff]
    intro a ha
    have ha' : a ∈ prev := List.mem_reverse.mp ha
    simp [ha']

end FerroLean.Src.FerroUIMedia3D.Controls
