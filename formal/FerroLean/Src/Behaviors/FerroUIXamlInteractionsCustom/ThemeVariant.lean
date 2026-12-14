/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ThemeVariant
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ThemeVariant

def applyTvUpdates (st : Option Nat × Option Nat) (vs : List (Option Nat)) : Option Nat × Option Nat :=
  vs.foldl (fun s v => (s.1, v)) st

theorem theme_variant_behavior_restores_initial_after_updates
    (init v0 : Option Nat) (vs : List (Option Nat)) :
    (applyTvUpdates (init, v0) vs).1 = init := by
  unfold applyTvUpdates
  induction vs generalizing v0 with
  | nil => rfl
  | cons v tl ih => exact ih v

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ThemeVariant
