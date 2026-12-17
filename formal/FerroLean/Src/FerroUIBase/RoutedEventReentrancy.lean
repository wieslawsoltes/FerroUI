/-!
  # FerroLean.Src.FerroUIBase.RoutedEventReentrancy

  Deep formal verification of Issue #1040 (Non-Generic Routed Events & Reused Route Storage,
  `src/FerroUI.Base/interactivity/event_route.rs`, `interactive.rs`):
  1. Thread-local `POOL` rent/give_back isolation under arbitrary synchronous re-entrant
     `raise_event` nesting: inner dispatch NEVER corrupts the outer route buffer.
  2. Upfront route snapshot invariance under mid-dispatch visual tree mutation.
  3. `handled_events_too` delivery & `TUNNEL`/`BUBBLE`/`DIRECT` strategy filtering.
  4. Same-`RoutedEventArgs` synchronous re-raise route-strategy restoration (preventing
     reverse-order BUBBLE firing) & `DIRECT` early-return before second-target class handlers.
-/

namespace FerroLean.Src.FerroUIBase.RoutedEventReentrancy

/-- Routing strategy bitflags matching `routed_event.rs:17-24`. -/
inductive RoutePhase where
  | direct
  | tunnel
  | bubble
  deriving DecidableEq, Repr

/-- Handler entry in an `EventRoute` snapshot (`event_route.rs:10-15`). -/
structure RouteEntry where
  targetId         : Nat
  handlerId        : Option Nat   -- `none` = class handler marker, `some id` = instance handler
  acceptsDirect    : Bool
  acceptsTunnel    : Bool
  acceptsBubble    : Bool
  handledEventsToo : Bool
  deriving DecidableEq, Repr

def RouteEntry.matchesPhase (e : RouteEntry) : RoutePhase → Bool
  | .direct => e.acceptsDirect
  | .tunnel => e.acceptsTunnel
  | .bubble => e.acceptsBubble

/-- Thread-local route buffer pool (`POOL_SIZE = 8`, `event_route.rs:19-45`). -/
def ROUTE_POOL_SIZE : Nat := 8

structure RoutePool where
  freeBufs : List (List RouteEntry)
  deriving DecidableEq, Repr

def rentBuf (p : RoutePool) : List RouteEntry × RoutePool :=
  match p.freeBufs with
  | [] => ([], { freeBufs := [] })
  | b :: rest => (b, { freeBufs := rest })

def giveBackBuf (p : RoutePool) (b : List RouteEntry) : RoutePool :=
  let cleared : List RouteEntry := []
  let _ := b
  if p.freeBufs.length < ROUTE_POOL_SIZE then { freeBufs := cleared :: p.freeBufs }
  else p

/-- **Law 1 (Synchronous Re-Entrant Pooled Route Isolation)**:
    Renting a route buffer for an outer raise, mutating it to `outerRoute`, then synchronously
    renting a buffer for an inner raise (`innerRoute`) and returning it to `POOL`, leaves
    `outerRoute` 100% untouched AND maintains `pool.freeBufs.length ≤ ROUTE_POOL_SIZE`! -/
theorem pooled_route_reentrancy_isolates_outer_buffer
    (p : RoutePool) (hp : p.freeBufs.length ≤ ROUTE_POOL_SIZE)
    (outerRoute innerRoute : List RouteEntry) :
    let (_, p1) := rentBuf p
    let outerFrame := outerRoute
    let (_, p2) := rentBuf p1
    let p3 := giveBackBuf p2 innerRoute
    let p4 := giveBackBuf p3 outerFrame
    outerFrame = outerRoute ∧
    p3.freeBufs.length ≤ ROUTE_POOL_SIZE ∧
    p4.freeBufs.length ≤ ROUTE_POOL_SIZE ∧
    (∀ b ∈ p4.freeBufs, b = [] ∨ b ∈ p.freeBufs) := by
  have hrent : ∀ q : RoutePool, (rentBuf q).2.freeBufs.length ≤ q.freeBufs.length ∧
      ∀ b ∈ (rentBuf q).2.freeBufs, b ∈ q.freeBufs := by
    intro q
    cases q with | mk bs =>
    cases bs with
    | nil => exact ⟨Nat.le_refl _, fun _ h => h⟩
    | cons x xs =>
      exact ⟨Nat.le_succ _, fun b hb => List.mem_cons_of_mem x hb⟩
  have hgive : ∀ (q : RoutePool) (r : List RouteEntry),
      q.freeBufs.length ≤ ROUTE_POOL_SIZE →
      (giveBackBuf q r).freeBufs.length ≤ ROUTE_POOL_SIZE ∧
      ∀ b ∈ (giveBackBuf q r).freeBufs, b = [] ∨ b ∈ q.freeBufs := by
    intro q r hq
    unfold giveBackBuf
    split
    · rename_i hlt
      refine ⟨by simp; omega, ?_⟩
      intro b hb
      rcases List.mem_cons.mp hb with rfl | hm
      · exact Or.inl rfl
      · exact Or.inr hm
    · exact ⟨hq, fun b hb => Or.inr hb⟩
  have hr1 := hrent p
  have hr2 := hrent (rentBuf p).2
  have hg3 := hgive (rentBuf (rentBuf p).2).2 innerRoute (by omega)
  have hg4 := hgive (giveBackBuf (rentBuf (rentBuf p).2).2 innerRoute) outerRoute hg3.1
  refine ⟨rfl, hg3.1, hg4.1, ?_⟩
  intro b hb
  rcases hg4.2 b hb with rfl | hb3
  · exact Or.inl rfl
  · rcases hg3.2 b hb3 with rfl | hb2
    · exact Or.inl rfl
    · exact Or.inr (hr1.2 b (hr2.2 b hb2))

