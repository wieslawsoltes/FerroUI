/-!
  # FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.RootPart01
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.RootPart01

-- 2. src/Behaviors/FerroUI.Xaml.Behaviors.Animations (`animation_runner.rs:L48-65`)
def resolveAnimation (hasControl : Bool) (explicitAnim builtAnim : Option Nat) : Option Nat :=
  if !hasControl then none
  else match explicitAnim with
    | some a => some a
    | none => builtAnim

theorem behaviors_anim_explicit_precedes_builder (a : Nat) (built : Option Nat) :
    resolveAnimation true (some a) built = some a ∧
    resolveAnimation false (some a) built = none := by
  exact ⟨rfl, rfl⟩

end FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.RootPart01
