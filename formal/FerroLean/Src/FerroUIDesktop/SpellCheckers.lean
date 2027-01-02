/-!
  # FerroUI.Desktop: which spell checker is registered

  The model of the conditions on the four functions `register_spell_checker` in
  `app_builder_desktop_extensions.rs`, of which a build has the ones whose condition holds.
-/

namespace FerroLean.Src.FerroUIDesktop.SpellCheckers

inductive System where
  | macOS
  | windows
  | linux
  | other
  deriving DecidableEq

def isMacOS (system : System) : Bool := system == .macOS
def isWindows (system : System) : Bool := system == .windows
/-- With the feature `spell-checker`. -/
def isDictionary (system : System) (feature : Bool) : Bool := system == .linux && feature
/-- `not(any(..))` of the other three. -/
def isNone (system : System) (feature : Bool) : Bool :=
  !(system == .macOS || system == .windows || (system == .linux && feature))

/-- `app_builder_desktop_extensions.rs`: every build has exactly one of the functions, and only Linux
    with the feature has the one with dictionaries. -/
theorem desktop_has_one_spell_checker (system : System) (feature : Bool) :
    [isMacOS system, isWindows system, isDictionary system feature, isNone system feature].count true = 1 ∧
    (isDictionary system feature = true ↔ system = .linux ∧ feature = true) := by
  cases system <;> cases feature <;> decide

end FerroLean.Src.FerroUIDesktop.SpellCheckers
