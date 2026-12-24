/-!
  # FerroLean.Src.FerroUIControls.FlexPanel
-/

namespace FerroLean.Src.FerroUIControls.FlexPanel

inductive FlexAlign | flexStart | flexEnd | center | stretch | spaceBetween | spaceAround | spaceEvenly
  deriving DecidableEq, Repr

def detFlexAlign (a : FlexAlign) (hasFree : Bool) (multiLine : Bool) : FlexAlign :=
  match a with
  | .stretch => if hasFree then .stretch else .flexStart
  | .spaceBetween => if hasFree && multiLine then .spaceBetween else .flexStart
  | .spaceAround => if hasFree then .spaceAround else .center
  | .spaceEvenly => if hasFree then .spaceEvenly else .center
  | other => other

theorem flex_align_content_collapses_when_no_free_space (a : FlexAlign) (hf ml : Bool) :
    detFlexAlign (detFlexAlign a hf ml) hf ml = detFlexAlign a hf ml ∧
    (detFlexAlign a false ml = .flexStart ∨ detFlexAlign a false ml = .flexEnd ∨ detFlexAlign a false ml = .center) := by
  cases a <;> cases hf <;> cases ml <;> decide

end FerroLean.Src.FerroUIControls.FlexPanel
