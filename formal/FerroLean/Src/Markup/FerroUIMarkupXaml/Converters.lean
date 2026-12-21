/-!
  # FerroLean.Src.Markup.FerroUIMarkupXaml.Converters
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.Converters

def parsePairs : List Int → Option (List (Int × Int))
  | [] => some []
  | [_] => none
  | x :: y :: rest => (parsePairs rest).map (fun ps => (x, y) :: ps)

theorem points_list_parser_even_length_bijection (xs : List Int) :
    ∀ ps, parsePairs xs = some ps → 2 * ps.length = xs.length := by
  match xs with
  | [] => intro ps h; simp [parsePairs] at h; subst h; simp
  | [x] => intro ps h; simp [parsePairs] at h
  | x :: y :: rest =>
    intro ps h
    simp only [parsePairs, Option.map_eq_some_iff] at h
    rcases h with ⟨ps', hrec, rfl⟩
    have ih := points_list_parser_even_length_bijection rest ps' hrec
    simp; omega

end FerroLean.Src.Markup.FerroUIMarkupXaml.Converters
