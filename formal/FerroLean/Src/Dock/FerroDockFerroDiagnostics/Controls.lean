/-!
  # FerroLean.Src.Dock.FerroDockFerroDiagnostics.Controls
-/

namespace FerroLean.Src.Dock.FerroDockFerroDiagnostics.Controls

inductive DockTag | target | dragArea | dropArea deriving DecidableEq

def tagStyleIdx : DockTag → Nat | .target => 0 | .dragArea => 1 | .dropArea => 2
def setPointerOver (cur next : Option Nat) : Bool × Option Nat :=
  (decide (cur ≠ next), next)

theorem debug_overlay_adorner_tag_index_and_idempotent_hover (t : DockTag) (c : Option Nat) :
    tagStyleIdx t < 3 ∧ (setPointerOver c c).1 = false := by
  cases t <;> simp [tagStyleIdx, setPointerOver]

end FerroLean.Src.Dock.FerroDockFerroDiagnostics.Controls
