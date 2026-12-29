/-!
  # FerroLean.Src.FerroUIGeometry.AabbAndPixelSnapping

  Formal verification of IEEE-754 `NaN` propagation in `LtrbRect::transform_to_aabb`
  and outward integer pixel snapping in `src/FerroUI.Geometry/ltrb_rect.rs`.
-/

namespace FerroLean.Src.FerroUIGeometry.AabbAndPixelSnapping

/-- Exact IEEE-754 ordered float model with explicit `NaN` (`F64Val`). -/
inductive F64Val where
  | nan
  | finite (num : Int)  -- scaled integer value (e.g. tenths: `-8` represents `-0.8`)
  deriving DecidableEq, Repr

/-- IEEE-754 `a <= b`: returns `false` whenever either operand is `NaN`. -/
def F64Val.le : F64Val → F64Val → Bool
  | .finite a, .finite b => decide (a ≤ b)
  | _, _ => false

/-- IEEE-754 `a < b`: returns `false` whenever either operand is `NaN`. -/
def F64Val.lt : F64Val → F64Val → Bool
  | .finite a, .finite b => decide (a < b)
  | _, _ => false

/-- IEEE-754 `is_well_ordered` (`left <= right && top <= bottom`): `false` on ANY `NaN`. -/
def rectWellOrdered (l t r b : F64Val) : Bool :=
  l.le r && t.le b

/-- Hardened `LtrbRect::transform_to_aabb` (`ltrb_rect.rs:115-118`):
    returns `NaN` immediately if any corner is `NaN`, ensuring `!rectWellOrdered` triggers
    full-surface fallback in `CDirtyRegion2::add`! -/
def aabbAggregateFixed (xs : List F64Val) : F64Val × F64Val :=
  if xs.any (· == .nan) then (.nan, .nan)
  else
    xs.foldl (fun (mn, mx) v =>
      match mn, mx, v with
      | .finite a, .finite b, .finite c => (.finite (min a c), .finite (max b c))
      | _, _, .finite c => (.finite c, .finite c)
      | _, _, .nan => (.nan, .nan)) (.nan, .nan)

/-- **Law 3 (IEEE-754 `NaN` Partial-Order Counterexample & Fallback Soundness)**:
    1. `NaN` violates reflexivity (`nan.le nan = false`) and trichotomy
       (`nan.lt (finite 0) = false ∧ (finite 0).lt nan = false ∧ nan ≠ finite 0`).
    2. Hardened `aabbAggregateFixed` propagates any `NaN` corner to `(.nan, .nan)`, so
       `rectWellOrdered` returns `false` (guaranteeing full-surface fallback instead of
       silently dropping the visual!). -/
theorem ieee754_nan_counterexample_and_aabb_fallback (xs : List F64Val) (hnan : F64Val.nan ∈ xs) :
    F64Val.nan.le F64Val.nan = false ∧
    F64Val.nan.lt (F64Val.finite 0) = false ∧
    (F64Val.finite 0).lt F64Val.nan = false ∧
    let (mn, mx) := aabbAggregateFixed xs
    rectWellOrdered mn mn mx mx = false := by
  have hany : xs.any (· == F64Val.nan) = true := by
    rw [List.any_eq_true]
    exact ⟨F64Val.nan, hnan, rfl⟩
  refine ⟨rfl, rfl, rfl, ?_⟩
  simp only [aabbAggregateFixed, hany, ↓reduceIte, rectWellOrdered, F64Val.le, Bool.and_self]

/-- Exact scaled outward pixel snap on tenths (`scale = 10`, matching `LtrbPixelRect::from_rect_unscaled`):
    `floorInt x = x / 10` (Euclidean floor in Lean `Int`!), `ceilInt x = -((-x) / 10)`.
    Contrasts with C# truncation toward zero `truncInt x = if x ≥ 0 then x / 10 else -((-x) / 10)`. -/
def floorTenths (x : Int) : Int := x / 10
def ceilTenths (x : Int) : Int := -((-x) / 10)
def truncTenthsBuggy (x : Int) : Int := if x ≥ 0 then x / 10 else -((-x) / 10)

/-- **Law 4 (Outward Pixel Snapping Encloses Negative & Positive Intervals)**:
    For EVERY interval `[l, r]` (in tenths), `10 * floorTenths l ≤ l` AND `r ≤ 10 * ceilTenths r`
    (the snapped pixel interval ALWAYS encloses `[l, r]` and never shrinks negative rects!),
    whereas `truncTenthsBuggy` maps `[-8, -2]` (`[-0.8, -0.2]`) to `[0, 0]` (width 0, missing
    the entire interval)! -/
theorem outward_pixel_snap_encloses_all_intervals (l r : Int) :
    10 * floorTenths l ≤ l ∧
    r ≤ 10 * ceilTenths r ∧
    (l < r → floorTenths l < ceilTenths r) ∧
    (floorTenths (-8) = -1 ∧ ceilTenths (-2) = 0 ∧
     truncTenthsBuggy (-8) = 0 ∧ ceilTenths (-2) = 0) := by
  unfold floorTenths ceilTenths truncTenthsBuggy
  omega

end FerroLean.Src.FerroUIGeometry.AabbAndPixelSnapping
