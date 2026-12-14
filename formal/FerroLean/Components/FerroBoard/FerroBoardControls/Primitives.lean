/-!
  # FerroLean.Components.FerroBoard.FerroBoardControls.Primitives
-/

namespace FerroLean.Components.FerroBoard.FerroBoardControls.Primitives

def wrapCols (unbounded : Bool) (w itemW maxCols : Nat) : Nat :=
  let base := if unbounded ∨ itemW = 0 then 8 else max (w / itemW) 1
  if 0 < maxCols then min base maxCols else base

theorem uniform_wrap_panel_columns_pos_and_grid_divmod
    (unb : Bool) (w iw mc i : Nat) :
    let c := wrapCols unb w iw mc
    1 ≤ c ∧ (0 < mc → c ≤ mc) ∧ (i / c) * c + i % c = i ∧ i % c < c := by
  dsimp only
  have hc : 1 ≤ wrapCols unb w iw mc := by
    unfold wrapCols
    by_cases h1 : unb ∨ iw = 0 <;> by_cases h2 : 0 < mc <;> simp [h1, h2] <;> omega
  refine ⟨hc, ?_, ?_, Nat.mod_lt i (by omega)⟩
  · intro hmc; unfold wrapCols; simp [hmc]; omega
  · have hdm := Nat.div_add_mod i (wrapCols unb w iw mc)
    rw [Nat.mul_comm]; exact hdm

end FerroLean.Components.FerroBoard.FerroBoardControls.Primitives
