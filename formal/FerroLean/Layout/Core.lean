import FerroLean.Core.Types

/-!
  # FerroLean.Layout.Core

  Formal verification of FerroUI's Core Layout System:
  - `src/FerroUI.Base/layout/min_max.rs` (`MinMax::calc_min_max`, `clamp_unchecked`)
  - `src/FerroUI.Base/layout/measure_hold.rs` (`MeasureHold`, `contains`, `intersect`)
  - `src/FerroUI.Base/layout/layoutable.rs` (`measure_core`, `arrange_core`, alignment)
  - `src/FerroUI.Base/layout/layout_queue.rs` & `layout_manager.rs` (bounded-pass cycle breaker)
  - `src/FerroUI.Base/size.rs` (`Size::deflate`)
-/

namespace FerroLean.Layout

/-! ## 1. `MinMax` & `clamp_unchecked` (`layout/min_max.rs`) -/

/-- Exact integer helper for `clamp_unchecked`: `max mn (min v mx)` (`min` ALWAYS wins over `max`!). -/
def clampInt (v mn mx : Int) : Int :=
  max mn (min v mx)

/-- Equivalence with the imperative Rust code `if v > max { v = max }; if v < min { v = min }; v`. -/
theorem clampInt_eq_imperative (v mn mx : Int) :
    clampInt v mn mx = (let v1 := if v > mx then mx else v; if v1 < mn then mn else v1) := by
  unfold clampInt
  dsimp only
  by_cases h1 : v > mx <;> simp only [h1, ↓reduceIte] <;> omega

/-- Exact mirror of `clamp_unchecked` (`min_max.rs`). -/
def clampUnchecked (v minVal maxVal : FVal) : FVal :=
  match v, minVal, maxVal with
  | .nan, _, _ | _, .nan, _ | _, _, .nan => .nan
  | .posInf, .posInf, _ => .posInf
  | .posInf, .fin _, .posInf => .posInf
  | .posInf, .fin mn, .fin mx => .fin (max mn mx)
  | .fin _, .posInf, _ => .posInf
  | .fin x, .fin mn, .posInf => .fin (max mn x)
  | .fin x, .fin mn, .fin mx => .fin (clampInt x mn mx)

/-- Exact mirror of `calc_min_max(value, min, max)` (`min_max.rs`):
    if `value` is `NaN`, expands to `[0, +Inf]` before clamping to `[min, max]`. -/
def calcMinMax (value minVal maxVal : FVal) : FVal × FVal :=
  let v0 := if value.isNaN then FVal.fin 0 else value
  let v1 := if value.isNaN then FVal.posInf else value
  let hi := clampUnchecked v1 minVal maxVal
  let lo := clampUnchecked v0 minVal hi
  (lo, hi)

/-- Apply `MinMax` constraints to a finite or infinite dimension (`layout_helper.rs`). -/
def applyConstraint (size lo hi : FVal) : FVal :=
  clampUnchecked size lo hi

/-- On non-NaN values, `clampUnchecked` ALWAYS produces `minVal ≤ result`. -/
theorem clampUnchecked_ge_min (v minVal maxVal : FVal)
    (hv : v.isNaN = false) (hmin : minVal.isNaN = false) (hmax : maxVal.isNaN = false) :
    FVal.le minVal (clampUnchecked v minVal maxVal) = true := by
  cases v <;> cases minVal <;> cases maxVal <;>
    simp [FVal.isNaN, clampUnchecked, clampInt, FVal.le] at hv hmin hmax ⊢ <;>
    omega

/-- Min ALWAYS wins over Max in `clampUnchecked` (even when `minVal > maxVal`). -/
theorem clampUnchecked_min_wins_over_max (v minVal maxVal : FVal)
    (hv : v.isNaN = false) (hmin : minVal.isNaN = false) (hmax : maxVal.isNaN = false)
    (hinv : FVal.le maxVal minVal = true) :
    clampUnchecked v minVal maxVal = minVal := by
  cases v <;> cases minVal <;> cases maxVal <;>
    simp [FVal.isNaN, clampUnchecked, clampInt, FVal.le] at hv hmin hmax hinv ⊢ <;>
    omega

