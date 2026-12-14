/-!
  # FerroLean.Src.Windows.FerroUIWin32.OpenGl
-/

namespace FerroLean.Src.Windows.FerroUIWin32.OpenGl

structure AngleLease where
  clients : Nat
  released : Bool
  deriving DecidableEq

def AngleLease.dispose (s : AngleLease) : Bool × AngleLease :=
  if s.released then (false, s)
  else
    let rem := s.clients - 1
    (decide (rem = 0), ⟨rem, true⟩)

theorem angle_display_lease_idempotent_dispose_and_terminate (c : Nat) :
    let (term1, s1) := (AngleLease.mk c false).dispose
    let (term2, s2) := s1.dispose
    (term1 = true ↔ c ≤ 1) ∧ term2 = false ∧ s2 = s1 := by
  dsimp only
  unfold AngleLease.dispose
  simp only [Bool.false_eq_true, ↓reduceIte, decide_eq_true_eq]
  exact ⟨by omega, trivial, trivial⟩

end FerroLean.Src.Windows.FerroUIWin32.OpenGl
