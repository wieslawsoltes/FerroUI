/-!
# IEEE-754 Binary64 Layout & Geometry Model (`FerroLean.Core.Models.Ieee754LayoutMath`)

Bit-level IEEE-754 double-precision (`binary64`, `bits < 2^64`) model matching
`src/FerroUI.Base/utilities/math_utilities.rs` (`min`, `max`, `equals`) and
`src/FerroUI.Base/layout/layout_helper.rs` (`round_ties_even` banker's rounding)
as well as browser `SoftwareRenderTarget.unpremultiply` byte clamping.
-/

namespace FerroLean.Core.Models.Ieee754LayoutMath

def f64SignBit : Nat := 9223372036854775808      -- 2^63
def f64ExpUnit : Nat := 4503599627370496         -- 2^52
def f64TotalBits : Nat := 18446744073709551616   -- 2^64

def f64Sign (bits : Nat) : Nat := (bits / f64SignBit) % 2
def f64Exp (bits : Nat) : Nat := (bits / f64ExpUnit) % 2048
def f64Frac (bits : Nat) : Nat := bits % f64ExpUnit
def f64AbsBits (bits : Nat) : Nat := bits % f64SignBit

inductive FloatClass where
  | zero
  | subnormal
  | normal
  | inf
  | nan
  deriving DecidableEq, Repr

def f64Classify (bits : Nat) : FloatClass :=
  let e := f64Exp bits
  let f := f64Frac bits
  if e == 2047 then
    if f == 0 then .inf else .nan
  else if e == 0 then
    if f == 0 then .zero else .subnormal
  else
    .normal

def f64IsNaN (bits : Nat) : Bool := f64Exp bits == 2047 && f64Frac bits != 0
def f64IsZero (bits : Nat) : Bool := f64Exp bits == 0 && f64Frac bits == 0
def f64IsNeg (bits : Nat) : Bool := f64Sign bits == 1

/-- Total signed order on non-NaN IEEE-754 binary64 bit patterns (`-Inf < ... < -0.0 == +0.0 < ... < +Inf`). -/
def f64OrderedKey (bits : Nat) : Int :=
  if f64IsZero bits then 0
  else if f64IsNeg bits then -Int.ofNat (f64AbsBits bits)
  else Int.ofNat (f64AbsBits bits)

/-- Exact bit-level model of `math_utilities::min(val1, val2)`:
    propagates NaN and orders `-0.0 < +0.0`. -/
def ferroMin64 (a b : Nat) : Nat :=
  let a' := a % f64TotalBits
  let b' := b % f64TotalBits
  if f64IsNaN a' then a'
  else if f64IsNaN b' then b'
  else if f64IsZero a' && f64IsZero b' then
    if f64IsNeg a' then a' else b'
  else if f64OrderedKey a' < f64OrderedKey b' then a' else b'

/-- Exact bit-level model of `math_utilities::max(val1, val2)`:
    propagates NaN and orders `+0.0 > -0.0`. -/
def ferroMax64 (a b : Nat) : Nat :=
  let a' := a % f64TotalBits
  let b' := b % f64TotalBits
  if f64IsNaN a' then a'
  else if f64IsNaN b' then b'
  else if f64IsZero a' && f64IsZero b' then
    if f64IsNeg b' then a' else b'
  else if f64OrderedKey b' < f64OrderedKey a' then a' else b'

/-- Exact bit-level model of `math_utilities::equals(a, b)`:
    `NaN == NaN` and `-0.0 == +0.0`. -/
def ferroEquals64 (a b : Nat) : Bool :=
  let a' := a % f64TotalBits
  let b' := b % f64TotalBits
  if f64IsNaN a' && f64IsNaN b' then true
  else if f64IsNaN a' || f64IsNaN b' then false
  else if f64IsZero a' && f64IsZero b' then true
  else a' == b'

/-- IEEE-754 round-half-to-even (`f64::round_ties_even`) on half-integer scaled values `x = h / 2`. -/
def roundTiesEvenHalf (h : Int) : Int :=
  let q := h / 2
  let r := h % 2
  if r == 0 then q
  else if q % 2 == 0 then q else q + 1

/-- Exact model of `SoftwareRenderTarget.unpremultiply` byte channel conversion (`softwareRenderTarget.ts:57-85`). -/
def browserUnpremulByte (c alpha : Nat) : Nat :=
  if alpha == 0 || alpha == 255 then
    min 255 c
  else
    let num := c * 255
    let q := num / alpha
    let rem := num % alpha
    let rounded :=
      if 2 * rem < alpha then q
      else if 2 * rem > alpha then q + 1
      else if q % 2 == 0 then q else q + 1
    min 255 rounded

theorem ferro_min_propagates_nan (a b : Nat) :
    (f64IsNaN (a % f64TotalBits) = true → f64IsNaN (ferroMin64 a b) = true) ∧
    (f64IsNaN (b % f64TotalBits) = true → f64IsNaN (ferroMin64 a b) = true) := by
  constructor
  · intro ha
    unfold ferroMin64
    simp [ha]
  · intro hb
    unfold ferroMin64
    by_cases ha : f64IsNaN (a % f64TotalBits) = true
    · simp [ha]
    · simp [ha, hb]

theorem ferro_max_propagates_nan (a b : Nat) :
    (f64IsNaN (a % f64TotalBits) = true → f64IsNaN (ferroMax64 a b) = true) ∧
    (f64IsNaN (b % f64TotalBits) = true → f64IsNaN (ferroMax64 a b) = true) := by
  constructor
  · intro ha
    unfold ferroMax64
    simp [ha]
  · intro hb
    unfold ferroMax64
    by_cases ha : f64IsNaN (a % f64TotalBits) = true
    · simp [ha]
    · simp [ha, hb]

theorem ferro_min_max_signed_zero_ordering :
    ferroMin64 0 f64SignBit = f64SignBit ∧
    ferroMin64 f64SignBit 0 = f64SignBit ∧
    ferroMax64 0 f64SignBit = 0 ∧
    ferroMax64 f64SignBit 0 = 0 ∧
    ferroEquals64 0 f64SignBit = true ∧
    ferroEquals64 0x7FF8000000000000 0x7FF8000000000001 = true := by
  decide

theorem ferro_equals64_reflexive_and_symmetric (a b : Nat) :
    ferroEquals64 a a = true ∧
    ferroEquals64 a b = ferroEquals64 b a := by
  unfold ferroEquals64
  constructor
  · by_cases hnan : f64IsNaN (a % f64TotalBits) = true
    · simp [hnan]
    · by_cases hz : f64IsZero (a % f64TotalBits) = true
      · simp [hnan, hz]
      · simp [hnan, hz]
  · by_cases ha : f64IsNaN (a % f64TotalBits) = true <;>
    by_cases hb : f64IsNaN (b % f64TotalBits) = true <;>
    by_cases za : f64IsZero (a % f64TotalBits) = true <;>
    by_cases zb : f64IsZero (b % f64TotalBits) = true <;>
    by_cases hab : a % f64TotalBits = b % f64TotalBits
    all_goals simp [ha, hb, za, zb, hab]
    all_goals
      have h1 : (a % f64TotalBits == b % f64TotalBits) = false := beq_false_of_ne hab
      have h2 : (b % f64TotalBits == a % f64TotalBits) = false := beq_false_of_ne (Ne.symm hab)
      rw [h1, h2]

theorem round_ties_even_half_idempotent_and_error_bound (h : Int) :
    roundTiesEvenHalf (2 * roundTiesEvenHalf h) = roundTiesEvenHalf h ∧
    2 * roundTiesEvenHalf h - h ≤ 1 ∧
    h - 2 * roundTiesEvenHalf h ≤ 1 := by
  unfold roundTiesEvenHalf
  dsimp only
  have hmod : (2 * (h / 2)) % 2 = 0 := by omega
  by_cases hr : h % 2 = 0
  · simp only [hr, beq_self_eq_true, ↓reduceIte]
    have hdiv : 2 * (h / 2) / 2 = h / 2 := by omega
    simp [hmod, hdiv]
    omega
  · have hr1 : h % 2 = 1 := by omega
    have hneq : (h % 2 == 0) = false := by simp [hr1]
    simp only [hneq, Bool.false_eq_true, ↓reduceIte]
    by_cases heven : (h / 2) % 2 = 0
    · simp only [heven, beq_self_eq_true, ↓reduceIte]
      have hdiv : 2 * (h / 2) / 2 = h / 2 := by omega
      simp [hmod, hdiv]
      omega
    · have hne2 : ((h / 2) % 2 == 0) = false := by
        cases h0 : ((h / 2) % 2 == 0)
        · rfl
        · exfalso; exact heven (by simpa using h0)
      simp only [hne2, Bool.false_eq_true, ↓reduceIte]
      have hmod2 : (2 * (h / 2 + 1)) % 2 = 0 := by omega
      have hdiv2 : 2 * (h / 2 + 1) / 2 = h / 2 + 1 := by omega
      simp [hmod2, hdiv2]
      omega

theorem browser_unpremul_byte_bounded_and_full_alpha_255 (c alpha : Nat) :
    browserUnpremulByte c alpha ≤ 255 ∧
    (0 < alpha → alpha < 255 → browserUnpremulByte alpha alpha = 255) := by
  unfold browserUnpremulByte
  constructor
  · split <;> exact Nat.min_le_left _ _
  · intro hpos hlt
    have hcond : (alpha == 0 || alpha == 255) = false := by
      have h1 : (alpha == 0) = false := by simp [Nat.ne_of_gt hpos]
      have h2 : (alpha == 255) = false := by simp [Nat.ne_of_lt hlt]
      simp [h1, h2]
    simp only [hcond, Bool.false_eq_true, ↓reduceIte]
    have hdiv : alpha * 255 / alpha = 255 := by
      rw [Nat.mul_comm]
      exact Nat.mul_div_cancel 255 hpos
    have hrem : alpha * 255 % alpha = 0 := by
      rw [Nat.mul_comm]
      exact Nat.mul_mod_left 255 alpha
    simp [hdiv, hrem, hpos]

end FerroLean.Core.Models.Ieee754LayoutMath
