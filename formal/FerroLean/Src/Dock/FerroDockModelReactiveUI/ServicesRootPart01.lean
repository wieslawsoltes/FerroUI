/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesRootPart01
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesRootPart01

-- 21. src/Dock/FerroDock.Model.ReactiveUI.Services (`dock_busy_service.rs:L102-118`)
structure BusyState where
  count  : Nat
  isBusy : Bool
  deriving Repr, DecidableEq

def BusyState.inv (s : BusyState) : Prop := s.isBusy = decide (0 < s.count)

def busyBegin (s : BusyState) : BusyState := ⟨s.count + 1, true⟩

def busyEnd (s : BusyState) : BusyState :=
  let c := s.count - 1
  ⟨c, decide (0 < c)⟩

theorem dock_busy_service_balanced_scope (s : BusyState) (_h : s.inv) :
    (busyBegin s).inv ∧ (busyEnd s).inv ∧ busyEnd (busyBegin s) = ⟨s.count, decide (0 < s.count)⟩ := by
  unfold BusyState.inv busyBegin busyEnd at *
  refine ⟨by simp, by simp, ?_⟩
  simp

end FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesRootPart01
