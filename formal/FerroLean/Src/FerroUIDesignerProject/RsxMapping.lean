/-!
  # FerroLean.Src.FerroUIDesignerProject.RsxMapping
-/

namespace FerroLean.Src.FerroUIDesignerProject.RsxMapping

theorem rsx_literal_source_range_confined_and_nonempty
    (openEnd start src len closeStart : Nat)
    (h1 : openEnd ≤ start) (h2 : start ≤ src) (h3 : 1 ≤ len) (h4 : src + len ≤ closeStart) :
    openEnd ≤ start ∧ start < src + len ∧ src + len ≤ closeStart := by
  omega

end FerroLean.Src.FerroUIDesignerProject.RsxMapping
