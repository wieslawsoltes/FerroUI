/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Window
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Window

def centerCoord (rOrigin rSize wSize : Int) : Int :=
  rOrigin + (rSize - wSize) / 2

theorem center_window_containment_and_balanced_margins (rx rw ww : Int)
    (_h1 : 0 ≤ ww) (h2 : ww ≤ rw) :
    let x := centerCoord rx rw ww
    rx ≤ x ∧ x + ww ≤ rx + rw ∧
    centerCoord rx rw rw = rx := by
  dsimp only [centerCoord]
  omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Window
