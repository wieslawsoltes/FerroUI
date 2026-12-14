/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUI.Services
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUI.Services

def resolveOnce (state : Option Bool) (res : Bool) : Option Bool :=
  match state with | some r => some r | none => some res

theorem dock_dispatcher_shared_terminal_outcome_idempotent (r1 r2 : Bool) :
    resolveOnce (resolveOnce none r1) r2 = some r1 := by
  rfl

end FerroLean.Src.Dock.FerroDockModelReactiveUI.Services
