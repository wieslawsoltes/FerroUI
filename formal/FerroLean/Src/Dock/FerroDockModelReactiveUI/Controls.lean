/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUI.Controls
-/

namespace FerroLean.Dock.ReactiveControls

def togglePane (b : Bool) : Bool := !b
def openPane (_b : Bool) : Bool := true
def closePane (_b : Bool) : Bool := false

theorem split_view_dock_toggle_involution_and_open_close (b : Bool) :
    togglePane (togglePane b) = b ∧
    togglePane (openPane b) = closePane b ∧
    togglePane (closePane b) = openPane b ∧
    (48 : Nat) < 320 := by
  cases b <;> decide

end FerroLean.Dock.ReactiveControls
