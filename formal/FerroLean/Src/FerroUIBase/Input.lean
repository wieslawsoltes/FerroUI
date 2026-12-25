import FerroLean.Core.Models.LayoutShapingAndBackends

/-!
  # FerroLean.Src.FerroUIBase.Input
-/

namespace FerroLean.Src.FerroUIBase.Input
open FerroLean.Core.Models.LayoutShapingAndBackends

/-- Exact mirror of `FocusManager::can_focus(e)` (`focus_manager.rs`):
    `focusable && is_effectively_enabled && is_visible`. -/
def canFocus (focusable effEnabled visible : Bool) : Bool :=
  focusable && effEnabled && visible

theorem can_focus_requires_all_three (f e v : Bool) :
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
theorem lca_from_paths_symm (p1 p2 : List Nat) :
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
theorem lca_from_paths_self (a : Nat) (as : List Nat) :
    lcaFromPaths (a :: as) (a :: as) = some ((a :: as).getLast (List.cons_ne_nil a as)) := by
  induction as generalizing a with
  | nil => simp [lcaFromPaths]
  | cons b bs ih =>
    unfold lcaFromPaths
    simp only [beq_self_eq_true, ↓reduceIte]
    rw [ih b]
    rfl



structure PointerState where
  disposed : Bool
  captured : Option Nat
  deriving Repr, DecidableEq

def PointerState.WellFormed (s : PointerState) : Prop :=
  s.disposed = true → s.captured = none

def pointerCapture (s : PointerState) (target : Option Nat) (changingHandled : Bool) : PointerState :=
  if s.disposed then s
  else if changingHandled then s
  else { s with captured := target }

def pointerDispose (_s : PointerState) : PointerState :=
  { disposed := true, captured := none }

theorem pointer_capture_preserves_wf (s : PointerState) (target : Option Nat) (handled : Bool)
    (hwf : s.WellFormed) : (pointerCapture s target handled).WellFormed := by
  unfold PointerState.WellFormed pointerCapture at *
  split
  · exact hwf
  · split
    · exact hwf
    · intro hdis; contradiction

theorem pointer_capture_disposed_immutable (s : PointerState) (target : Option Nat) (handled : Bool)
    (hd : s.disposed = true) (hwf : s.WellFormed) :
    (pointerCapture s target handled).captured = none := by
  simp [pointerCapture, hd, hwf hd]

theorem pointer_capture_handled_preserves_state (s : PointerState) (target : Option Nat) :
    pointerCapture s target true = s := by
  unfold pointerCapture; split <;> simp

theorem pointer_dispose_wf (s : PointerState) : (pointerDispose s).WellFormed := by
  cases s; simp [pointerDispose, PointerState.WellFormed]

inductive KeyboardNavigationMode
  | continueMode | cycle | contained | once | noneMode | localMode
  deriving Repr, DecidableEq

def KeyboardNavigationMode.toNat : KeyboardNavigationMode → Nat
  | .continueMode => 0
  | .cycle        => 1
  | .contained    => 2
  | .once         => 3
  | .noneMode     => 4
  | .localMode    => 5

theorem keyboard_nav_mode_to_nat_injective (a b : KeyboardNavigationMode)
    (h : a.toNat = b.toNat) : a = b := by
  cases a <;> cases b <;> simp [KeyboardNavigationMode.toNat] at h <;> rfl

/-- **The focus of a scope and a Tab key (`tab_navigation.rs`, `TreeWalk::child`)**:
    The original asks for the element that had the focus of a scope only where `isScopeFlag = true`, and goes there only
    where `!(isScopeFlag || isRoot) = true`. For all booleans `p && !(p || q)` is `false`: that way is never taken, so
    FerroUI has none, and the key goes to the children of the scope in their order. -/
theorem tab_navigation_focused_element_dead_branch (isScopeFlag isRoot : Bool) :
    (isScopeFlag && !(isScopeFlag || isRoot)) = false := by
  cases isScopeFlag <;> cases isRoot <;> rfl

/-- Scroll inertia frame dispatch (`input/gesture_recognizers/scroll_gesture_recognizer.rs`):
    when a coarsened timer fires with zero elapsed time (`frame.is_zero()`),
    inertia reschedules another animation frame rather than producing a
    zero-delta unhandled event that would terminate the fling early (#2197). -/
inductive ScrollInertiaAction
  | reschedule
  | step
  | complete
  deriving Repr, DecidableEq

def scrollInertiaTickAction (elapsedNs remainingNs : Nat) : ScrollInertiaAction :=
  if elapsedNs == 0 then .reschedule
  else if remainingNs == 0 then .complete
  else .step

theorem scroll_inertia_zero_elapsed_frame_keeps_fling_alive (remainingNs : Nat) :
    scrollInertiaTickAction 0 remainingNs = .reschedule ∧
    scrollInertiaTickAction 0 remainingNs ≠ .complete := by
  simp [scrollInertiaTickAction]

end FerroLean.Src.FerroUIBase.Input
