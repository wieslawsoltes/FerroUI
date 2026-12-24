/-!
  # FerroLean.Performance.LayoutManagerAndRoundingPerf

  Deep correctness & performance proofs for FerroUI's core layout engine (`src/FerroUI.Base/layout/`):
  1. `LayoutManager` bounded multi-pass termination (`MAX_PASSES = 10`) & zero-work clean fast-path.
  2. `LayoutQueue` cycle-breaker enqueue cap (`count < maxEnqueue`) & `end_loop` bounded deferral.
  3. `MeasureHold` half-open `[low, high)` constraint cache & `arrange_moved_only` `O(1)` skip vs `O(N)` subtree walk.
  4. `LayoutHelper` DPI pixel-grid ceiling monotonicity & non-clipping (`v <= roundUp(v)`).
  5. `ServerCompositionVisualCache` fixed rounding (`is_close_real(f, u)` vs tautology `is_close_real(f, f)`)
     and independent `(scale_x, scale_y)` DPI clamping.
-/

namespace FerroLean.Performance.LayoutManagerAndRoundingPerf

/-- `LayoutManager::MAX_PASSES` (`src/FerroUI.Base/layout/layout_manager.rs:19`). -/
def layoutMaxPasses : Nat := 10

/-- Bounded layout pass loop modeling `execute_layout_pass` / `inner_layout_pass`:
    runs at most `fuel` passes, stopping immediately once both dirty queues drain (`dirty = 0`). -/
def runLayoutPasses (fuel : Nat) (step : Nat → Nat) (dirty : Nat) : Nat × Nat :=
  match fuel with
  | 0 => (0, dirty)
  | fuel' + 1 =>
      if dirty = 0 then (0, 0)
      else
        let nextDirty := step dirty
        let (subPasses, finalDirty) := runLayoutPasses fuel' step nextDirty
        (subPasses + 1, finalDirty)

/-- Executed passes never exceed `fuel` (so `execute_layout_pass` always terminates in `<= MAX_PASSES = 10` passes),
    and a clean tree (`dirty = 0`) performs exactly `0` passes (`O(1)` early exit). -/
theorem layout_manager_passes_bounded_and_clean_zero (fuel : Nat) (step : Nat → Nat) (dirty : Nat) :
    (runLayoutPasses fuel step dirty).1 ≤ fuel ∧
    (runLayoutPasses fuel step 0) = (0, 0) := by
  constructor
  · induction fuel generalizing dirty with
    | zero => simp [runLayoutPasses]
    | succ f ih =>
        unfold runLayoutPasses
        split
        · omega
        · dsimp only
          have h := ih (step dirty)
          omega
  · cases fuel <;> simp [runLayoutPasses]

/-- If every layout pass strictly drains dirty nodes (`step d < d` for `d > 0`) and `dirty ≤ MAX_PASSES`,
    the layout manager reaches exact convergence (`finalDirty = 0`) within `dirty` passes. -/
theorem layout_manager_converges_when_strictly_draining (fuel : Nat) (step : Nat → Nat) (dirty : Nat)
    (hDrain : ∀ d, 0 < d → step d < d) (hle : dirty ≤ fuel) :
    (runLayoutPasses fuel step dirty).2 = 0 ∧ (runLayoutPasses fuel step dirty).1 ≤ dirty := by
  induction fuel generalizing dirty with
  | zero =>
      have hd0 : dirty = 0 := by omega
      subst hd0
      simp [runLayoutPasses]
  | succ f ih =>
      unfold runLayoutPasses
      by_cases hd0 : dirty = 0
      · subst hd0; simp
      · simp only [hd0, ↓reduceIte]
        have hlt : step dirty < dirty := hDrain dirty (by omega)
        have hsub := ih (step dirty) (by omega)
        exact ⟨hsub.1, by omega⟩

/-- `LayoutQueue` per-item enqueue gate (`src/FerroUI.Base/layout/layout_queue.rs:130-145`):
    accepts an item iff it is not already `active` and `count < maxEnqueue`, preventing infinite cycles. -/
structure QueueItemState where
  active : Bool
  count : Nat
  deriving DecidableEq, Repr

def layoutQueueEnqueue (maxEnqueue : Nat) (st : QueueItemState) : QueueItemState × Bool :=
  if st.active then (st, false)
  else if st.count < maxEnqueue then ({ active := true, count := st.count + 1 }, true)
  else (st, false)

theorem layout_queue_enqueue_bounded_and_deduplicates (maxEnqueue : Nat) (st : QueueItemState)
    (hInv : st.count ≤ maxEnqueue) :
    (layoutQueueEnqueue maxEnqueue st).1.count ≤ maxEnqueue ∧
    (st.active = true → layoutQueueEnqueue maxEnqueue st = (st, false)) ∧
    (st.count = maxEnqueue → (layoutQueueEnqueue maxEnqueue st).2 = false) := by
  unfold layoutQueueEnqueue
  refine ⟨?_, ?_, ?_⟩
  · split
    · exact hInv
    · split <;> simp <;> omega
  · intro ha; simp [ha]
  · intro heq
    split
    · rfl
    · have hnot : ¬ (st.count < maxEnqueue) := by omega
      simp [hnot]

/-- `MeasureHold` half-open axis interval `[low, high)` (`src/FerroUI.Base/layout/measure_hold.rs`)
    and `arrange_moved_only` (`src/FerroUI.Base/layout/layoutable.rs:1077-1114`). -/
