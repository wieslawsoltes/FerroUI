import FerroLean.Core.Models.UnicodeBidiAndBreaking

/-!
  # FerroLean.Src.Markup.FerroUIMarkupSyntax.BindingExpressionGrammar
-/

namespace FerroLean.Src.Markup.FerroUIMarkupSyntax.BindingExpressionGrammar
open FerroLean.Core.Models.UnicodeBidiAndBreaking

/-- Law 11: Reverse-order splicing of non-overlapping lexical spans `[s1, e1)` before `[s2, e2)`
    leaves `[s1, e1)` completely untouched in bounds when replacing `[s2, e2)` first. -/
theorem markup_syntax_operand_spans_reverse_safe (s1 e1 s2 e2 len repLen : Nat)
    (hOrd : s1 ≤ e1 ∧ e1 ≤ s2 ∧ s2 ≤ e2 ∧ e2 ≤ len) :
    e1 ≤ s2 ∧ e1 ≤ (len - (e2 - s2)) + repLen := by
  omega

end FerroLean.Src.Markup.FerroUIMarkupSyntax.BindingExpressionGrammar
