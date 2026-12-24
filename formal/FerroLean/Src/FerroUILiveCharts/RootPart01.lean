/-!
  # FerroLean.Src.FerroUILiveCharts.RootPart01
-/

namespace FerroLean.Src.FerroUILiveCharts.RootPart01

/-- `LiveCharts` `Stacker`: separate positive/negative sums satisfy `posSum + negSum = signedTotal`. -/
def stackTotals : List Int → Int × Int × Int
  | [] => (0, 0, 0)
  | x :: xs =>
      let (p, n, t) := stackTotals xs
      if x ≥ 0 then (p + x, n, t + x) else (p, n + x, t + x)

theorem livecharts_stacker_conservation (xs : List Int) :
    let (p, n, t) := stackTotals xs
    p ≥ 0 ∧ n ≤ 0 ∧ p + n = t := by
  induction xs with
  | nil => simp [stackTotals]
  | cons x rest ih =>
      unfold stackTotals
      rcases h : stackTotals rest with ⟨p, n, t⟩
      rw [h] at ih
      dsimp only
      split <;> omega

end FerroLean.Src.FerroUILiveCharts.RootPart01