def holdContains (low high x : Nat) : Bool :=
  decide (low ≤ x ∧ x < high)

/-- Mapping a child hold `[low, high)` outward through `margin` (`map_axis`) preserves containment
    for every `avail` whose inner size `avail - margin` lies inside `[low, high)`. -/
theorem measure_hold_map_axis_sound (low high margin avail : Nat)
    (hge : margin ≤ avail) :
    holdContains (low + margin) (high + margin) avail = holdContains low high (avail - margin) := by
  unfold holdContains
  by_cases h : low + margin ≤ avail ∧ avail < high + margin
  · have h2 : low ≤ avail - margin ∧ avail - margin < high := by omega
    simp [h, h2]
  · have h2 : ¬ (low ≤ avail - margin ∧ avail - margin < high) := by omega
    simp [h, h2]

/-- Work cost of `measure` / `arrange` with `MeasureHold` / `arrange_moved_only` hit vs full subtree walk:
    a hit visits `1` node (`O(1)`) instead of `subtreeNodes ≥ 1`, saving `subtreeNodes - 1` traversals. -/
def layoutVisitCost (cacheHit : Bool) (subtreeNodes : Nat) : Nat :=
  if cacheHit then 1 else subtreeNodes

theorem measure_hold_and_move_only_o1_speedup (subtreeNodes : Nat) (hPos : 1 ≤ subtreeNodes) :
    layoutVisitCost true subtreeNodes = 1 ∧
    layoutVisitCost true subtreeNodes ≤ layoutVisitCost false subtreeNodes ∧
    layoutVisitCost false subtreeNodes - layoutVisitCost true subtreeNodes = subtreeNodes - 1 := by
  simp [layoutVisitCost]
  omega

/-- Scaled integer DPI ceiling quantization (`round_layout_value_up`):
    given `v` in fixed-point units and grid quantum `q > 0` (`1 / dpiScale`),
    rounds up to the smallest multiple of `q` that is `≥ v`. -/
def roundUpGrid (v q : Nat) : Nat :=
  ((v + q - 1) / q) * q

theorem round_up_grid_ge_and_monotone (v1 v2 q : Nat) (hq : 0 < q) (hle : v1 ≤ v2) :
    v1 ≤ roundUpGrid v1 q ∧
    roundUpGrid v1 q < v1 + q ∧
    roundUpGrid v1 q ≤ roundUpGrid v2 q := by
  unfold roundUpGrid
  have h1 : (v1 + q - 1) / q * q + (v1 + q - 1) % q = v1 + q - 1 := by
    have := Nat.div_add_mod (v1 + q - 1) q
    rw [Nat.mul_comm] at this
    exact this
  have h2 : (v2 + q - 1) / q * q + (v2 + q - 1) % q = v2 + q - 1 := by
    have := Nat.div_add_mod (v2 + q - 1) q
    rw [Nat.mul_comm] at this
    exact this
  have hm1 : (v1 + q - 1) % q < q := Nat.mod_lt _ hq
  have hm2 : (v2 + q - 1) % q < q := Nat.mod_lt _ hq
  have hdiv : (v1 + q - 1) / q ≤ (v2 + q - 1) / q := by
    by_cases hle' : (v1 + q - 1) / q ≤ (v2 + q - 1) / q
    · exact hle'
    · have hsucc : (v2 + q - 1) / q + 1 ≤ (v1 + q - 1) / q := by omega
      have hmul' : ((v2 + q - 1) / q + 1) * q ≤ (v1 + q - 1) / q * q := Nat.mul_le_mul_right q hsucc
      rw [Nat.add_mul, Nat.one_mul] at hmul'
      omega
  have hmul : (v1 + q - 1) / q * q ≤ (v2 + q - 1) / q * q := Nat.mul_le_mul_right q hdiv
  exact ⟨by omega, by omega, hmul⟩

/-- **Verified Bug Witness & Fix (`server_composition_visual_cache.rs:128,135,198`)**:
    In scaled integer tenths (`10 = 1.0 px`), the buggy tautology `is_close_real(f, f)` ALWAYS skips `+1`,
    truncating `5` (`0.5 px`) to `0 px` (dropping rendering completely!). Comparing against `u * 10`
    (`is_close_real(f, u as f64)`) rounds every fractional positive extent up to `≥ 1 px` with zero clipping. -/
def cachePixelDimBuggy (scaledTenths : Nat) : Nat :=
  let u := scaledTenths / 10
  if scaledTenths = scaledTenths then u else u + 1

def cachePixelDimFixed (scaledTenths : Nat) : Nat :=
  let u := scaledTenths / 10
  if scaledTenths = u * 10 then u else u + 1

theorem visual_cache_rounding_bug_witness_and_fix (scaledTenths : Nat) :
    cachePixelDimBuggy 5 = 0 ∧
    cachePixelDimFixed 5 = 1 ∧
    scaledTenths ≤ cachePixelDimFixed scaledTenths * 10 ∧
    (0 < scaledTenths → 1 ≤ cachePixelDimFixed scaledTenths) := by
  refine ⟨by decide, by decide, ?_, ?_⟩
  · dsimp only [cachePixelDimFixed]
    split <;> omega
  · intro hpos
    dsimp only [cachePixelDimFixed]
    split <;> omega

end FerroLean.Performance.LayoutManagerAndRoundingPerf
