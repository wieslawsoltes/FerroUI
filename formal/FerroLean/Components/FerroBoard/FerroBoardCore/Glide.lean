/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Glide
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Glide

def addTrail (n : Nat) : Nat := if n < 500 then n + 1 else n

theorem glide_gesture_trail_cap_500_preserved (n : Nat) (h : n ≤ 500) :
    addTrail n ≤ 500 ∧ addTrail n = min (n + 1) 500 := by
  unfold addTrail
  split <;> omega

end FerroLean.Components.FerroBoard.FerroBoardCore.Glide
