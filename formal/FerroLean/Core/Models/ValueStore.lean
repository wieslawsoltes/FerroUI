import FerroLean.Core.Models.Types

/-!
  # FerroLean.Core.Models.ValueStore
-/

namespace FerroLean.Properties

/-- Dual-slot `EffectiveValue` state faithfully mirroring
    `ferroui_base::property_store::effective_value::EffectiveValue<T>`. -/
structure EffectiveState where
  value          : Int
  baseValue      : Int
  priority       : BindingPriority
  basePriority   : BindingPriority
  baseIsValue    : Bool
  isOverridden   : Bool := false
  isCoercedDef   : Bool := false
  deriving Repr, DecidableEq

/-- Initial effective value created by a write at `(v, p)`. -/
def EffectiveState.init (v : Int) (p : BindingPriority) : EffectiveState :=
  if p = .animation then
    { value := v, baseValue := 0, priority := .animation,
      basePriority := .unset, baseIsValue := false }
  else
    { value := v, baseValue := v, priority := p,
      basePriority := p, baseIsValue := true }

end FerroLean.Properties
