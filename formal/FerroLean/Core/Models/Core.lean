import FerroLean.Core.Models.Types

/-!
  # FerroLean.Core.Models.Core
-/

namespace FerroLean.Layout

/-- Exact 1D hold interval `[low, high)` (plus `high = +Inf` includes `+Inf`),
    mirroring `ferroui_base::layout::measure_hold::MeasureHold` per axis. -/
structure HoldAxis where
  low  : FVal
  high : FVal
  deriving Repr, DecidableEq

end FerroLean.Layout

namespace FerroLean.Layout.HoldAxis

def isPosInf : FVal → Bool
  | .posInf => true
  | _       => false

def contains (h : HoldAxis) (x : FVal) : Bool :=
  if h.low.isNaN || h.high.isNaN || x.isNaN then false
  else
    FVal.le h.low x && (FVal.lt x h.high || isPosInf h.high)

def any : HoldAxis := ⟨.fin 0, .posInf⟩

end FerroLean.Layout.HoldAxis
