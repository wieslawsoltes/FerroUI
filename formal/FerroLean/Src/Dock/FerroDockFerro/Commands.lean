/-!
  # FerroLean.Src.Dock.FerroDockFerro.Commands
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Commands

inductive ScrollDir | left | right | up | down deriving DecidableEq

def dirDelta : ScrollDir → Int × Int
  | .left => (-1, 0) | .right => (1, 0) | .up => (0, -1) | .down => (0, 1)

theorem scroll_viewer_line_direction_unit_steps_orthogonal (d : ScrollDir) :
    let (dx, dy) := dirDelta d
    dx.natAbs + dy.natAbs = 1 ∧ (dx = 0 ∨ dy = 0) := by
  cases d <;> decide

end FerroLean.Src.Dock.FerroDockFerro.Commands
