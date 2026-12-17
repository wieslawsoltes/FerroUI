/-!
  # FerroLean.Src.Dock.FerroDockFerro.Internal
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Internal

inductive DWinState | normal | minimized | maximized | fullScreen deriving DecidableEq
inductive MdiState | normal | minimized | maximized deriving DecidableEq

def mdiToDock : MdiState → DWinState
  | .normal => .normal | .minimized => .minimized | .maximized => .maximized

def dockToMdi : DWinState → MdiState
  | .normal => .normal | .minimized => .minimized | .maximized => .maximized | .fullScreen => .normal

theorem dock_window_state_bijection_and_mdi_retraction (m : MdiState) :
    dockToMdi (mdiToDock m) = m ∧ dockToMdi .fullScreen = .normal := by
  cases m <;> decide

end FerroLean.Src.Dock.FerroDockFerro.Internal
