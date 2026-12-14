/-!
  # FerroLean.Src.Markup.FerroUIMarkupXaml.Parsers
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.Parsers

def parenPropValid (openP hasOwner closeP atEnd : Bool) : Bool :=
  if openP then hasOwner && closeP && atEnd else atEnd

theorem property_parser_parenthesized_requires_owner_and_close (hasOwner closeP atEnd : Bool) :
    parenPropValid true false closeP atEnd = false ∧
    parenPropValid true hasOwner false atEnd = false ∧
    parenPropValid true true true true = true := by
  cases hasOwner <;> cases closeP <;> cases atEnd <;> decide

end FerroLean.Src.Markup.FerroUIMarkupXaml.Parsers
