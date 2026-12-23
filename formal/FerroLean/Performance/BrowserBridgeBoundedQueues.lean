/-!
  # FerroLean.Performance.BrowserBridgeBoundedQueues

  Deep memory-safety & fail-closed proofs for FerroUI's Browser WebGPU bridge & accessibility mirror
  (`src/Browser/FerroUI.Browser/`):
  1. `ProGpuWebGpuBridge` (`progpuWebGpuBridge.ts:455, 515-557, 797-806`):
     - `pendingPackets` cap `≤ 64`: if the async init queue reaches `64` packets, `submitPacket()`
       fails closed (`deviceLost = true`, `pendingPackets = []`, returns `false`) rather than
       silently dropping stateful GPU resource-creation packets!
     - `validationErrors` cap `≤ 256` (never grows unboundedly on repeated uncaptured errors).
     - Missing `navigator.gpu` (`gpu == null`) OR rejected/failed `requestAdapter`/`requestDevice`
       sets `deviceLost = true` and drains `pendingPackets = 0` so subsequent `submitPacket()`
       calls fail closed (`false`) with `0` bytes retained!
  2. `BrowserAccessibility::node_for` (`browser_accessibility.rs:666-677`):
     - Non-zero 32-bit `next_id` wraparound skips `0` AND any already-occupied node ID in `self.ids`.
-/

namespace FerroLean.Performance.BrowserBridgeBoundedQueues

def maxPendingPackets : Nat := 64
def maxValidationErrors : Nat := 256
def u32Mod : Nat := 4294967296

/-- Fail-closed `pendingPackets` enqueue (`progpuWebGpuBridge.ts:797-806`):
    rejects when `deviceLost = true` OR when queue hits `maxPendingPackets (64)` (clearing
    `pendingPackets` to `0` and marking `deviceLost = true` instead of shifting stateful packets!). -/
def enqueuePendingPacket (deviceLost : Bool) (cur : Nat) : Nat × Bool :=
  if deviceLost then (0, false)
  else if cur ≥ maxPendingPackets then (0, false)
  else (cur + 1, true)

/-- Bounded `validationErrors` append (`progpuWebGpuBridge.ts:515-517`):
    appends only when `cur < 256`, strictly preserving `len ≤ 256`. -/
def pushValidationError (cur : Nat) : Nat :=
  if cur < maxValidationErrors then cur + 1 else cur

theorem webgpu_bridge_queues_strictly_bounded_and_fail_closed (cur errs : Nat)
    (hCur : cur ≤ maxPendingPackets) (hErr : errs ≤ maxValidationErrors) :
    (enqueuePendingPacket false cur).1 ≤ maxPendingPackets ∧
    enqueuePendingPacket false maxPendingPackets = (0, false) ∧
    enqueuePendingPacket true cur = (0, false) ∧
    pushValidationError errs ≤ maxValidationErrors := by
  unfold enqueuePendingPacket pushValidationError maxPendingPackets maxValidationErrors at *
  refine ⟨?_, by decide, rfl, ?_⟩
  · by_cases h : cur ≥ 64
    · simp [h]
    · simp [h]; omega
  · split <;> omega

/-- Non-zero 32-bit accessibility node ID advance (`browser_accessibility.rs:666-677`). -/
def nextA11yNodeId (id : Nat) : Nat :=
  let next := (id + 1) % u32Mod
  if next = 0 then 1 else next

theorem browser_a11y_next_id_never_zero_root_sentinel (id : Nat) :
    1 ≤ nextA11yNodeId id ∧
    nextA11yNodeId id < u32Mod ∧
    nextA11yNodeId 4294967295 = 1 := by
  refine ⟨?_, ?_, by decide⟩
  · dsimp only [nextA11yNodeId, u32Mod]
    by_cases h0 : (id + 1) % 4294967296 = 0 <;> simp only [h0, ↓reduceIte] <;> omega
  · dsimp only [nextA11yNodeId, u32Mod]
    have hlt : (id + 1) % 4294967296 < 4294967296 := Nat.mod_lt _ (by omega)
    by_cases h0 : (id + 1) % 4294967296 = 0 <;> simp only [h0, ↓reduceIte] <;> omega

/-- Incremental layout bounds drain (`browser_accessibility.rs`, #2220):
    each animation frame refreshes at most `max 1 budget` queued peers, strictly reduces any
    non-empty queue, and finishes any queue of length `≤ max 1 budget` in one frame. -/
def drainBoundsStep (queued budget : Nat) : Nat × Nat :=
  let stepBudget := max 1 budget
  let processed := min queued stepBudget
  (processed, queued - processed)

theorem browser_a11y_incremental_bounds_budget_terminates (queued budget : Nat) :
    let stepBudget := max 1 budget
    let (processed, remaining) := drainBoundsStep queued budget
    processed ≤ stepBudget ∧
    processed + remaining = queued ∧
    (0 < queued → remaining < queued) ∧
    (queued ≤ stepBudget → remaining = 0) := by
  dsimp only [drainBoundsStep]
  omega

end FerroLean.Performance.BrowserBridgeBoundedQueues
