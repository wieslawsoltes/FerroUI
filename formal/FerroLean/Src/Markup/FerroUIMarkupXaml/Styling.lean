/-!
  # FerroLean.Src.Markup.FerroUIMarkupXaml.Styling
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.Styling

def resIncludeLookup (loading : Bool) (loaded : Option Nat) : Option Nat :=
  if loading then none else loaded

theorem resource_include_reentrancy_guard_and_once_latch (d : Nat) (loaded : Option Nat) :
    resIncludeLookup true loaded = none ∧
    resIncludeLookup false (some d) = some d := by
  simp [resIncludeLookup]

end FerroLean.Src.Markup.FerroUIMarkupXaml.Styling
