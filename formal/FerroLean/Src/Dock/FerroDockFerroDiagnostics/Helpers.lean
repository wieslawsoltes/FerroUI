/-!
  # FerroLean.Src.Dock.FerroDockFerroDiagnostics.Helpers
-/

namespace FerroLean.Src.Dock.FerroDockFerroDiagnostics.Helpers

def isDebugTarget (t d dr : Bool) : Bool := t || d || dr
def removeOverlay (_s : Option Nat × Option Nat) : Option Nat × Option Nat := (none, none)

theorem debug_overlay_helper_disjunction_and_idempotent_remove
    (t d dr : Bool) (s : Option Nat × Option Nat) :
    (isDebugTarget t d dr = false ↔ t = false ∧ d = false ∧ dr = false) ∧
    removeOverlay (removeOverlay s) = removeOverlay s := by
  cases t <;> cases d <;> cases dr <;> simp [isDebugTarget, removeOverlay]

end FerroLean.Src.Dock.FerroDockFerroDiagnostics.Helpers
