/-!
  # FerroLean.Components.FerroRibbon.FerroRibbon.Mvvm
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.Mvvm

def lookupRes (own dictFallback sys : Option (Option Nat)) : Option (Option Nat) :=
  match own with
  | some v => some v
  | none => match dictFallback with
    | some v => some v
    | none => sys

theorem ribbon_template_resource_lookup_precedence_and_null_stop
    (v : Option Nat) (df sys : Option (Option Nat)) :
    lookupRes (some v) df sys = some v ∧
    lookupRes (some none) df sys = some none ∧
    lookupRes none none sys = sys := by
  simp [lookupRes]

end FerroLean.Components.FerroRibbon.FerroRibbon.Mvvm
