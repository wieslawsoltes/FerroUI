/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonCore.Root
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.Root

def clampTarget (n : Nat) (idx delta : Int) : Int :=
  if idx + delta < 0 then 0
  else if ((n - 1 : Nat) : Int) < idx + delta then ((n - 1 : Nat) : Int)
  else idx + delta

theorem ribbon_customization_move_target_always_in_bounds (n : Nat) (hn : 0 < n) (idx delta : Int) :
    0 ≤ clampTarget n idx delta ∧ clampTarget n idx delta < (n : Int) := by
  unfold clampTarget
  by_cases h1 : idx + delta < 0
  · simp only [h1, ↓reduceIte]; omega
  · by_cases h2 : ((n - 1 : Nat) : Int) < idx + delta
    · simp only [h1, h2, ↓reduceIte]; omega
    · simp only [h1, h2, ↓reduceIte]; omega

end FerroLean.Components.FerroRibbon.FerroRibbonCore.Root
