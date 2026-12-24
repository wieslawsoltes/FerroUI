/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ScrollViewer
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ScrollViewer

def inViewport (c0 c1 c2 c3 : Bool) : Bool := c0 || c1 || c2 || c3
def fullyInViewport (c0 c1 c2 c3 : Bool) : Bool := c0 && c1 && c2 && c3

theorem viewport_four_corners_fully_implies_in_viewport (c0 c1 c2 c3 : Bool) :
    (fullyInViewport c0 c1 c2 c3 = true → inViewport c0 c1 c2 c3 = true) ∧
    !(inViewport c0 c1 c2 c3 == false && fullyInViewport c0 c1 c2 c3 == true) = true := by
  cases c0 <;> cases c1 <;> cases c2 <;> cases c3 <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ScrollViewer
