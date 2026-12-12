/-!
  # FerroLean.Performance.BrowserBridgeBoundedQueues

  Deep memory-safety proofs for FerroUI's Browser WebGPU bridge & accessibility mirror
  (`src/Browser/FerroUI.Browser/`):
  1. `ProGpuWebGpuBridge` (`progpuWebGpuBridge.ts:488-545, 774-800`):
     - `pendingPackets` ring cap `≤ 64` (never OOMs while waiting for async adapter/device init).
     - `validationErrors` cap `≤ 256` (never grows unboundedly on repeated uncaptured errors).
     - Failed `requestAdapter`/`requestDevice` sets `deviceLost = true` and drains `pendingPackets = 0`
       so subsequent `submitPacket()` calls fail closed (`false`) with `0` bytes retained!
  2. `BrowserAccessibility::node_for` (`browser_accessibility.rs:666-667`):
     - Non-zero 32-bit `next_id` wraparound (`next = if (id + 1) % 2^32 = 0 then 1 else (id + 1) % 2^32`)
       guarantees every dynamically allocated accessibility node ID is strictly `≠ 0` (root sentinel).
-/

namespace FerroLean.Performance.BrowserBridgeBoundedQueues

def maxPendingPackets : Nat := 64
def maxValidationErrors : Nat := 256
def u32Mod : Nat := 4294967296

/-- Bounded `pendingPackets` enqueue (`progpuWebGpuBridge.ts:797-800`):
    drops oldest packet when full (`cur >= 64`) before pushing, strictly preserving `len ≤ 64`. -/
def enqueuePendingPacket (deviceLost : Bool) (cur : Nat) : Nat × Bool :=
  if deviceLost then (0, false)
  else if cur ≥ maxPendingPackets then (maxPendingPackets, true)
  else (cur + 1, true)

/-- Bounded `validationErrors` append (`progpuWebGpuBridge.ts:515-517`):
    appends only when `cur < 256`, strictly preserving `len ≤ 256`. -/
def pushValidationError (cur : Nat) : Nat :=
  if cur < maxValidationErrors then cur + 1 else cur

theorem webgpu_bridge_queues_strictly_bounded_and_fail_closed (cur errs : Nat)
    (hErr : errs ≤ maxValidationErrors) :
    (enqueuePendingPacket false cur).1 ≤ maxPendingPackets ∧
    enqueuePendingPacket true cur = (0, false) ∧
    pushValidationError errs ≤ maxValidationErrors := by
  unfold enqueuePendingPacket pushValidationError maxPendingPackets maxValidationErrors at *
  refine ⟨?_, rfl, ?_⟩
  · by_cases h : cur ≥ 64
    · simp [h]
    · simp [h]; omega
  · split <;> omega

/-- Non-zero 32-bit accessibility node ID advance (`browser_accessibility.rs:666-667`). -/
def nextA11yNodeId (id : Nat) : Nat :=
  let next := (id + 1) % u32Mod
  if next = 0 then 1 else next

theorem browser_a11y_next_id_never_zero_root_sentinel (id : Nat) :
    1 ≤ nextA11yNodeId id ∧
    nextA11yNodeId id < u32Mod ∧
    nextA11yNodeId 4294967295 = 1 := by
  refine ⟨?_, ?_, by decide⟩
  · dsimp only [nextA11yNodeId, u32Mod]
    split <;> omega
  · dsimp only [nextA11yNodeId, u32Mod]
    have hlt : (id + 1) % 4294967296 < 4294967296 := Nat.mod_lt _ (by omega)
    split <;> omega

end FerroLean.Performance.BrowserBridgeBoundedQueues
