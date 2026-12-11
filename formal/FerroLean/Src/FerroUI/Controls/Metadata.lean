/-!
  # FerroLean.Src.FerroUI.Controls.Metadata
-/

namespace FerroLean.Controls.Metadata

structure TplPartAttr where
  name : String
  ty : String
  isRequired : Bool
  deriving DecidableEq, Repr

theorem template_part_attribute_optional_vs_required_disjoint (n t : String) :
    TplPartAttr.mk n t false ≠ TplPartAttr.mk n t true := by
  intro h; cases h

end FerroLean.Controls.Metadata
