/-!
  # FerroLean.Src.FerroUIIdentMacros.Root
-/

namespace FerroLean.Src.FerroUIIdentMacros.Root

-- 4. src/FerroUI.Ident.Macros (`lib.rs:L252-256`)
def isValidIdentFirst (c : Char) : Bool :=
  c == '_' || ('A' ≤ c && c ≤ 'Z') || ('a' ≤ c && c ≤ 'z')

def isValidIdent (s : String) : Bool :=
  match s.toList with
  | [] => false
  | c :: _ => isValidIdentFirst c

theorem ident_macros_rejects_empty_and_leading_digit :
    isValidIdent "" = false ∧
    isValidIdent "0abc" = false ∧
    isValidIdent "_valid" = true := by
  decide

end FerroLean.Src.FerroUIIdentMacros.Root
