/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUIServicesFerro.RootPart01
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUIServicesFerro.RootPart01

-- 22. src/Dock/FerroDock.Model.ReactiveUI.Services.Ferro (`dock_reactive_user_control.rs:L45-73`)
def serialReplace (prev next : Option Nat) : Option Nat × Option Nat :=
  (next, prev) -- returns (newActive, disposedOld)

theorem dock_services_ferro_serial_single_active (prev : Option Nat) (n : Nat) :
    (serialReplace prev (some n)).1 = some n ∧
    (serialReplace (some n) none).2 = some n := by
  exact ⟨rfl, rfl⟩

end FerroLean.Src.Dock.FerroDockModelReactiveUIServicesFerro.RootPart01
