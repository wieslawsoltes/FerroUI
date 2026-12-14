/-!
  # FerroLean.Src.Markup.FerroUIMarkupSyntax.SelectorGrammar
-/

namespace FerroLean.Src.Markup.FerroUIMarkupSyntax.SelectorGrammar

theorem selector_subslice_span_range_bounds (inPtr inLen txtPtr txtLen : Nat)
    (hlo : inPtr ≤ txtPtr) (hhi : txtPtr + txtLen ≤ inPtr + inLen) :
    let start := txtPtr - inPtr
    let endPos := start + txtLen
    start ≤ endPos ∧ endPos - start = txtLen ∧ endPos ≤ inLen := by
  dsimp
  omega

end FerroLean.Src.Markup.FerroUIMarkupSyntax.SelectorGrammar
