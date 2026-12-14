/-!
  # FerroLean.Src.FerroUIControls.MarkupTypes
-/

namespace FerroLean.Src.FerroUIControls.MarkupTypes

def parseTransLevel (s : String) : Option Nat :=
  match s with
  | "None" => some 0 | "Transparent" => some 1 | "Blur" => some 2
  | "AcrylicBlur" => some 3 | "Mica" => some 4 | _ => none

theorem transparency_level_5_tokens_injective :
    (["None", "Transparent", "Blur", "AcrylicBlur", "Mica"].filterMap parseTransLevel) = [0, 1, 2, 3, 4] ∧
    parseTransLevel "Unknown" = none := by
  decide

end FerroLean.Src.FerroUIControls.MarkupTypes