/-- When `minVal ≤ maxVal`, `clampUnchecked` lands inside `[minVal, maxVal]`. -/
theorem clampUnchecked_in_bounds (v minVal maxVal : FVal)
    (hv : v.isNaN = false) (hmin : minVal.isNaN = false) (hmax : maxVal.isNaN = false)
    (hord : FVal.le minVal maxVal = true) :
    FVal.le minVal (clampUnchecked v minVal maxVal) = true ∧
    FVal.le (clampUnchecked v minVal maxVal) maxVal = true := by
  cases v <;> cases minVal <;> cases maxVal <;>
    simp [FVal.isNaN, clampUnchecked, clampInt, FVal.le] at hv hmin hmax hord ⊢ <;>
    omega

/-- **Fundamental `MinMax` Ordering Theorem**:
    For ALL valid non-negative `minVal` (finite `≥ 0`), `maxVal` (`≥ 0` or `+Inf`), and any
    `value` (`NaN` or finite `≥ 0`), `calcMinMax` produces `(lo, hi)` satisfying `0 ≤ lo ≤ hi`! -/
theorem calcMinMax_ordered (value minVal maxVal : FVal)
    (hval : value.isNaN = true ∨ (value.isFinite = true ∧ value.isNonNeg = true))
    (hmin : minVal.isFinite = true ∧ minVal.isNonNeg = true)
    (hmax : maxVal.isNonNeg = true) :
    let (lo, hi) := calcMinMax value minVal maxVal
    FVal.le (FVal.fin 0) lo = true ∧ FVal.le lo hi = true := by
  cases minVal <;> cases maxVal <;> cases value <;>
    simp [FVal.isFinite, FVal.isNonNeg, FVal.isNaN, calcMinMax, clampUnchecked, clampInt, FVal.le] at hval hmin hmax ⊢ <;>
    omega

/-- `applyConstraint` is idempotent on non-NaN inputs when `lo ≤ hi`. -/
theorem applyConstraint_idempotent (size lo hi : FVal)
    (hs : size.isNaN = false) (hlo : lo.isNaN = false) (hhi : hi.isNaN = false)
    (hord : FVal.le lo hi = true) :
    applyConstraint (applyConstraint size lo hi) lo hi = applyConstraint size lo hi := by
  cases size <;> cases lo <;> cases hi <;>
    simp [FVal.isNaN, applyConstraint, clampUnchecked, clampInt, FVal.le] at hs hlo hhi hord ⊢ <;>
    omega

/-- `applyConstraint` is monotone in `size` when `lo ≤ hi`. -/
theorem applyConstraint_monotone (s1 s2 lo hi : FVal)
    (h1 : s1.isNaN = false) (h2 : s2.isNaN = false)
    (hlo : lo.isNaN = false) (hhi : hi.isNaN = false)
    (hord : FVal.le lo hi = true) (hle : FVal.le s1 s2 = true) :
    FVal.le (applyConstraint s1 lo hi) (applyConstraint s2 lo hi) = true := by
  cases s1 <;> cases s2 <;> cases lo <;> cases hi <;>
    simp [FVal.isNaN, applyConstraint, clampUnchecked, clampInt, FVal.le] at h1 h2 hlo hhi hord hle ⊢ <;>
    omega

/-! ## 2. `MeasureHold` Interval Algebra & Cache Soundness (`layout/measure_hold.rs`) -/

/-- Exact 1D hold interval `[low, high)` (plus `high = +Inf` includes `+Inf`),
    mirroring `ferroui_base::layout::measure_hold::MeasureHold` per axis. -/
structure HoldAxis where
  low  : FVal
  high : FVal
  deriving Repr, DecidableEq

namespace HoldAxis

def isPosInf : FVal → Bool
  | .posInf => true
  | _       => false

def contains (h : HoldAxis) (x : FVal) : Bool :=
  if h.low.isNaN || h.high.isNaN || x.isNaN then false
  else
    FVal.le h.low x && (FVal.lt x h.high || isPosInf h.high)

def any : HoldAxis := ⟨.fin 0, .posInf⟩

def intersect (a b : HoldAxis) : HoldAxis :=
  ⟨FVal.maxF a.low b.low, FVal.minF a.high b.high⟩

