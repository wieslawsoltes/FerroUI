/-!
  # FerroLean.Src.FerroUIRendering3D.RootPart02
-/

namespace FerroLean.Src.FerroUIRendering3D.RootPart02

def dot3 (a b : Int × Int × Int) : Int :=
  a.1 * b.1 + a.2.1 * b.2.1 + a.2.2 * b.2.2

def satInt (s x : Int) : Int :=
  if x < 0 then 0 else if s < x then s else x

theorem sq_nonneg_int (x : Int) : 0 ≤ x * x := by
  rcases Int.le_total 0 x with h | h
  · exact Int.mul_nonneg h h
  · have hn : 0 ≤ -x := by omega
    have hmul := Int.mul_nonneg hn hn
    simpa [Int.neg_mul, Int.mul_neg, Int.neg_neg] using hmul

theorem float3_dot_symm_nonneg_and_saturate_idempotent (a b : Int × Int × Int) (s x : Int) (hs : 0 ≤ s) :
    dot3 a b = dot3 b a ∧
    0 ≤ dot3 a a ∧
    0 ≤ satInt s x ∧ satInt s x ≤ s ∧
    satInt s (satInt s x) = satInt s x := by
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · simp only [dot3, Int.mul_comm]
  · unfold dot3
    have h1 := sq_nonneg_int a.1
    have h2 := sq_nonneg_int a.2.1
    have h3 := sq_nonneg_int a.2.2
    omega
  · unfold satInt; split; omega; split <;> omega
  · unfold satInt; split; omega; split <;> omega
  · unfold satInt
    by_cases h1 : x < 0
    · have h0 : ¬ ((0 : Int) < 0) := by omega
      have hs0 : ¬ (s < 0) := by omega
      simp [h1, h0, hs0]
    · by_cases h2 : s < x
      · have hs1 : ¬ (s < 0) := by omega
        have hs2 : ¬ (s < s) := by omega
        simp [h1, h2, hs1, hs2]
      · simp [h1, h2]

end FerroLean.Src.FerroUIRendering3D.RootPart02
