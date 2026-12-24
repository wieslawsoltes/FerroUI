/-!
  # FerroLean.Src.FerroUIControlsFlipView.Root
-/

namespace FerroLean.Src.FerroUIControlsFlipView.Root

-- 9. src/FerroUI.Controls.FlipView (`flip_view.rs:L205-222`)
def flipHasPrev (shown wraps : Bool) (index : Int) : Bool := shown && (wraps || decide (0 < index))

def flipHasNext (shown wraps : Bool) (index count : Int) : Bool := shown && (wraps || decide (index < count - 1))

theorem controls_flipview_edge_buttons_hidden_without_wrap (count : Int) (_hc : 1 < count) :
    flipHasPrev true false 0 = false ∧
    flipHasNext true false (count - 1) count = false ∧
    flipHasPrev true true 0 = true ∧
    flipHasNext true true (count - 1) count = true := by
  unfold flipHasPrev flipHasNext
  simp

end FerroLean.Src.FerroUIControlsFlipView.Root
