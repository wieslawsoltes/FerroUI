import FerroLean.Core.Models.Types
import FerroLean.Core.Models.ValueStore
import FerroLean.Src.FerroUIBase.PropertyStorePart01

/-!
  # FerroLean.Src.FerroUIBase.PropertyStorePart02
-/

namespace FerroLean.Src.FerroUIBase.PropertyStorePart02
open FerroLean.Core.Models.Types
open FerroLean.Core.Models.ValueStore
open FerroLean.Src.FerroUIBase.PropertyStorePart01

theorem animation_preserves_local_base (vLocal vAnim : Int) :
    let s0 := EffectiveState.init vLocal .localValue
    let s1 := s0.setValue vAnim .animation
    s1.value = vAnim ∧ s1.priority = .animation ∧
    s1.baseValue = vLocal ∧ s1.basePriority = .localValue ∧ s1.WellFormed := by
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · rfl
  · rfl
  · rfl
  · rfl
  · exact set_value_preserves_well_formed _ _ _ (init_well_formed vLocal .localValue)

theorem non_animation_under_animation_updates_base_only (vLocal vAnim vLocal2 : Int) :
    let s0 := (EffectiveState.init vLocal .localValue).setValue vAnim .animation
    let s1 := s0.setValue vLocal2 .localValue
    s1.value = vAnim ∧ s1.priority = .animation ∧
    s1.baseValue = vLocal2 ∧ s1.basePriority = .localValue := by
  refine ⟨rfl, rfl, rfl, rfl⟩

/-- **BUG WITNESS**: Removing the last animation frame via `reevaluateBuggy`
    (`reevaluate_effective_values` before fix) destroys an underlying `LocalValue`! -/
theorem buggy_reevaluate_destroys_local_under_animation (vLocal vAnim : Int) :
    let animated := (EffectiveState.init vLocal .localValue).setValue vAnim .animation
    reevaluateBuggy (some animated) [] = none := by
  rfl

/-- **FIX VERIFICATION**: `reevaluateFixed` restores the exact underlying `LocalValue`
    with `priority = LocalValue`, `basePriority = LocalValue`, `baseIsValue = true`,
    and preserves `WellFormed` for ALL `vLocal` and `vAnim`! -/
theorem fixed_reevaluate_preserves_local_under_animation (vLocal vAnim : Int) :
    let animated := (EffectiveState.init vLocal .localValue).setValue vAnim .animation
    reevaluateFixed (some animated) [] = some (EffectiveState.init vLocal .localValue) := by
  rfl

/-- General theorem: whenever a non-overridden `EffectiveState` has `priority = Animation`
    and `basePriority = LocalValue`, `finishReevalFixed` after `beginReevaluation false`
    with no remaining frames restores `baseValue` at `LocalValue` and preserves `WellFormed`. -/
theorem finish_reeval_fixed_restores_any_local_base (s : EffectiveState)
    (hp : s.priority = .animation) (hb : s.basePriority = .localValue)
    (ho : s.isOverridden = false) (hc : s.isCoercedDef = false) :
    let res := finishReevalFixed (some (s.beginReevaluation false))
    res = some { s with value := s.baseValue, priority := .localValue,
                        basePriority := .localValue, baseIsValue := true } ∧
    (∀ st, res = some st → st.WellFormed) := by
  simp only [EffectiveState.beginReevaluation, finishReevalFixed, EffectiveState.canRemove,
    EffectiveState.removeAnimation, hp, hb, ho, hc]
  refine ⟨rfl, ?_⟩
  intro st hst
  injection hst with hst
  rw [← hst]
  exact ⟨BindingPriority.le_refl _, BindingPriority.le_refl _, fun _ => ⟨rfl, rfl⟩⟩

theorem remove_animation_well_formed (s : EffectiveState)
    (hlb : BindingPriority.localValue ≤ s.basePriority) :
    s.removeAnimation.WellFormed := by
  exact ⟨BindingPriority.le_refl _, hlb, fun _ => ⟨rfl, rfl⟩⟩

/-- A node in the inheritance ancestor chain for a single inheritable property. -/
structure InheritNode where
  effective : Option Int
  inheritedCount : Nat
  deriving Repr, DecidableEq

/-- Spec: walk every ancestor in the chain and take the first `some v`. -/
def lookupInheritedSpec : List InheritNode → Option Int
  | [] => none
  | n :: rest =>
    match n.effective with
    | some v => some v
    | none   => lookupInheritedSpec rest

/-- Optimized skip-pointer traversal: skips any ancestor with `inheritedCount = 0`
    (faithful mirror of `ValueStore::inheritance_ancestor`). -/
def lookupInheritedFast : List InheritNode → Option Int
  | [] => none
  | n :: rest =>
    if n.inheritedCount == 0 then
      lookupInheritedFast rest
    else
      match n.effective with
      | some v => some v
      | none   => lookupInheritedFast rest

/-- Accounting invariant maintained by `ValueStore`: any node holding an inheritable
    effective value has `inheritedCount > 0`. -/
def ChainCountValid : List InheritNode → Prop
  | [] => True
  | n :: rest => (n.effective.isSome → n.inheritedCount > 0) ∧ ChainCountValid rest

/-- **Skip-Pointer Equivalence Theorem**: Under `ChainCountValid`, the fast skip-pointer
    lookup returns the EXACT same value as walking every ancestor! -/
theorem lookup_inherited_fast_eq_spec (chain : List InheritNode) (h : ChainCountValid chain) :
    lookupInheritedFast chain = lookupInheritedSpec chain := by
  induction chain with
  | nil => rfl
  | cons n rest ih =>
    rcases h with ⟨hcount, hrest⟩
    simp only [lookupInheritedFast, lookupInheritedSpec]
    cases heff : n.effective with
    | none =>
      by_cases hz : (n.inheritedCount == 0) = true
      · simp [hz, ih hrest]
      · simp [hz, ih hrest]
    | some v =>
      have hpos : n.inheritedCount > 0 := hcount (by simp [heff])
      have hne : (n.inheritedCount == 0) = false := by
        simp only [beq_eq_false_iff_ne]
        omega
      simp [hne]

/-- Full `ValueStore::get_value` resolution precedence:
    `Own Effective > Inherited (if inherits) > Property Default`. -/
def getValue (own : Option Int) (inherits : Bool) (ancestors : List InheritNode) (defaultVal : Int) : Int :=
  match own with
  | some v => v
  | none =>
    if inherits then
      match lookupInheritedSpec ancestors with
      | some v => v
      | none   => defaultVal
    else defaultVal

theorem get_value_own_dominates (v : Int) (inherits : Bool) (ancestors : List InheritNode) (d : Int) :
    getValue (some v) inherits ancestors d = v := rfl

theorem get_value_inherited_dominates_default (v : Int) (ancestors : List InheritNode) (d : Int)
    (h : lookupInheritedSpec ancestors = some v) :
    getValue none true ancestors d = v := by
  simp [getValue, h]

theorem get_value_non_inheritable_uses_default (ancestors : List InheritNode) (d : Int) :
    getValue none false ancestors d = d := rfl

end FerroLean.Src.FerroUIBase.PropertyStorePart02
