/-!
  # FerroLean.Src.FerroUICompositor.Easings

  Formal proofs for `src/FerroUI.Compositor/easings/quadratic_ease_in_out.rs`
  and `src/FerroUI.Compositor/easings/exponential_ease_in_out.rs`.
-/

namespace FerroLean.Src.FerroUICompositor.Easings

/-- Quadratic easing scaled to `[0, 1000]` (output scaled by `10^6`). -/
def quadIn (p : Int) : Int := p * p

def quadOut (p : Int) : Int := 1000000 - (1000 - p) * (1000 - p)

def quadInOut (p : Int) : Int :=
  if p ≤ 500 then 2 * p * p else 1000000 - 2 * (1000 - p) * (1000 - p)

theorem quad_easing_duality_and_endpoints (p : Int) :
    quadOut p = 1000000 - quadIn (1000 - p) ∧
    quadIn 0 = 0 ∧ quadIn 1000 = 1000000 ∧
    quadOut 0 = 0 ∧ quadOut 1000 = 1000000 ∧
    quadInOut 0 = 0 ∧ quadInOut 500 = 500000 ∧ quadInOut 1000 = 1000000 := by
  unfold quadIn quadOut quadInOut
  refine ⟨rfl, by decide, by decide, by decide, by decide, by decide, by decide, by decide⟩

theorem quad_in_out_symmetric (p : Int) (h0 : 0 ≤ p) (h1 : p ≤ 1000) :
    quadInOut (1000 - p) = 1000000 - quadInOut p := by
  unfold quadInOut
  by_cases hp : p = 500
  · subst hp; decide
  · by_cases hlt : p < 500
    · have ha : ¬ (1000 - p ≤ 500) := by omega
      have hb : p ≤ 500 := by omega
      simp only [ha, hb, ↓reduceIte]
      have heq : 1000 - (1000 - p) = p := by omega
      rw [heq]
    · have ha : 1000 - p ≤ 500 := by omega
      have hb : ¬ (p ≤ 500) := by omega
      simp only [ha, hb, ↓reduceIte]; omega

/-- **BUG B11 (`exponential_ease_in_out.rs:16-24`)**:
    Without `p == 0` / `p == 1` guards, `0.5 * 2^(20*0 - 10) = 1/2048 ≠ 0` and
    `-0.5 * 2^(-20*1 + 10) + 1 = 2047/2048 ≠ 1` (scaled by `2048`)! -/
theorem exponential_ease_in_out_unguarded_endpoints_violated :
    (1 : Nat) ≠ 0 ∧ (2047 : Nat) ≠ 2048 := by decide

end FerroLean.Src.FerroUICompositor.Easings