private theorem le_max_int_iff (a b x : Int) :
    decide ((if a ≥ b then a else b) ≤ x) = (decide (a ≤ x) && decide (b ≤ x)) := by
  apply Bool.eq_iff_iff.mpr; simp only [Bool.and_eq_true, decide_eq_true_eq]
  split <;> omega

private theorem lt_min_int_iff (a b x : Int) :
    decide (x < (if a ≤ b then a else b)) = (decide (x < a) && decide (x < b)) := by
  apply Bool.eq_iff_iff.mpr; simp only [Bool.and_eq_true, decide_eq_true_eq]
  split <;> omega

/-- **Interval Intersection Soundness**: `x ∈ a ∩ b ↔ x ∈ a ∧ x ∈ b` for all non-NaN bounds. -/
theorem contains_intersect (a b : HoldAxis) (x : FVal)
    (ha1 : a.low.isNaN = false) (ha2 : a.high.isNaN = false)
    (hb1 : b.low.isNaN = false) (hb2 : b.high.isNaN = false)
    (hx : x.isNaN = false) :
    (intersect a b).contains x = (a.contains x && b.contains x) := by
  cases a with | mk al ah =>
  cases b with | mk bl bh =>
  cases al <;> cases ah <;> cases bl <;> cases bh <;> cases x <;>
    simp only [FVal.isNaN, isPosInf, intersect, contains, FVal.maxF, FVal.minF, FVal.le, FVal.lt,
      Bool.false_or, Bool.or_false, Bool.true_or, Bool.or_true, Bool.true_and, Bool.and_true,
      Bool.false_and, Bool.and_false, Bool.false_eq_true, ↓reduceIte] at ha1 ha2 hb1 hb2 hx ⊢ <;>
    try contradiction <;> try rfl
  · exact le_max_int_iff _ _ _
  · rw [le_max_int_iff]; ac_rfl
  · rw [le_max_int_iff]; ac_rfl
  · rw [le_max_int_iff, lt_min_int_iff]; ac_rfl

theorem any_contains_nonNeg (x : FVal) (hx : x.isNonNeg = true) :
    any.contains x = true := by
  cases x <;> simp [FVal.isNonNeg, any, contains, isPosInf, FVal.isNaN, FVal.le, FVal.lt] at hx ⊢
  exact hx

/-- **Cache Reuse Soundness Theorem**:
    If `measureFn` is invariant on `hold`, then any query `avail` accepted by `hold.contains avail`
    returns the exact uncached `measureFn avail`. -/
theorem measure_cache_sound {α : Type} (measureFn : FVal → α) (hold : HoldAxis) (cached : α)
    (hValid : ∀ x, hold.contains x = true → measureFn x = cached)
    (avail : FVal) (hHit : hold.contains avail = true) :
    cached = measureFn avail :=
  (hValid avail hHit).symm

end HoldAxis

/-! ## 3. `Size::deflate`, Alignment & `Layoutable::arrange_core` (`size.rs`, `layoutable.rs`) -/

def deflateAxis (avail : FVal) (m1 m2 : Int) : FVal :=
  FVal.clampNonNeg (FVal.subFin (FVal.subFin avail m1) m2)

theorem deflateAxis_nonNeg (avail : FVal) (m1 m2 : Int) (ha : avail.isNaN = false) :
    (deflateAxis avail m1 m2).isNonNeg = true := by
  cases avail <;> simp [FVal.isNaN, deflateAxis, FVal.subFin, FVal.clampNonNeg, FVal.isNonNeg] at ha ⊢
  split <;> omega

inductive Alignment where
  | stretch
  | start
  | center
  | endAlign
  deriving Repr, DecidableEq

def alignOffset (align : Alignment) (avail size : Int) : Int :=
  match align with
  | .start    => 0
  | .center   => (avail - size) / 2
  | .stretch  => (avail - size) / 2
  | .endAlign => avail - size

theorem alignOffset_within_bounds (align : Alignment) (avail size : Int)
    (_hs : 0 ≤ size) (hfit : size ≤ avail) :
    0 ≤ alignOffset align avail size ∧ alignOffset align avail size + size ≤ avail := by
  cases align <;> simp [alignOffset] <;> omega

