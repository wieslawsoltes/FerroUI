/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUI.RootPart01
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUI.RootPart01

-- 19. src/Dock/FerroDock.Model.ReactiveUI (`dock_window.rs:L161-179`)
inductive FloatOrNaN | fin (v : Int) | nan
  deriving Repr, DecidableEq

def dockWindowFloatEq : FloatOrNaN → FloatOrNaN → Bool
  | .nan, .nan => true
  | .fin a, .fin b => a == b
  | _, _ => false

theorem dock_model_rxui_nan_eq_reflexive (x : FloatOrNaN) :
    dockWindowFloatEq x x = true := by
  cases x <;> simp [dockWindowFloatEq]

end FerroLean.Src.Dock.FerroDockModelReactiveUI.RootPart01
