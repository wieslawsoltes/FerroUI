/-!
  # FerroLean.Src.Behaviors.FerroUIXamlBehaviors.Root
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlBehaviors.Root

-- 1. src/Behaviors/FerroUI.Xaml.Behaviors (`lib.rs:L44-62`)
def registerBundle (s : List String) : List String :=
  if "interactivity" ∈ s then s else "interactivity" :: s

theorem behaviors_bundle_register_idempotent (s : List String) :
    registerBundle (registerBundle s) = registerBundle s ∧
    "interactivity" ∈ registerBundle s := by
  unfold registerBundle
  by_cases h : "interactivity" ∈ s
  · simp [h]
  · simp [h]

end FerroLean.Src.Behaviors.FerroUIXamlBehaviors.Root
