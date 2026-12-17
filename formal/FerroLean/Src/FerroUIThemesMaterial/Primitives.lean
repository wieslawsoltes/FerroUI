/-!
  # FerroLean.Src.FerroUIThemesMaterial.Primitives
-/

namespace FerroLean.Src.FerroUIThemesMaterial.Primitives

def isVert (nItems totalW availW minH tallestH : Nat) : Bool :=
  decide (nItems = 1) || decide (availW < totalW) || (decide (0 < minH) && decide (minH < tallestH))

theorem material_infobar_horizontal_guarantees_fit_and_padding
    (n tw aw mh th : Nat) :
    isVert 1 tw aw mh th = true ∧
    (isVert n tw aw mh th = false →
      n ≠ 1 ∧ tw ≤ aw ∧ (0 < mh → th ≤ mh)) := by
  unfold isVert
  refine ⟨by simp, ?_⟩
  simp only [Bool.or_eq_false_iff, Bool.and_eq_false_iff, decide_eq_false_iff_not]
  rintro ⟨⟨hn, htw⟩, hmh⟩
  refine ⟨hn, by omega, fun hpos => ?_⟩
  rcases hmh with h1 | h2 <;> omega

end FerroLean.Src.FerroUIThemesMaterial.Primitives
