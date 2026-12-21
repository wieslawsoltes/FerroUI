/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TabControl
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TabControl

def tabNext (i n : Int) : Int := min (i + 1) (n - 1)
def tabPrev (i : Int) : Int := max (i - 1) 0

theorem tab_control_index_clamp_bounds_and_interior_inverse (i n : Int)
    (hn : 0 < n) (hi : 0 ≤ i ∧ i ≤ n - 1) :
    0 ≤ tabNext i n ∧ tabNext i n ≤ n - 1 ∧
    0 ≤ tabPrev i ∧ tabPrev i ≤ n - 1 ∧
    tabNext (n - 1) n = n - 1 ∧ tabPrev 0 = 0 ∧
    (i + 1 < n → tabPrev (tabNext i n) = i) ∧
    (0 < i → tabNext (tabPrev i) n = i) := by
  unfold tabNext tabPrev
  omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TabControl
