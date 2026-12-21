/-!
  # FerroLean.Src.Markup.FerroUIMarkupXaml.Diagnostics
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.Diagnostics

def escapeCharLen (c : Char) : Nat :=
  if c == ' ' || c == '%' || c == '#' || c == '?' then 3 else 1

def escapedLen (cs : List Char) : Nat := (cs.map escapeCharLen).foldl (· + ·) 0

theorem xaml_source_file_uri_prefix_and_escape_bound (c : Char) :
    1 ≤ escapeCharLen c ∧ escapeCharLen c ≤ 3 := by
  unfold escapeCharLen
  split <;> omega

end FerroLean.Src.Markup.FerroUIMarkupXaml.Diagnostics
