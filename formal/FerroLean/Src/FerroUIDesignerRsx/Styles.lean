/-!
  # FerroLean.Src.FerroUIDesignerRsx.Styles
-/

namespace FerroLean.Src.FerroUIDesignerRsx.Styles

inductive PaletteLayer | shared | default_ | light | dark | highContrast deriving DecidableEq

def fallbackOrder : PaletteLayer → List PaletteLayer
  | .shared => [.shared]
  | .default_ => [.shared, .default_]
  | .light => [.shared, .light, .default_]
  | .dark => [.shared, .dark, .default_]
  | .highContrast => [.shared, .highContrast, .dark, .default_]

theorem rsx_resource_theme_fallback_order_nodup_and_bounds (l : PaletteLayer) :
    (fallbackOrder l).head? = some .shared ∧
    l ∈ fallbackOrder l ∧
    (fallbackOrder l).Nodup ∧
    1 ≤ (fallbackOrder l).length ∧ (fallbackOrder l).length ≤ 4 := by
  cases l <;> decide

end FerroLean.Src.FerroUIDesignerRsx.Styles
