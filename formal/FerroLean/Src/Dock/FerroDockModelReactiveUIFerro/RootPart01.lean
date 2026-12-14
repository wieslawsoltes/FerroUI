/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUIFerro.RootPart01
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUIFerro.RootPart01

-- 20. src/Dock/FerroDock.Model.ReactiveUI.Ferro (`model_probe.rs:L26-49`)
def probeSelfCastGuard (isIDockableSelf : Bool) (inner : Option Nat) : Option Nat :=
  if isIDockableSelf then none else inner

theorem dock_model_rxui_ferro_blocks_self_cast_cycle (inner : Option Nat) :
    probeSelfCastGuard true inner = none ∧
    probeSelfCastGuard false inner = inner := by
  exact ⟨rfl, rfl⟩

end FerroLean.Src.Dock.FerroDockModelReactiveUIFerro.RootPart01
