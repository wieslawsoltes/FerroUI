/-!
  # FerroLean.Src.FerroUIControls.PipsPager
-/

namespace FerroLean.Src.FerroUIControls.PipsPager

def pipNext (n i : Nat) (wrap : Bool) : Nat :=
  if i + 1 < n then i + 1 else if wrap then 0 else i

def pipPrev (n i : Nat) (wrap : Bool) : Nat :=
  if i > 0 then i - 1 else if wrap then n - 1 else 0

theorem pips_pager_wrap_next_prev_mutual_inverse (n i : Nat) (hn : 1 < n) (hi : i < n) :
    pipNext n i true < n ∧ pipPrev n i true < n ∧
    pipPrev n (pipNext n i true) true = i ∧
    pipNext n (pipPrev n i true) true = i ∧
    pipPrev n 0 false = 0 ∧ pipNext n (n - 1) false = n - 1 := by
  unfold pipNext pipPrev
  refine ⟨?_, ?_, ?_, ?_, by simp, ?_⟩
  · split
    · omega
    · simp; omega
  · split
    · omega
    · simp; omega
  · by_cases h : i + 1 < n
    · simp only [h, ↓reduceIte]
      have hpos : i + 1 > 0 := by omega
      simp [hpos]
    · simp only [h, ↓reduceIte]; simp; omega
  · by_cases h : i > 0
    · simp only [h, ↓reduceIte]
      have hlt : i - 1 + 1 < n := by omega
      simp only [hlt, ↓reduceIte]; omega
    · have hnot : ¬ (n - 1 + 1 < n) := by omega
      simp [h, hnot]; omega
  · have hnot : ¬ (n - 1 + 1 < n) := by omega
    simp [hnot]

end FerroLean.Src.FerroUIControls.PipsPager
