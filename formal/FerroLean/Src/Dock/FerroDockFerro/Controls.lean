/-!
  # FerroLean.Src.Dock.FerroDockFerro.Controls
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Controls

structure OverlayVis where
  pseudoOpen : Bool
  visible : Bool
  hitTest : Bool
  deriving DecidableEq

def syncOverlay (isOpen : Bool) : OverlayVis := ⟨isOpen, isOpen, isOpen⟩

theorem dock_selector_overlay_visibility_hit_test_lockstep (isOpen : Bool) :
    let v := syncOverlay isOpen
    v.pseudoOpen = isOpen ∧ v.visible = isOpen ∧ v.hitTest = isOpen ∧
    syncOverlay false = ⟨false, false, false⟩ := by
  cases isOpen <;> decide

end FerroLean.Src.Dock.FerroDockFerro.Controls
