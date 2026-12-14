/-!
  # FerroLean.Src.FerroUIThemesFluent.RootPart02
-/

namespace FerroLean.Src.FerroUIThemesFluent.RootPart02

inductive ThemeVar | default_ | light | dark | other deriving DecidableEq

def admitKey (k : ThemeVar) : Bool := k == .light || k == .dark
def normVariant : Option ThemeVar → ThemeVar
  | some .dark => .dark
  | _ => .light

theorem fluent_palette_collection_light_dark_domain_and_norm (k : ThemeVar) (o : Option ThemeVar) :
    admitKey .default_ = false ∧ admitKey .other = false ∧
    normVariant (some (normVariant o)) = normVariant o ∧
    (admitKey k = true ↔ k = .light ∨ k = .dark) := by
  cases k <;> cases o with
  | none => decide
  | some x => cases x <;> decide

end FerroLean.Src.FerroUIThemesFluent.RootPart02
