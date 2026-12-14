/-!
  # FerroLean.Src.Markup.FerroUIMarkupXaml.XamlIl
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.XamlIl

/-- `TypedStyleProgram` balanced `Style`/`EndStyle` nesting (`1` = open, `0` = close). -/
def styleNestingStep (depth : Nat) (isOpen : Bool) : Option Nat :=
  if isOpen then some (depth + 1)
  else if depth > 0 then some (depth - 1)
  else none

theorem xaml_style_open_close_roundtrip (d : Nat) :
    (styleNestingStep d true >>= fun d' => styleNestingStep d' false) = some d := by
  simp [styleNestingStep, Bind.bind, Option.bind]

end FerroLean.Src.Markup.FerroUIMarkupXaml.XamlIl
