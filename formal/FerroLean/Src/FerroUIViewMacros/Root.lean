import FerroLean.Core.Models.LayoutShapingAndBackends

/-!
  # FerroLean.Src.FerroUIViewMacros.Root
-/

namespace FerroLean.Src.FerroUIViewMacros.Root
open FerroLean.Core.Models.LayoutShapingAndBackends

-- 5. src/FerroUI.View.Macros (`route.rs:L16-37`)
inductive RouteSeg | lit (s : String) | param (p : String) | rest
  deriving Repr, DecidableEq

def appendRouteSeg (segs : List RouteSeg) (next : RouteSeg) : Option (List RouteSeg) :=
  if segs.getLast? == some .rest then none
  else some (segs ++ [next])

theorem view_macros_route_rejects_segment_after_rest (prefixSegs : List RouteSeg) (next : RouteSeg) :
    appendRouteSeg (prefixSegs ++ [.rest]) next = none := by
  unfold appendRouteSeg
  simp

end FerroLean.Src.FerroUIViewMacros.Root
