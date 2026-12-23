/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUI.RootPart02
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUI.RootPart02

structure InitRootDock where
  left : Option (List Nat)
  right : Option (List Nat)
  top : Option (List Nat)
  bottom : Option (List Nat)
  deriving DecidableEq

def createRootDock : InitRootDock := ⟨some [], some [], some [], some []⟩

theorem reactive_dock_factory_root_initializes_four_pinned_lists :
    createRootDock.left.isSome = true ∧
    createRootDock.right.isSome = true ∧
    createRootDock.top.isSome = true ∧
    createRootDock.bottom.isSome = true := by
  decide

end FerroLean.Src.Dock.FerroDockModelReactiveUI.RootPart02
