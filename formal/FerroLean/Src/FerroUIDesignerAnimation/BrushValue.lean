/-!
  # FerroLean.Src.FerroUIDesignerAnimation.BrushValue
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.BrushValue

inductive GradShape | linear | radial | conic deriving DecidableEq

def shapeName : GradShape → String
  | .linear => "LinearGradientBrush"
  | .radial => "RadialGradientBrush"
  | .conic => "ConicGradientBrush"

def shapeFromName (s : String) : Option GradShape :=
  if s = "LinearGradientBrush" then some .linear
  else if s = "RadialGradientBrush" then some .radial
  else if s = "ConicGradientBrush" then some .conic
  else none

def shapeFields : GradShape → Nat | .linear => 2 | .radial => 4 | .conic => 2

theorem gradient_shape_defaults_roundtrip_and_field_counts (g : GradShape) :
    shapeFromName (shapeName g) = some g ∧
    shapeFromName "Unknown" = none ∧
    2 ≤ shapeFields g := by
  cases g <;> decide

end FerroLean.Src.FerroUIDesignerAnimation.BrushValue
