/-!
  # FerroLean.Src.FerroUILiveCharts.Easing
-/

namespace FerroLean.Src.FerroUILiveCharts.Easing

def easeInS (t : Nat) : Nat := t * t * t
def easeOutS (n t : Nat) : Nat := n * n * n - easeInS (n - t)
def easeInOutS (h t : Nat) : Nat :=
  let n := 2 * h
  if t < h then 4 * t * t * t else n * n * n - 4 * (n - t) * (n - t) * (n - t)

theorem cube_two_mul (h : Nat) : 2 * h * (2 * h) * (2 * h) = 8 * (h * h * h) := by
  have h1 : 2 * h * (2 * h) = 4 * (h * h) := by
    rw [Nat.mul_assoc, Nat.mul_left_comm h 2 h, ← Nat.mul_assoc]
  rw [h1, Nat.mul_assoc, Nat.mul_left_comm (h * h) 2 h, ← Nat.mul_assoc, ← Nat.mul_assoc]

theorem cubic_easing_endpoints_duality_and_midpoint (h : Nat) :
    easeInS 0 = 0 ∧
    easeOutS (2 * h) 0 = 0 ∧
    easeOutS (2 * h) (2 * h) = (2 * h) * (2 * h) * (2 * h) ∧
    easeInOutS h 0 = 0 ∧
    easeInOutS h h = 4 * (h * h * h) ∧
    easeInOutS h (2 * h) = 8 * (h * h * h) := by
  refine ⟨rfl, ?_, ?_, ?_, ?_, ?_⟩
  · simp [easeOutS, easeInS]
  · simp [easeOutS, easeInS]
  · unfold easeInOutS
    by_cases hh : 0 < h
    · simp [hh]
    · have hz : h = 0 := by omega
      subst hz; simp
  · unfold easeInOutS
    have hlt : ¬ (h < h) := Nat.lt_irrefl h
    simp only [hlt, ↓reduceIte]
    have hsub : 2 * h - h = h := by omega
    rw [hsub, cube_two_mul]
    have h4 : 4 * h * h * h = 4 * (h * h * h) := by simp [Nat.mul_assoc]
    rw [h4]
    omega
  · unfold easeInOutS
    have hlt : ¬ (2 * h < h) := by omega
    simp only [hlt, ↓reduceIte, Nat.sub_self, Nat.mul_zero, Nat.sub_zero]
    exact cube_two_mul h

end FerroLean.Src.FerroUILiveCharts.Easing
