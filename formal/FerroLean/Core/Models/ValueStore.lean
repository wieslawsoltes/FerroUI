import FerroLean.Core.Models.Types

/-!
  # FerroLean.Core.Models.ValueStore
-/

namespace FerroLean.Core.Models.ValueStore
open FerroLean.Core.Models.Types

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

def EffectiveState.WellFormed (s : EffectiveState) : Prop :=
  s.priority ≤ s.basePriority ∧
  BindingPriority.localValue ≤ s.basePriority ∧
  (s.baseIsValue = true → s.priority = s.basePriority ∧ s.value = s.baseValue)

def EffectiveState.setValue (s : EffectiveState) (v : Int) (p : BindingPriority) : EffectiveState :=
  let setsBase := decide (p ≤ s.basePriority) && decide (BindingPriority.localValue ≤ p)
  if p ≤ s.priority then
    if setsBase then
      { s with value := v, baseValue := v, priority := p,
               basePriority := p, baseIsValue := true }
    else
      { s with value := v, priority := p, baseIsValue := false }
  else if setsBase then
    { s with baseValue := v, basePriority := p, baseIsValue := false }
  else
    s

def EffectiveState.beginReevaluation (s : EffectiveState) (clearLocal : Bool) : EffectiveState :=
  let p' := if clearLocal || (s.priority != .localValue && !s.isOverridden) then .unset else s.priority
  let bp' := if clearLocal || (s.basePriority != .localValue && !s.isOverridden) then .unset else s.basePriority
  let shared := s.baseIsValue && decide (p' = bp')
  { s with priority := p', basePriority := bp', baseIsValue := shared }

def EffectiveState.canRemove (s : EffectiveState) : Bool :=
  s.priority == .unset && !s.isOverridden && !s.isCoercedDef

def EffectiveState.removeAnimation (s : EffectiveState) : EffectiveState :=
  { s with value := s.baseValue, priority := s.basePriority, baseIsValue := true }

end FerroLean.Core.Models.ValueStore
