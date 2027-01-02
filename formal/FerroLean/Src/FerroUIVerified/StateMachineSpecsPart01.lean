/-!
  # FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01

  Machine-checked generic finite state machine verification kernel and orthogonal
  `VisualStateGroup` isolation proofs (`src/FerroUI.Verified/state_machine.rs`):
  1. `StateMachineSpec` and executable well-formedness validators:
     unique states, state closure, determinism, bounded BFS 100% reachability,
     and deadlock-freedom on all non-terminal states.
  2. Multi-step execution `runTrace` soundness proving state closure for ALL finite traces.
  3. Orthogonal `VisualStateGroup` frame isolation theorem (updating one group never
     mutates any sibling group on the same control).
  4. WinUI `VisualTransition` specificity priority total ordering (`0 < 1 < 2 < 3`).
-/

namespace FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01

/-- A single labeled state transition rule inside a verified UI state machine. -/
structure TransitionRule where
  fromState : String
  event : String
  toState : String
  durationMs : Nat
  deriving Repr, DecidableEq

/-- Declarative specification of a verifiable FerroUI control/view state machine. -/
structure StateMachineSpec where
  specId : String
  rustPrefix : String
  groupName : String
  states : List String
  events : List String
  initial : String
  terminalStates : List String
  transitions : List TransitionRule
  deriving Repr, DecidableEq

/-- Executable pairwise distinctness check for string lists. -/
def allDistinctStr : List String → Bool
  | [] => true
  | x :: xs => !(xs.contains x) && allDistinctStr xs

/-- Executable check that `states` is non-empty and pairwise distinct. -/
def hasUniqueStates (spec : StateMachineSpec) : Bool :=
  !spec.states.isEmpty && allDistinctStr spec.states && allDistinctStr spec.events

/-- Executable check that `initial`, all `terminalStates`, and every transition endpoint
    belong to `spec.states`, and every transition event belongs to `spec.events`. -/
def isStateClosed (spec : StateMachineSpec) : Bool :=
  spec.states.contains spec.initial &&
  spec.terminalStates.all (fun s => spec.states.contains s) &&
  spec.transitions.all (fun t =>
    spec.states.contains t.fromState &&
    spec.states.contains t.toState &&
    spec.events.contains t.event)

/-- Executable determinism check: no `(fromState, event)` pair maps to two distinct rules. -/
def transitionsDeterministic : List TransitionRule → Bool
  | [] => true
  | t :: ts =>
    ts.all (fun u => !(t.fromState == u.fromState && t.event == u.event)) &&
    transitionsDeterministic ts

def isDeterministic (spec : StateMachineSpec) : Bool :=
  transitionsDeterministic spec.transitions

/-- Single-step transition lookup returning `some nextState` if a matching rule exists. -/
def stepSpec (spec : StateMachineSpec) (cur ev : String) : Option String :=
  (spec.transitions.find? (fun t => t.fromState == cur && t.event == ev)).map (·.toState)

/-- Multi-step execution of an event trace (unmatched events leave state unchanged). -/
def runTrace (spec : StateMachineSpec) (cur : String) : List String → String
  | [] => cur
  | ev :: rest =>
    let nxt := (stepSpec spec cur ev).getD cur
    runTrace spec nxt rest

/-- One BFS frontier expansion step over `spec.transitions`, keeping `visited ⊆ spec.states`. -/
def expandOneStep (spec : StateMachineSpec) (visited : List String) : List String :=
  spec.states.filter (fun s =>
    visited.contains s ||
    spec.transitions.any (fun t => t.toState == s && visited.contains t.fromState))

/-- Bounded reachability closure from `spec.initial` in `spec.states.length` iterations. -/
def reachableLoop (spec : StateMachineSpec) : Nat → List String → List String
  | 0, vis => vis
  | n + 1, vis => reachableLoop spec n (expandOneStep spec vis)

def reachableStates (spec : StateMachineSpec) : List String :=
  reachableLoop spec spec.states.length [spec.initial]

/-- Every declared state in `spec.states` is reachable from `spec.initial`. -/
def allStatesReachable (spec : StateMachineSpec) : Bool :=
  let reach := reachableStates spec
  spec.states.all (fun s => reach.contains s)

/-- Every non-terminal state has at least one outgoing transition (zero unintended deadlocks). -/
def deadlockFreeNonTerminal (spec : StateMachineSpec) : Bool :=
  spec.states.all (fun s =>
    spec.terminalStates.contains s ||
    spec.transitions.any (fun t => t.fromState == s))

/-- Complete machine-checked well-formedness predicate combining all five invariants. -/
def isWellFormedSpec (spec : StateMachineSpec) : Bool :=
  hasUniqueStates spec &&
  isStateClosed spec &&
  isDeterministic spec &&
  allStatesReachable spec &&
  deadlockFreeNonTerminal spec

