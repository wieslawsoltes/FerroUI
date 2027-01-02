/-!
  # FerroUI.Documents.Text: corrections while text is typed

  The table `SYMBOLS` of `correct.rs`. The first entry that the text ends with is the one that is
  taken.
-/

namespace FerroLean.Src.Documents.FerroUIDocumentsText.Corrections

def symbols : List (List Char) := [
  ['(', 'c', ')'], ['(', 'r', ')'], ['(', 't', 'm', ')'], ['.', '.', '.'],
  ['<', '-', '-', '>'], ['<', '-', '>'], ['-', '-', '>'], ['-', '>'],
  ['<', '-', '-'], ['<', '-'], ['=', '=', '>'], ['<', '=', '=']]

/-- The entry that is found for a text. -/
def found (text : List Char) : Option (List Char) := symbols.find? (·.isSuffixOf text)

/-- `correct.rs`: no entry of the table hides one behind it, so each of them can be typed. -/
theorem typed_symbols_are_all_reached : ∀ typed ∈ symbols, found typed = some typed := by
  decide

end FerroLean.Src.Documents.FerroUIDocumentsText.Corrections
