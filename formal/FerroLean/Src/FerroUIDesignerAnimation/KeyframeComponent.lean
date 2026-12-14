/-!
  # FerroLean.Src.FerroUIDesignerAnimation.KeyframeComponent
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.KeyframeComponent

inductive BrushForm | literal | object deriving DecidableEq

def keepWritable (form : BrushForm) (opacityUnit : Bool) : BrushForm :=
  if form = .literal ∧ !opacityUnit then .object else form

theorem keep_writable_form_promotes_nonunit_opacity_idempotently (f : BrushForm) (u : Bool) :
    keepWritable (keepWritable f u) u = keepWritable f u ∧
    (keepWritable f u = .literal → u = true) := by
  cases f <;> cases u <;> decide

end FerroLean.Src.FerroUIDesignerAnimation.KeyframeComponent
