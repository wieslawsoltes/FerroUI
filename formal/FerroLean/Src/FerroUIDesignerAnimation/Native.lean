/-!
  # FerroLean.Src.FerroUIDesignerAnimation.Native
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.Native

structure Playback where
  active : Bool
  elapsed : Nat
  deriving DecidableEq

def Playback.stop (_p : Playback) : Playback := ⟨false, 0⟩
def Playback.advance (p : Playback) (t : Nat) : Bool × Playback :=
  if !p.active ∨ t < p.elapsed then (false, p) else (true, ⟨true, t⟩)

theorem native_playback_monotonic_advance_and_stop_reset (p : Playback) (t : Nat) :
    p.stop = ⟨false, 0⟩ ∧
    ((p.advance t).1 = true → p.active = true ∧ p.elapsed ≤ (p.advance t).2.elapsed) := by
  rcases p with ⟨a, e⟩
  refine ⟨rfl, ?_⟩
  cases a with
  | false => simp [Playback.advance]
  | true =>
    unfold Playback.advance
    by_cases ht : t < e
    · simp [ht]
    · simp only [Bool.not_true, Bool.false_eq_true, false_or, ht, ↓reduceIte, true_implies]
      exact ⟨trivial, by omega⟩

end FerroLean.Src.FerroUIDesignerAnimation.Native
