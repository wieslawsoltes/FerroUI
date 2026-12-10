import FerroLean.Core.Types

/-!
  # FerroLean.Properties.ValueStore

  Formal verification of FerroUI's Property System:
  - `src/FerroUI.Base/property_store/effective_value.rs`
  - `src/FerroUI.Base/property_store/value_store.rs`
  - `src/FerroUI.Base/property_store/frame_priority.rs`

  Key verified invariants:
  1. Dual-slot `EffectiveValue` invariant (`priority ≤ basePriority`, `localValue ≤ basePriority`,
     `baseIsValue = true → priority = basePriority ∧ value = baseValue`).
  2. Priority precedence: higher-precedence writes always win; lower-precedence non-animation
     writes never clobber an active animation's effective value while still updating `baseValue`.
  3. **Real bug formalization (`value_store.rs:1638-1641`)**:
     - Proves `buggy_reevaluate_destroys_local_under_animation`: when an animation frame is removed
       while a `LocalValue` sits underneath, `reevaluate_effective_values` (which forgets the
       `base_priority == Unset` guard) silently destroys the `LocalValue`!
     - Proves `fixed_reevaluate_preserves_local_under_animation`: adding the `removeAnimation`
       branch restores `LocalValue` for ALL values and preserves the dual-slot invariant!
  4. Inheritance lookup precedence (`Effective > Inherited > Default`) & skip-pointer equivalence
     (`inheritance_ancestor` optimization matches full ancestor chain traversal).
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

/-- Well-formedness invariant of a live `EffectiveValue`. -/
def EffectiveState.WellFormed (s : EffectiveState) : Prop :=
  s.priority ≤ s.basePriority ∧
  BindingPriority.localValue ≤ s.basePriority ∧
  (s.baseIsValue = true → s.priority = s.basePriority ∧ s.value = s.baseValue)

/-- Initial effective value created by a write at `(v, p)`. -/
def EffectiveState.init (v : Int) (p : BindingPriority) : EffectiveState :=
  if p = .animation then
    { value := v, baseValue := 0, priority := .animation,
      basePriority := .unset, baseIsValue := false }
  else
    { value := v, baseValue := v, priority := p,
      basePriority := p, baseIsValue := true }

/-- Faithful mirror of `EffectiveValue::set_and_raise` dual-slot update. -/
def EffectiveState.setValue (s : EffectiveState) (v : Int) (p : BindingPriority) : EffectiveState :=
  let setsBase := decide (p ≤ s.basePriority) && decide (BindingPriority.localValue ≤ p)
  if p ≤ s.priority then
    if setsBase then
      { s with value := v, baseValue := v, priority := p,
               basePriority := p, baseIsValue := true }
    else
      -- Animation write: splits base slot if it was shared.
      { s with value := v, priority := p, baseIsValue := false }
  else if setsBase then
    -- Non-animation write while animated: updates base slot only.
    { s with baseValue := v, basePriority := p, baseIsValue := false }
  else
    s

/-- Faithful mirror of `EffectiveValueState::begin_reevaluation` (`effective_value.rs:177-190`). -/
def EffectiveState.beginReevaluation (s : EffectiveState) (clearLocal : Bool) : EffectiveState :=
  let p' := if clearLocal || (s.priority != .localValue && !s.isOverridden) then .unset else s.priority
  let bp' := if clearLocal || (s.basePriority != .localValue && !s.isOverridden) then .unset else s.basePriority
  let shared := s.baseIsValue && decide (p' = bp')
  { s with priority := p', basePriority := bp', baseIsValue := shared }

/-- Faithful mirror of `EffectiveValue::can_remove` (`priority == Unset && !overridden && !coerced_default`). -/
def EffectiveState.canRemove (s : EffectiveState) : Bool :=
  s.priority == .unset && !s.isOverridden && !s.isCoercedDef

/-- Faithful mirror of `EffectiveValue::remove_animation`: promotes base slot to effective slot. -/
def EffectiveState.removeAnimation (s : EffectiveState) : EffectiveState :=
  { s with value := s.baseValue, priority := s.basePriority, baseIsValue := true }

/-- A single value entry contributed by an active `ValueFrame`. -/
structure FrameEntry where
  priority : BindingPriority
  frameType : FrameType
  value : Int
  active : Bool := true
  deriving Repr, DecidableEq

/-- Apply one active frame entry during reevaluation if it outranks current priority/base. -/
def applyFrameEntry (curr : Option EffectiveState) (e : FrameEntry) : Option EffectiveState :=
  if !e.active then curr
  else
    match curr with
    | none => some (EffectiveState.init e.value e.priority)
    | some s =>
      let higher :=
        (e.priority < s.priority && e.priority < s.basePriority) ||
        (BindingPriority.animation < e.priority && e.priority < s.basePriority)
      if higher then some (s.setValue e.value e.priority) else some s

/-- Fold highest-precedence frames (descending `frames.iter().rev()`) over an `EffectiveState`. -/
def evalFrames (curr : Option EffectiveState) (frames : List FrameEntry) : Option EffectiveState :=
  frames.foldl applyFrameEntry curr

/-- **BUGGY** post-reevaluation cleanup mirroring `ValueStore::reevaluate_effective_values`
    (`src/FerroUI.Base/property_store/value_store.rs:1638-1641`) BEFORE the fix:
    unconditionally drops the entry whenever `canRemove` is true, ignoring `basePriority`. -/
