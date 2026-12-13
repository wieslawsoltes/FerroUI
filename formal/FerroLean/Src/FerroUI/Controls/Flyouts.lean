/-!
  # FerroLean.Src.FerroUI.Controls.Flyouts
-/

namespace FerroLean.Controls.Flyouts

def nextGen64 (g : Nat) : Nat := (g + 1) % (2 ^ 64)

theorem popup_flyout_generation_fence_invalidates_stale (g : Nat) (_hg : g < 2 ^ 64) :
    nextGen64 g < 2 ^ 64 ∧ nextGen64 g ≠ g := by
  unfold nextGen64
  omega

end FerroLean.Controls.Flyouts
