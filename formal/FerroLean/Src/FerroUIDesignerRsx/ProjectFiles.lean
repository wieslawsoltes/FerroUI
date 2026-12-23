import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Rsx :: `project` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIDesignerRsx.ProjectFiles

/-- `src/FerroUI.Designer.Rsx/project/property_fields.rs` (L185-L205): property_fields.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem project_property_fields_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

end FerroLean.Src.FerroUIDesignerRsx.ProjectFiles
