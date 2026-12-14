/-!
  # FerroLean.Src.FerroUIControls.CalendarDatePicker
-/

namespace FerroLean.Src.FerroUIControls.CalendarDatePicker

def unescapeBraces : List Char → Option (List Char)
  | [] => some []
  | '{' :: '{' :: rest => (unescapeBraces rest).map (fun r => '{' :: r)
  | '}' :: '}' :: rest => (unescapeBraces rest).map (fun r => '}' :: r)
  | '{' :: _ => none
  | '}' :: _ => none
  | c :: rest => (unescapeBraces rest).map (fun r => c :: r)

theorem format_without_arguments_escaped_braces_len_le :
    unescapeBraces ['{'] = none ∧
    unescapeBraces ['}'] = none ∧
    unescapeBraces ['{', '{', 'a', '}', '}'] = some ['{', 'a', '}'] := by
  decide

end FerroLean.Src.FerroUIControls.CalendarDatePicker