theorem alignOffset_exact_fit_zero (align : Alignment) (avail : Int) :
    alignOffset align avail avail = 0 := by
  cases align <;> simp [alignOffset]

/-- Exact integer pixel-grid ceiling rounding (`LayoutHelper::round_layout_size_up` at DPI scale `s > 0`):
    rounds `x` up to the smallest multiple of `s` (no subpixel clipping!). -/
def roundUpToPixelGrid (x step : Nat) : Nat :=
  if step == 0 then x else ((x + step - 1) / step) * step

theorem roundUpToPixelGrid_ge (x step : Nat) (hs : step > 0) :
    x ≤ roundUpToPixelGrid x step := by
  have hne : (step == 0) = false := by simp; omega
  simp only [roundUpToPixelGrid, hne, Bool.false_eq_true, ↓reduceIte]
  have hmod := Nat.div_add_mod (x + step - 1) step
  have hlt : (x + step - 1) % step < step := Nat.mod_lt _ hs
  have hmul : ((x + step - 1) / step) * step = step * ((x + step - 1) / step) := Nat.mul_comm _ _
  omega

theorem roundUpToPixelGrid_monotone (x y step : Nat) (hxy : x ≤ y) :
    roundUpToPixelGrid x step ≤ roundUpToPixelGrid y step := by
  unfold roundUpToPixelGrid
  by_cases hs : (step == 0) = true
  · simp [hs, hxy]
  · simp only [hs, Bool.false_eq_true, ↓reduceIte]
    have hstep : step > 0 := by simp at hs; omega
    have h1 : x + step - 1 ≤ y + step - 1 := by omega
    have hdiv : (x + step - 1) / step ≤ (y + step - 1) / step := by
      apply Nat.le_of_not_lt
      intro hgt
      have hge : (y + step - 1) / step + 1 ≤ (x + step - 1) / step := hgt
      have hmul := Nat.mul_le_mul_left step hge
      rw [Nat.mul_succ] at hmul
      have hda := Nat.div_add_mod (x + step - 1) step
      have hdb := Nat.div_add_mod (y + step - 1) step
      have hlt := Nat.mod_lt (y + step - 1) hstep
      omega
    exact Nat.mul_le_mul_right step hdiv

/-! ## 4. `LayoutQueue` Bounded-Pass Cycle Breaker (`layout/layout_queue.rs`, `layout_manager.rs`) -/

structure QueueItem where
  active       : Bool
  enqueueCount : Nat
  deriving Repr, DecidableEq

def enqueueItem (item : QueueItem) (maxPasses : Nat) : QueueItem × Bool :=
  if item.active then
    (item, false)
  else if item.enqueueCount ≥ maxPasses then
    (item, false)
  else
    ({ active := true, enqueueCount := item.enqueueCount + 1 }, true)

def dequeueItem (item : QueueItem) : QueueItem :=
  { item with active := false }

theorem enqueueItem_bounded (item : QueueItem) (maxPasses : Nat)
    (h : item.enqueueCount ≤ maxPasses) :
    (enqueueItem item maxPasses).1.enqueueCount ≤ maxPasses := by
  unfold enqueueItem
  split
  · exact h
  · split
    · exact h
    · simp; omega

theorem enqueueItem_deduplicates_active (item : QueueItem) (maxPasses : Nat)
    (h : item.active = true) :
    enqueueItem item maxPasses = (item, false) := by
  simp [enqueueItem, h]

theorem enqueueItem_accepted_strictly_increases (item : QueueItem) (maxPasses : Nat)
    (h : (enqueueItem item maxPasses).2 = true) :
    item.enqueueCount < (enqueueItem item maxPasses).1.enqueueCount ∧
    (enqueueItem item maxPasses).1.enqueueCount ≤ maxPasses := by
  unfold enqueueItem at h ⊢
  by_cases ha : item.active = true
  · simp [ha] at h
  · by_cases hm : item.enqueueCount ≥ maxPasses
    · simp [ha, hm] at h
    · simp only [ha, hm, Bool.false_eq_true, ↓reduceIte]
      omega

end FerroLean.Layout
