/-!
  # FerroLean.Src.FerroUILiveCharts.Paint
-/

namespace FerroLean.Src.FerroUILiveCharts.Paint

def stopNum (n i : Nat) : Nat := if n ≤ 1 then 0 else i
def stopDen (n : Nat) : Nat := if n ≤ 1 then 1 else n - 1

theorem uniform_gradient_stops_monotone_and_endpoints (n i j : Nat)
    (hi : i < n) (_hj : j < n) (hij : i ≤ j) :
    stopNum n 0 = 0 ∧
    stopNum n i ≤ stopDen n ∧
    stopNum n i ≤ stopNum n j ∧
    (2 ≤ n → stopNum n (n - 1) = stopDen n) := by
  by_cases h1 : n ≤ 1
  · refine ⟨by simp [stopNum, h1], by simp [stopNum, stopDen, h1], by simp [stopNum, h1], fun h2 => by omega⟩
  · refine ⟨by simp [stopNum, h1], by simp [stopNum, stopDen, h1]; omega,
      by simp [stopNum, h1]; omega, fun _ => by simp [stopNum, stopDen, h1]⟩

end FerroLean.Src.FerroUILiveCharts.Paint
