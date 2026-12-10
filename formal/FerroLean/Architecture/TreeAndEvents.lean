import FerroLean.Core.Types

/-!
  # FerroLean.Architecture.TreeAndEvents

  Formal verification of FerroUI's Core Tree, Routed Event & Input Architecture:
  - `src/FerroUI.Base/visual.rs` & `styled_element.rs` (single-parent & guarded acyclicity,
    constructive 2-node cycle witness when ancestor check is omitted, `is_effectively_visible`
    inductive invariant)
  - `src/FerroUI.Base/interactivity/routed_event.rs` & `event_route.rs`
    (`RoutingStrategies` bitflags, `Direct` / `Tunnel` / `Bubble` traversal order, `handled` vs
    `handled_events_too` suppression laws)
  - `src/FerroUI.Base/input/focus_manager.rs` & `pointer.rs` (`can_focus` eligibility, LCA capture)
-/

namespace FerroLean.Architecture

/-! ## 1. Visual/Logical Tree Acyclicity & Effective Visibility (`visual.rs`, `styled_element.rs`) -/

/-- Parent map for a finite tree of node IDs (`parentOf u = some p` means `p` is parent of `u`). -/
abbrev ParentMap := Nat → Option Nat

/-- Bounded ancestor reachability in `fuel` steps (`isAncestor parentOf fuel a b` means
    `a` is equal to `b` or an ancestor of `b` within `fuel` hops). -/
def isAncestor (parentOf : ParentMap) : Nat → Nat → Nat → Bool
  | 0, a, b => a == b
  | fuel + 1, a, b =>
    if a == b then true
    else match parentOf b with
      | some p => isAncestor parentOf fuel a p
      | none   => false

/-- Setting `parentOf child := some parent` without an ancestor check (`visual.rs` current gap). -/
def setParentUnguarded (parentOf : ParentMap) (child parent : Nat) : ParentMap :=
  fun n => if n == child then some parent else parentOf n

/-- Guarded attach: requires `parentOf child = none` AND `¬ isAncestor parentOf fuel child parent`. -/
def attachGuarded (parentOf : ParentMap) (fuel child parent : Nat) : Option ParentMap :=
  if (parentOf child).isSome then none
  else if isAncestor parentOf fuel child parent then none
  else some (setParentUnguarded parentOf child parent)

/-- **Gap Witness (2-Node Cycle)**: Checking ONLY `parentOf child = none` allows attaching
    an unparented root `0` under its own child `1` (where `parentOf 1 = some 0`), creating
    the cycle `0 -> 1 -> 0`! -/
theorem unguarded_attach_allows_two_node_cycle :
    let p0 : ParentMap := fun n => if n == 1 then some 0 else none
    let p1 := setParentUnguarded p0 0 1
    p0 0 = none ∧ p1 0 = some 1 ∧ p1 1 = some 0 := by
  simp [setParentUnguarded]

/-- Guarded attach REJECTS the exact 2-node cycle witness! -/
theorem guarded_attach_rejects_two_node_cycle :
    let p0 : ParentMap := fun n => if n == 1 then some 0 else none
    attachGuarded p0 4 0 1 = none := by
  simp [attachGuarded, isAncestor]

/-- Guarded attach ALWAYS rejects self-parenting (`child = parent`). -/
theorem guarded_attach_rejects_self_parent (parentOf : ParentMap) (fuel u : Nat) :
    attachGuarded parentOf fuel u u = none := by
  unfold attachGuarded
  cases h : parentOf u with
  | some _ => simp
  | none =>
    cases fuel <;> simp [isAncestor]

/-- **Inductive Effective Visibility (`visual.rs:2880`)**:
    For any path `[root, ..., node]` with local `isVisible` flags,
    `effVis` equals the conjunction of all `isVisible` flags along the path (`List.all id`). -/
def computeEffVis : Bool → List Bool → Bool
  | parentEff, [] => parentEff
  | parentEff, v :: rest => computeEffVis (parentEff && v) rest

theorem computeEffVis_eq_and_all (parentEff : Bool) (path : List Bool) :
    computeEffVis parentEff path = (parentEff && path.all id) := by
  induction path generalizing parentEff with
  | nil => simp [computeEffVis]
  | cons v rest ih =>
    simp only [computeEffVis, List.all, id_eq]
    rw [ih (parentEff && v), Bool.and_assoc]

/-- Any hidden ancestor (`false ∈ path`) forces `computeEffVis = false`. -/
theorem hidden_ancestor_hides_descendant (parentEff : Bool) (path : List Bool)
    (h : false ∈ path) :
    computeEffVis parentEff path = false := by
  rw [computeEffVis_eq_and_all]
  have hall : path.all id = false := by
    induction path with
    | nil => simp at h
    | cons v rest ih =>
      rcases List.mem_cons.mp h with rfl | hmem
      · simp [List.all]
      · simp [List.all, ih hmem]
  simp [hall]

/-! ## 2. `EventRoute` & `RoutingStrategies` (`interactivity/routed_event.rs`, `event_route.rs`) -/

def RS_DIRECT : Nat := 0x01
def RS_TUNNEL : Nat := 0x02
def RS_BUBBLE : Nat := 0x04

def hasStrategy (flags bit : Nat) : Bool := (flags &&& bit) != 0

