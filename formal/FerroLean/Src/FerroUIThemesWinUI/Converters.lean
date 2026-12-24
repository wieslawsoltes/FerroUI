/-!
  # FerroLean.Src.FerroUIThemesWinUI.Converters
-/

namespace FerroLean.Src.FerroUIThemesWinUI.Converters

def edgeSum (t : Int × Int × Int × Int) : Int := t.1 + t.2.1 + t.2.2.1 + t.2.2.2

theorem winui_corner_radius_uniform_edge_sum_and_nonneg (c m : Int) (hc : 0 ≤ c) (hm : 0 ≤ m) :
    edgeSum (c * m, 0, c * m, 0) = 2 * (c * m) ∧
    edgeSum (c * m, 0, 0, 0) = c * m ∧
    0 ≤ c * m := by
  unfold edgeSum
  have h2 : ∀ x : Int, x + 0 + x + 0 = 2 * x := fun x => by omega
  have h1 : ∀ x : Int, x + 0 + 0 + 0 = x := fun x => by omega
  exact ⟨h2 (c * m), h1 (c * m), Int.mul_nonneg hc hm⟩

end FerroLean.Src.FerroUIThemesWinUI.Converters
