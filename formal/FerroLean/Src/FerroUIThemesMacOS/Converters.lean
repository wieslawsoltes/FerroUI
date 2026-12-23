/-!
  # FerroLean.Src.FerroUIThemesMacOS.Converters
-/

namespace FerroLean.Src.FerroUIThemesMacOS.Converters

inductive FilterKind | lrTop | lrBot | tbLeft | tbRight | singleTL deriving DecidableEq

def convRad (k : FilterKind) (tl tr br bl m : Int) : Int × Int × Int × Int :=
  match k with
  | .lrTop => (tl * m, 0, tr * m, 0)
  | .lrBot => (bl * m, 0, br * m, 0)
  | .tbLeft => (0, tl * m, 0, bl * m)
  | .tbRight => (0, tr * m, 0, br * m)
  | .singleTL => (tl * m, 0, 0, 0)

theorem macos_corner_radius_converter_sparsity_and_zero_mult (k : FilterKind) (tl tr br bl m : Int) :
    convRad k tl tr br bl 0 = (0, 0, 0, 0) ∧
    (convRad .lrTop tl tr br bl m).2.1 = 0 ∧ (convRad .lrTop tl tr br bl m).2.2.2 = 0 ∧
    (convRad .tbLeft tl tr br bl m).1 = 0 ∧ (convRad .tbLeft tl tr br bl m).2.2.1 = 0 := by
  cases k <;> simp [convRad]

end FerroLean.Src.FerroUIThemesMacOS.Converters
