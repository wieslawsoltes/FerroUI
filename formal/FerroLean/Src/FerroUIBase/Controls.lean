import FerroLean.Core.Models.BoardAndRibbonComponents

/-!
  # FerroLean.Src.FerroUIBase.Controls
-/

namespace FerroLean.Src.FerroUIBase.Controls
open FerroLean.Core.Models.BoardAndRibbonComponents

inductive ThemeVariant where
  | defaultTheme
  | light
  | dark
  | custom (parent : ThemeVariant)
  deriving Repr, DecidableEq

/-- Exact theme inheritance chain traversal (`theme -> inherit_variant -> ... -> defaultTheme`). -/
def lookupThemeChain (lookup : ThemeVariant → Option Int) : ThemeVariant → Option Int
  | .defaultTheme => lookup .defaultTheme
  | .light => (lookup .light).orElse (fun _ => lookup .defaultTheme)
  | .dark => (lookup .dark).orElse (fun _ => lookup .defaultTheme)
  | .custom p => (lookup (.custom p)).orElse (fun _ => lookupThemeChain lookup p)

/-- Faithful mirror of `ResourceDictionary::try_get_resource`:
    1. Own `inner` map
    2. `theme_dictionaries` along `ThemeVariant` inheritance chain
    3. `merged_dictionaries` scanned in **reverse order** (last merged wins!) -/
def lookupResourceDict (own : Option Int) (themeLookup : ThemeVariant → Option Int)
    (theme : ThemeVariant) (merged : List (Option Int)) : Option Int :=
  match own with
  | some v => some v
  | none =>
    match lookupThemeChain themeLookup theme with
    | some v => some v
    | none =>
      merged.reverse.findSome? id

/-- Own dictionary entries ALWAYS take precedence over theme and merged dictionaries. -/
theorem resource_dict_own_wins (v : Int) (tl : ThemeVariant → Option Int)
    (t : ThemeVariant) (m : List (Option Int)) :
    lookupResourceDict (some v) tl t m = some v := rfl

/-- Theme dictionary entries take precedence over merged dictionaries when own is absent. -/
theorem resource_dict_theme_beats_merged (v : Int) (tl : ThemeVariant → Option Int)
    (t : ThemeVariant) (m : List (Option Int)) (ht : lookupThemeChain tl t = some v) :
    lookupResourceDict none tl t m = some v := by
  simp [lookupResourceDict, ht]

/-- In `merged_dictionaries`, appending a newer dictionary with `some v` overrides all
    earlier merged dictionaries (last-merged-wins semantics!). -/
theorem resource_dict_last_merged_wins (tl : ThemeVariant → Option Int) (t : ThemeVariant)
    (ht : lookupThemeChain tl t = none) (earlier : List (Option Int)) (v : Int) :
    lookupResourceDict none tl t (earlier ++ [some v]) = some v := by
  simp [lookupResourceDict, ht, List.reverse_append, List.findSome?]

end FerroLean.Src.FerroUIBase.Controls
