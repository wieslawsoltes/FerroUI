/-!
  # FerroLean.Src.FerroUIDesignerCore.Ast
-/

namespace FerroLean.Src.FerroUIDesignerCore.Ast

theorem xml_text_source_span_monotone_and_well_formed
    (shift : Nat → Nat) (hmono : ∀ a b, a ≤ b → shift a ≤ shift b)
    (start i j : Nat) (hij : i ≤ j) :
    start + i ≤ start + i + shift i ∧
    start + i + shift i ≤ start + j + shift j := by
  have hs := hmono i j hij
  omega

end FerroLean.Src.FerroUIDesignerCore.Ast
