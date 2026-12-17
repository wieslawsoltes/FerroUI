/-!
  # FerroLean.Src.FerroUIThemesMaterial.Converters
-/

namespace FerroLean.Src.FerroUIThemesMaterial.Converters

def addThick (a b : Int × Int × Int × Int) : Int × Int × Int × Int :=
  (a.1 + b.1, a.2.1 + b.2.1, a.2.2.1 + b.2.2.1, a.2.2.2 + b.2.2.2)

theorem material_pair_filters_additive_sum_of_single_corners (tl tr br bl m : Int) :
    addThick (tl * m, 0, 0, 0) (0, 0, tr * m, 0) = (tl * m, 0, tr * m, 0) ∧
    addThick (0, tl * m, 0, 0) (0, 0, 0, bl * m) = (0, tl * m, 0, bl * m) ∧
    addThick (0, tr * m, 0, 0) (0, 0, 0, br * m) = (0, tr * m, 0, br * m) := by
  simp [addThick]

end FerroLean.Src.FerroUIThemesMaterial.Converters
