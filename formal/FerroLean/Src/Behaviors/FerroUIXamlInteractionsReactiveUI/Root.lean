/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsReactiveUI.Root
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsReactiveUI.Root

-- 6. src/Behaviors/FerroUI.Xaml.Interactions.ReactiveUI (`navigate_back_action.rs:L37-52`)
def canNavigateBack (enabled hasRouter : Bool) (stackDepth : Nat) : Bool :=
  enabled && hasRouter && decide (0 < stackDepth)

theorem behaviors_reactiveui_nav_back_prevents_underflow (en hr : Bool) (depth : Nat) :
    (depth = 0 → canNavigateBack en hr depth = false) ∧
    (canNavigateBack en hr depth = true ↔ en = true ∧ hr = true ∧ 0 < depth) := by
  unfold canNavigateBack
  constructor
  · intro h; subst h; simp
  · simp [and_assoc]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsReactiveUI.Root
