import FerroLean.Core.Models.Types
import FerroLean.Core.Models.ValueStore
import FerroLean.Src.FerroUIBase.DataPart02

/-!
  # FerroLean.Src.FerroUIBase.PropertyStorePart01
-/

namespace FerroLean.Src.FerroUIBase.PropertyStorePart01
open FerroLean.Core.Models.Types
open FerroLean.Core.Models.ValueStore
open FerroLean.Src.FerroUIBase.DataPart02

/-- Exact mirror of `FramePriority::to_binding_priority` (maps `0..2 -> Animation`,
    `3..5 -> StyleTrigger`, `6..8 -> Template`, `9..11 -> Style`). -/
def framePriorityDecodePriority (fp : Int) : BindingPriority :=
  if fp < 3 then .animation
  else if fp < 6 then .styleTrigger
  else if fp < 9 then .template
  else .style

def framePriorityDecodeType (fp : Int) : FrameType :=
  match (fp % 3) with
  | 0 => .style
  | 1 => .templatedParentTheme
  | _ => .theme

/-- On the valid frame domain `{Animation, StyleTrigger, Template, Style}`, `framePriorityEncode`
    maps strictly into `[0, 11]`. -/
theorem frame_priority_valid_range (p : BindingPriority) (t : FrameType)
    (hp : p.isFrameAllowed = true) :
    0 ≤ framePriorityEncode p t ∧ framePriorityEncode p t ≤ 11 := by
  cases p <;> cases t <;> simp [BindingPriority.isFrameAllowed] at hp <;> decide

/-- Exact round-trip bijection on the valid frame domain (`priority` and `FrameType`). -/
theorem frame_priority_roundtrip (p : BindingPriority) (t : FrameType)
    (hp : p.isFrameAllowed = true) :
    framePriorityDecodePriority (framePriorityEncode p t) = p ∧
    framePriorityDecodeType (framePriorityEncode p t) = t := by
  cases p <;> cases t <;> simp [BindingPriority.isFrameAllowed] at hp <;> decide

/-- `framePriorityEncode` is strictly monotone in `(priority, frameType)` lexicographically
    on the valid frame domain. -/
theorem frame_priority_lex_order (p1 p2 : BindingPriority) (t1 t2 : FrameType)
    (h1 : p1.isFrameAllowed = true) (h2 : p2.isFrameAllowed = true) :
    framePriorityEncode p1 t1 < framePriorityEncode p2 t2 ↔
      (p1 < p2 ∨ (p1 = p2 ∧ t1.toNat < t2.toNat)) := by
  cases p1 <;> cases p2 <;> cases t1 <;> cases t2 <;>
    simp [BindingPriority.isFrameAllowed] at h1 h2 <;> decide

/-- Counterexample documenting why `Inherited` is outside the valid frame domain:
    `framePriorityDecodePriority (framePriorityEncode .inherited .style)` collapses to `.style`. -/
theorem frame_priority_inherited_collapses_to_style :
    framePriorityEncode .inherited .style = 12 ∧
    framePriorityDecodePriority (framePriorityEncode .inherited .style) = .style := by
  decide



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

theorem init_well_formed (v : Int) (p : BindingPriority) :
    (EffectiveState.init v p).WellFormed := by
  unfold EffectiveState.init EffectiveState.WellFormed
  cases p <;> simp <;> decide

theorem set_value_preserves_well_formed (s : EffectiveState) (v : Int) (p : BindingPriority)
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
        rcases Nat.le_total p.rank s.priority.rank with h1 | h2
        · exact absurd h1 hp
        · exact h2
      exact ⟨hsp, hb.2, fun hc => by cases hc⟩
    · simp only [hp, hb, ↓reduceIte]
      exact ⟨hpb, hlb, hshared⟩

theorem set_value_higher_priority_wins (s : EffectiveState) (v : Int) (p : BindingPriority)
    (hp : p ≤ s.priority) :
    (s.setValue v p).value = v ∧ (s.setValue v p).priority = p := by
  unfold EffectiveState.setValue
  by_cases hb : (decide (p ≤ s.basePriority) && decide (BindingPriority.localValue ≤ p)) = true <;>
    simp [hp, hb]

end FerroLean.Src.FerroUIBase.PropertyStorePart01
