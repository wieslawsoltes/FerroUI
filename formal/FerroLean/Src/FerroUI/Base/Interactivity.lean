/-!
  # FerroLean.Src.FerroUI.Base.Interactivity
-/

namespace FerroLean.Architecture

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

end FerroLean.Architecture

namespace FerroLean.Data

/-- `EventRoute` tunnel + bubble traversal preserves exact element count (`reverse` is length-preserving). -/
theorem base_event_route_tunnel_bubble_symmetry {α : Type} (chain : List α) :
    chain.reverse.length = chain.length ∧ chain.reverse.reverse = chain :=
  ⟨List.length_reverse chain, List.reverse_reverse chain⟩

end FerroLean.Data
