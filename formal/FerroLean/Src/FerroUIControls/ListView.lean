/-!
  # FerroLean.Src.FerroUIControls.ListView
-/

namespace FerroLean.Src.FerroUIControls.ListView

theorem grouped_items_prefix_sum_offset_in_group (startG lenG idx : Nat)
    (h1 : startG ≤ idx) (h2 : idx < startG + lenG) :
    0 < lenG ∧ idx - startG < lenG ∧ startG + (idx - startG) = idx := by
  omega

end FerroLean.Src.FerroUIControls.ListView