def finishReevalBuggy (curr : Option EffectiveState) : Option EffectiveState :=
  match curr with
  | none => none
  | some s => if s.canRemove then none else some s

/-- **FIXED** post-reevaluation cleanup mirroring `ValueStore::reevaluate_effective_value`
    (`src/FerroUI.Base/property_store/value_store.rs:1550-1557`) and the fixed
    `reevaluate_effective_values`: restores `removeAnimation` whenever `basePriority ≠ Unset`. -/
def finishReevalFixed (curr : Option EffectiveState) : Option EffectiveState :=
  match curr with
  | none => none
  | some s =>
    if s.canRemove then
      if s.basePriority == .unset then none
      else some s.removeAnimation
    else some s

/-- Full reevaluation pass (buggy vs fixed) given previous effective state and remaining frames. -/
def reevaluateBuggy (prev : Option EffectiveState) (frames : List FrameEntry) : Option EffectiveState :=
  let started := prev.map (·.beginReevaluation false)
  finishReevalBuggy (evalFrames started frames)

def reevaluateFixed (prev : Option EffectiveState) (frames : List FrameEntry) : Option EffectiveState :=
  let started := prev.map (·.beginReevaluation false)
  finishReevalFixed (evalFrames started frames)

/-! ## Dual-Slot Invariant & Precedence Theorems -/

theorem init_wellFormed (v : Int) (p : BindingPriority) :
    (EffectiveState.init v p).WellFormed := by
  unfold EffectiveState.init EffectiveState.WellFormed
  cases p <;> simp <;> decide

theorem setValue_preserves_wellFormed (s : EffectiveState) (v : Int) (p : BindingPriority)
    (h : s.WellFormed) :
    (s.setValue v p).WellFormed := by
  rcases h with ⟨hpb, hlb, hshared⟩
  unfold EffectiveState.setValue EffectiveState.WellFormed
  by_cases hp : p ≤ s.priority
  · by_cases hb : (decide (p ≤ s.basePriority) && decide (BindingPriority.localValue ≤ p)) = true
    · simp only [hp, hb, ↓reduceIte]
      simp only [Bool.and_eq_true, decide_eq_true_eq] at hb
      exact ⟨BindingPriority.le_refl p, hb.2, fun _ => by simp⟩
    · simp only [hp, hb, ↓reduceIte]
      exact ⟨BindingPriority.le_trans hp hpb, hlb, fun hc => by cases hc⟩
  · by_cases hb : (decide (p ≤ s.basePriority) && decide (BindingPriority.localValue ≤ p)) = true
    · simp only [hp, hb, ↓reduceIte]
      simp only [Bool.and_eq_true, decide_eq_true_eq] at hb
      have hsp : s.priority ≤ p := by
        rcases BindingPriority.le_total p s.priority with h1 | h2
        · exact absurd h1 hp
        · exact h2
      exact ⟨hsp, hb.2, fun hc => by cases hc⟩
    · simp only [hp, hb, ↓reduceIte]
      exact ⟨hpb, hlb, hshared⟩

theorem setValue_higher_priority_wins (s : EffectiveState) (v : Int) (p : BindingPriority)
    (hp : p ≤ s.priority) :
    (s.setValue v p).value = v ∧ (s.setValue v p).priority = p := by
  unfold EffectiveState.setValue
  by_cases hb : (decide (p ≤ s.basePriority) && decide (BindingPriority.localValue ≤ p)) = true <;>
    simp [hp, hb]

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
  · exact setValue_preserves_wellFormed _ _ _ (init_wellFormed vLocal .localValue)

theorem non_animation_under_animation_updates_base_only (vLocal vAnim vLocal2 : Int) :
    let s0 := (EffectiveState.init vLocal .localValue).setValue vAnim .animation
    let s1 := s0.setValue vLocal2 .localValue
    s1.value = vAnim ∧ s1.priority = .animation ∧
    s1.baseValue = vLocal2 ∧ s1.basePriority = .localValue := by
  refine ⟨rfl, rfl, rfl, rfl⟩

/-! ## Real Bug Proof & Verified Fix (`value_store.rs:1638-1641`) -/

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
theorem finishReevalFixed_restores_any_local_base (s : EffectiveState)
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

theorem removeAnimation_wellFormed (s : EffectiveState)
    (hlb : BindingPriority.localValue ≤ s.basePriority) :
    s.removeAnimation.WellFormed := by
  exact ⟨BindingPriority.le_refl _, hlb, fun _ => ⟨rfl, rfl⟩⟩

/-! ## Inheritance Lookup Precedence & Skip-Pointer Equivalence (`value_store.rs`) -/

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
theorem lookupInheritedFast_eq_spec (chain : List InheritNode) (h : ChainCountValid chain) :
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

theorem getValue_own_dominates (v : Int) (inherits : Bool) (ancestors : List InheritNode) (d : Int) :
    getValue (some v) inherits ancestors d = v := rfl

theorem getValue_inherited_dominates_default (v : Int) (ancestors : List InheritNode) (d : Int)
    (h : lookupInheritedSpec ancestors = some v) :
    getValue none true ancestors d = v := by
  simp [getValue, h]

theorem getValue_non_inheritable_uses_default (ancestors : List InheritNode) (d : Int) :
    getValue none false ancestors d = d := rfl

end FerroLean.Properties