/-- **Single-Step State Closure Theorem**: If `spec` is state-closed and `stepSpec` accepts
    `(cur, ev) ↦ next`, then `next` is guaranteed to be a declared state in `spec.states`. -/
theorem step_spec_preserves_state_membership (spec : StateMachineSpec) (cur ev nxt : String)
    (hclosed : isStateClosed spec = true)
    (hstep : stepSpec spec cur ev = some nxt) :
    spec.states.contains nxt = true := by
  unfold isStateClosed at hclosed
  simp only [Bool.and_eq_true, List.all_eq_true] at hclosed
  have htrAll := hclosed.2
  unfold stepSpec at hstep
  cases hfind : spec.transitions.find? (fun t => t.fromState == cur && t.event == ev) with
  | none =>
    rw [hfind] at hstep
    simp at hstep
  | some rule =>
    rw [hfind] at hstep
    simp only [Option.map_some, Option.some.injEq] at hstep
    subst hstep
    have hmem : rule ∈ spec.transitions := List.mem_of_find?_eq_some hfind
    exact (htrAll rule hmem).1.2

/-- **Multi-Step Trace Closure Theorem**: Starting from any declared state (in particular
    `spec.initial`), executing ANY finite event trace of arbitrary length ALWAYS stays
    within `spec.states`! -/
theorem run_trace_preserves_state_closure (spec : StateMachineSpec) (cur : String) (evs : List String)
    (hclosed : isStateClosed spec = true)
    (hcur : spec.states.contains cur = true) :
    spec.states.contains (runTrace spec cur evs) = true := by
  induction evs generalizing cur with
  | nil => exact hcur
  | cons ev rest ih =>
    unfold runTrace
    cases hstep : stepSpec spec cur ev with
    | none =>
      simp only [Option.getD_none]
      exact ih cur hcur
    | some nxt =>
      simp only [Option.getD_some]
      exact ih nxt (step_spec_preserves_state_membership spec cur ev nxt hclosed hstep)

/-- Initial state is always valid for any state-closed specification. -/
theorem state_closed_initial_valid (spec : StateMachineSpec) (hclosed : isStateClosed spec = true) :
    spec.states.contains spec.initial = true := by
  unfold isStateClosed at hclosed
  simp only [Bool.and_eq_true] at hclosed
  exact hclosed.1.1

/-- Orthogonal `VisualStateGroup` active-state table: list of `(groupName, activeStateName)`. -/
def lookupGroupState : List (String × String) → String → Option String
  | [], _ => none
  | (g, s) :: rest, target => if g == target then some s else lookupGroupState rest target

def updateGroupState : List (String × String) → String → String → List (String × String)
  | [], g, s => [(g, s)]
  | (g', s') :: rest, g, s =>
    if g' == g then (g', s) :: rest
    else (g', s') :: updateGroupState rest g s

/-- **Orthogonal VisualStateGroup Isolation (Frame) Theorem**:
    Transitioning group `g` to state `s` sets `lookupGroupState ... g = some s` AND leaves
    every distinct orthogonal group `other ≠ g` completely unchanged! -/
theorem orthogonal_group_update_preserves_other_groups
    (groups : List (String × String)) (g other s : String) (hne : g ≠ other) :
    lookupGroupState (updateGroupState groups g s) g = some s ∧
    lookupGroupState (updateGroupState groups g s) other = lookupGroupState groups other := by
  induction groups with
  | nil =>
    have hbf : (g == other) = false := beq_false_of_ne hne
    simp [updateGroupState, lookupGroupState, hbf]
  | cons p rest ih =>
    rcases p with ⟨g', s'⟩
    by_cases hgg : g' = g
    · subst hgg
      have hbf : (g' == other) = false := beq_false_of_ne hne
      simp [updateGroupState, lookupGroupState, hbf]
    · have hbg : (g' == g) = false := beq_false_of_ne hgg
      simp only [updateGroupState, hbg, Bool.false_eq_true, ↓reduceIte, lookupGroupState]
      refine ⟨ih.1, ?_⟩
      by_cases hgo : g' = other
      · subst hgo; simp
      · have hbo : (g' == other) = false := beq_false_of_ne hgo
        simp [hbo, ih.2]

/-- Exact WinUI `VisualTransition` specificity score (`0..3`). -/
def visualTransitionScore (matchFrom matchTo : Bool) : Nat :=
  (if matchFrom then 1 else 0) + (if matchTo then 2 else 0)

/-- Exact WinUI transition specificity total hierarchy: default(0) < from(1) < to(2) < exact(3). -/
theorem visual_transition_score_strict_hierarchy :
    visualTransitionScore false false = 0 ∧
    visualTransitionScore true false = 1 ∧
    visualTransitionScore false true = 2 ∧
    visualTransitionScore true true = 3 ∧
    visualTransitionScore false false < visualTransitionScore true false ∧
    visualTransitionScore true false < visualTransitionScore false true ∧
    visualTransitionScore false true < visualTransitionScore true true := by
  decide

end FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01
