/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlLoader.Parsers
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.Parsers

def propRefSyntaxValid (colons dots nameLen : Nat) : Bool :=
  decide (colons ≤ 1) && decide (dots ≤ 1) && decide (0 < nameLen)

theorem property_reference_unique_colon_dot_and_nonempty_name (c d n : Nat) :
    propRefSyntaxValid 2 d n = false ∧
    propRefSyntaxValid c 2 n = false ∧
    propRefSyntaxValid c d 0 = false ∧
    (propRefSyntaxValid c d n = true → c ≤ 1 ∧ d ≤ 1 ∧ 0 < n) := by
  unfold propRefSyntaxValid
  refine ⟨by simp, by simp, by simp, ?_⟩
  simp only [Bool.and_eq_true, decide_eq_true_eq]
  omega

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.Parsers