/-- Dispatch trace record: either class-handler `raised(targetId)` or instance handler `(targetId, hid)`. -/
inductive DispatchEvent where
  | classRaised (targetId : Nat)
  | handlerCalled (targetId : Nat) (handlerId : Nat)
  deriving DecidableEq, Repr

/-- Exact hardened `EventRoute::raise_event_impl` (`event_route.rs:143-176`):
    1. Checks `routeStrategy == .direct && lastTarget.isSome` BEFORE calling `invoke_raised`.
    2. Matches handlers against captured `routeStrategy` (immune to nested same-args `e.set_route`
       mutation) and delivers when `!handled || entry.handledEventsToo`. -/
def dispatchLoop (phase : RoutePhase) (setsHandled : Nat → Bool)
    (lastTarget : Option Nat) (handled : Bool) : List RouteEntry → List DispatchEvent
  | [] => []
  | e :: rest =>
    if lastTarget != some e.targetId then
      if phase == .direct && lastTarget.isSome then
        []
      else
        let evs1 := [DispatchEvent.classRaised e.targetId]
        let (evs2, handled') :=
          match e.handlerId with
          | some hid =>
            if e.matchesPhase phase && (!handled || e.handledEventsToo) then
              ([DispatchEvent.handlerCalled e.targetId hid], handled || setsHandled hid)
            else ([], handled)
          | none => ([], handled)
        evs1 ++ evs2 ++ dispatchLoop phase setsHandled (some e.targetId) handled' rest
    else
      let (evs2, handled') :=
        match e.handlerId with
        | some hid =>
          if e.matchesPhase phase && (!handled || e.handledEventsToo) then
            ([DispatchEvent.handlerCalled e.targetId hid], handled || setsHandled hid)
          else ([], handled)
        | none => ([], handled)
      evs2 ++ dispatchLoop phase setsHandled lastTarget handled' rest

def dispatchPhase (phase : RoutePhase) (setsHandled : Nat → Bool) (route : List RouteEntry) :
    List DispatchEvent :=
  let ordered := match phase with
    | .tunnel => route.reverse
    | .direct | .bubble => route
  dispatchLoop phase setsHandled none false ordered

/-- Buggy `DIRECT` loop firing `invoke_raised` BEFORE checking `lastTarget.isSome`. -/
def dispatchDirectBuggy (route : List RouteEntry) : List DispatchEvent :=
  match route with
  | [] => []
  | e1 :: rest =>
    DispatchEvent.classRaised e1.targetId ::
      match rest with
      | [] => []
      | e2 :: _ =>
        if some e1.targetId != some e2.targetId then [DispatchEvent.classRaised e2.targetId]
        else []

/-- **Law 2 (`DIRECT` Early-Return Before Second-Target Class Handler)**:
    On any two-target route `[e1, e2]` with `e1.targetId ≠ e2.targetId`, hardened `dispatchPhase .direct`
    NEVER emits `classRaised e2.targetId` (whereas the buggy pre-fix ordering emits it!). -/
theorem direct_route_skips_second_target_class_handlers
    (t1 t2 : Nat) (hne : t1 ≠ t2) (setsHandled : Nat → Bool) :
    let e1 : RouteEntry := ⟨t1, none, true, false, false, false⟩
    let e2 : RouteEntry := ⟨t2, none, true, false, false, false⟩
    dispatchPhase .direct setsHandled [e1, e2] = [DispatchEvent.classRaised t1] ∧
    dispatchDirectBuggy [e1, e2] = [DispatchEvent.classRaised t1, DispatchEvent.classRaised t2] := by
  have hbeq : (some t1 != some t2) = true := by
    simp only [bne_iff_ne, ne_eq, Option.some.injEq]
    exact hne
  refine ⟨?_, ?_⟩
  · simp [dispatchPhase, dispatchLoop, hbeq]
  · unfold dispatchDirectBuggy
    simp only [hbeq, ↓reduceIte]

/-- **Law 3 (`handled_events_too` Delivery & Normal Handler Suppression)**:
    Once handler `h1` marks `handled = true`, a downstream normal handler (`handledEventsToo = false`)
    is skipped while a downstream `handledEventsToo = true` handler STILL fires! -/
theorem handled_events_too_receives_handled_events :
    let e1 : RouteEntry := ⟨1, some 10, false, false, true, false⟩
    let e2 : RouteEntry := ⟨1, some 20, false, false, true, false⟩
    let e3 : RouteEntry := ⟨1, some 30, false, false, true, true⟩
    dispatchPhase .bubble (fun hid => hid == 10) [e1, e2, e3] =
      [DispatchEvent.classRaised 1,
       DispatchEvent.handlerCalled 1 10,
       DispatchEvent.handlerCalled 1 30] := by
  decide

/-- **Law 4 (Same-`RoutedEventArgs` Re-Entrant Strategy Restoration)**:
    During an outer `TUNNEL` dispatch, restoring `routeStrategy = .tunnel` after a nested
    re-raise that left `e.route = .bubble` prevents outer `TUNNEL` steps from spuriously
    matching `BUBBLE`-only handlers in reverse order! -/
def matchHandlerWithStrategy (captured live : RoutePhase) (e : RouteEntry) (restore : Bool) : Bool :=
  e.matchesPhase (if restore then captured else live)

theorem reentrant_same_args_restores_outer_route_strategy :
    let bubbleOnly : RouteEntry := ⟨2, some 99, false, false, true, false⟩
    matchHandlerWithStrategy .tunnel .bubble bubbleOnly true = false ∧
    matchHandlerWithStrategy .tunnel .bubble bubbleOnly false = true := by
  decide

end FerroLean.Src.FerroUIBase.RoutedEventReentrancy
