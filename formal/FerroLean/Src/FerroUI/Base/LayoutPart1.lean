import FerroLean.Core.Models.Core
import FerroLean.Core.Models.HitTestAndPointer
import FerroLean.Core.Models.Types

/-!
  # FerroLean.Src.FerroUI.Base.LayoutPart1
-/

namespace FerroLean.FVal

def isFinite : FVal → Bool
  | .fin _ => true
  | _      => false

/-- IEEE-like `min` matching `math_utilities::min` (propagates `NaN`). -/
def minF (a b : FVal) : FVal :=
  match a, b with
  | .nan, _ | _, .nan => .nan
  | .posInf, x | x, .posInf => x
  | .fin x, .fin y => .fin (if x ≤ y then x else y)

def maxF (a b : FVal) : FVal :=
  match a, b with
  | .nan, _ | _, .nan => .nan
  | .posInf, _ | _, .posInf => .posInf
  | .fin x, .fin y => .fin (if x ≥ y then x else y)

end FerroLean.FVal

namespace FerroLean.Layout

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

end FerroLean.Layout

namespace FerroLean.Layout.HoldAxis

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

end FerroLean.Layout.HoldAxis

namespace FerroLean.Layout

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

end FerroLean.Layout