theorem routingStrategies_disjoint :
    (RS_DIRECT &&& RS_TUNNEL) = 0 ∧
    (RS_DIRECT &&& RS_BUBBLE) = 0 ∧
    (RS_TUNNEL &&& RS_BUBBLE) = 0 := by
  decide

structure Handler where
  targetId          : Nat
  handledEventsToo  : Bool
  setsHandled       : Bool
  deriving Repr, DecidableEq

/-- Execute a list of handlers in route order, recording `(invokedTargetIds, finalHandled)`. -/
def runHandlers : Bool → List Handler → List Nat × Bool
  | handled, [] => ([], handled)
  | handled, h :: rest =>
    if !handled || h.handledEventsToo then
      let handled' := handled || h.setsHandled
      let (invoked, finalH) := runHandlers handled' rest
      (h.targetId :: invoked, finalH)
    else
      runHandlers handled rest

/-- Exact mirror of `EventRoute::raise_event_impl` (`event_route.rs:140`):
    - `strategies == RS_DIRECT`: runs source-only handlers
    - Otherwise: if `TUNNEL`, runs `route.reverse`; then if `BUBBLE`, runs `route`. -/
def raiseRoutedEvent (strategies : Nat) (routeBottomUp : List Handler) : List Nat × Bool :=
  if strategies == RS_DIRECT then
    match routeBottomUp with
    | [] => ([], false)
    | src :: _ => runHandlers false [src]
  else
    let (inv1, h1) :=
      if hasStrategy strategies RS_TUNNEL then runHandlers false routeBottomUp.reverse
      else ([], false)
    let (inv2, h2) :=
      if hasStrategy strategies RS_BUBBLE then runHandlers h1 routeBottomUp
      else ([], h1)
    (inv1 ++ inv2, h2)

/-- Once `handled = true`, it remains `true` monotonically through all remaining handlers. -/
theorem runHandlers_handled_monotone (hs : List Handler) :
    (runHandlers true hs).2 = true := by
  induction hs with
  | nil => rfl
  | cons h rest ih =>
    unfold runHandlers
    cases h.handledEventsToo <;> simp [ih]

/-- When `handled = true`, a handler with `handledEventsToo = false` is NEVER invoked. -/
theorem runHandlers_skips_normal_when_handled (h : Handler) (rest : List Handler)
    (hnot : h.handledEventsToo = false) :
    runHandlers true (h :: rest) = runHandlers true rest := by
  simp [runHandlers, hnot]

/-- When `handled = true`, a handler with `handledEventsToo = true` IS STILL invoked. -/
theorem runHandlers_invokes_handledEventsToo (h : Handler) (rest : List Handler)
    (hyes : h.handledEventsToo = true) :
    (runHandlers true (h :: rest)).1 = h.targetId :: (runHandlers true rest).1 := by
  simp [runHandlers, hyes]

/-- `DIRECT` strategy invokes at most the single source element (length ≤ 1). -/
theorem raiseRoutedEvent_direct_source_only (route : List Handler) :
    (raiseRoutedEvent RS_DIRECT route).1.length ≤ 1 := by
  cases route with
  | nil => simp [raiseRoutedEvent, RS_DIRECT]
  | cons src rest =>
    simp [raiseRoutedEvent, RS_DIRECT, runHandlers]

/-! ## 3. `FocusManager` Eligibility & `Pointer` Capture LCA (`input/focus_manager.rs`, `pointer.rs`) -/

/-- Exact mirror of `FocusManager::can_focus(e)` (`focus_manager.rs`):
    `focusable && is_effectively_enabled && is_visible`. -/
def canFocus (focusable effEnabled visible : Bool) : Bool :=
  focusable && effEnabled && visible

theorem canFocus_requires_all_three (f e v : Bool) :
    canFocus f e v = true ↔ (f = true ∧ e = true ∧ v = true) := by
  cases f <;> cases e <;> cases v <;> decide

/-- Lowest common ancestor from two root-to-node ancestor paths:
    returns the last node in the longest common prefix. -/
def lcaFromPaths : List Nat → List Nat → Option Nat
  | a :: as, b :: bs =>
    if a == b then
      match lcaFromPaths as bs with
      | some deeper => some deeper
      | none        => some a
    else none
  | _, _ => none

/-- LCA is symmetric: `lca(pathA, pathB) = lca(pathB, pathA)`. -/
theorem lcaFromPaths_symm (p1 p2 : List Nat) :
    lcaFromPaths p1 p2 = lcaFromPaths p2 p1 := by
  induction p1 generalizing p2 with
  | nil => cases p2 <;> rfl
  | cons a as ih =>
    cases p2 with
    | nil => rfl
    | cons b bs =>
      simp only [lcaFromPaths]
      by_cases h : a = b
      · subst h
        simp [ih bs]
      · have h1 : (a == b) = false := beq_false_of_ne h
        have h2 : (b == a) = false := beq_false_of_ne (Ne.symm h)
        simp [h1, h2]

/-- LCA of a non-empty path with itself is its own leaf node. -/
theorem lcaFromPaths_self (a : Nat) (as : List Nat) :
    lcaFromPaths (a :: as) (a :: as) = some ((a :: as).getLast (List.cons_ne_nil a as)) := by
  induction as generalizing a with
  | nil => simp [lcaFromPaths]
  | cons b bs ih =>
    unfold lcaFromPaths
    simp only [beq_self_eq_true, ↓reduceIte]
    rw [ih b]
    rfl

end FerroLean.Architecture
