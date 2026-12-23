/-!
  # FerroLean.Src.FerroUIDevTools.Root
-/

namespace FerroLean.Src.FerroUIDevTools.Root

-- 7. src/FerroUI.DevTools (`protocol.rs:L65-113`)
def cdpNormDepth (d : Int) : Option Nat :=
  if d < -1 || d == 0 || d > 256 then none
  else if d == -1 then some 256
  else some d.toNat

theorem devtools_cdp_depth_bounded (d : Int) (eff : Nat)
    (h : cdpNormDepth d = some eff) :
    1 ≤ eff ∧ eff ≤ 256 := by
  unfold cdpNormDepth at h
  by_cases h1 : (d < -1 || d == 0 || d > 256) = true
  · simp [h1] at h
  · have h1f : (d < -1 || d == 0 || d > 256) = false := Bool.eq_false_iff.mpr h1
    simp only [h1f, Bool.false_eq_true, ↓reduceIte] at h
    by_cases h2 : (d == -1) = true
    · simp only [h2, ↓reduceIte, Option.some.injEq] at h; subst h; omega
    · have h2f : (d == -1) = false := Bool.eq_false_iff.mpr h2
      simp only [h2f, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
      subst h
      simp only [Bool.or_eq_true, decide_eq_true_eq, beq_iff_eq, not_or] at h1
      have hne : d ≠ -1 := by intro heq; simp [heq] at h2
      omega

end FerroLean.Src.FerroUIDevTools.Root
