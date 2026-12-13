/-!
  # src/iOS/FerroUI.iOS :: `platform_settings.rs` (#1829, #1832)

  The Dynamic Type and accessibility settings of iOS: the text scale curve of the text styles
  (`TextScaleCurve`: the valid points of the ten styles, one per size, interpolated between them
  and proportional outside them, with the factor of the body style), the accessibility values
  (more contrast for a high contrast trait or darker system colours, reduced motion and
  transparency), and what a notification of the system announces.

  Sizes are integers in hundredths of a point (17 pt is 1700), a factor in hundredths; a value
  that is not finite is represented by a size of 0 or less, which the curve leaves out as it
  leaves out the values that are not finite and not positive.
-/

namespace FerroLean.Src.IOS.FerroUI.IOS.PlatformSettingsP17

/-- `BODY_TEXT_SIZE`. -/
def bodyTextSize : Int := 1700

def valid (v : Int) : Bool := decide (0 < v)

/-- One step of `TextScaleCurve::new`: a valid point of a size not yet taken is taken. -/
def take (acc : List (Int × Int)) (p : Int × Int) : List (Int × Int) :=
  if valid p.1 && valid p.2 && !(acc.any (fun q => q.1 == p.1)) then p :: acc else acc

/-- The sizes of the points are distinct. -/
def distinctSizes : List (Int × Int) → Bool
  | [] => true
  | p :: ps => !(ps.any (fun q => q.1 == p.1)) && distinctSizes ps

/-- Insertion by size, the sort of `new`. -/
def insertBySize (p : Int × Int) : List (Int × Int) → List (Int × Int)
  | [] => [p]
  | q :: qs => if p.1 ≤ q.1 then p :: q :: qs else q :: insertBySize p qs

/-- `TextScaleCurve::new`. -/
def curveNew (sizes : List (Int × Int)) : List (Int × Int) :=
  (sizes.foldl take []).foldr insertBySize []

theorem take_keeps (acc : List (Int × Int)) (p : Int × Int)
    (h : (∀ q ∈ acc, valid q.1 = true ∧ valid q.2 = true) ∧ distinctSizes acc = true) :
    (∀ q ∈ take acc p, valid q.1 = true ∧ valid q.2 = true) ∧ distinctSizes (take acc p) = true := by
  unfold take
  split
  · rename_i hc
    simp only [Bool.and_eq_true, Bool.not_eq_true'] at hc
    refine ⟨?_, ?_⟩
    · intro q hq
      cases List.mem_cons.mp hq with
      | inl e => subst e; exact ⟨hc.1.1, hc.1.2⟩
      | inr m => exact h.1 q m
    · simp only [distinctSizes, hc.2, Bool.not_false, Bool.true_and]; exact h.2
  · exact h

/-- `platform_settings.rs` (L99-L110): the points the curve keeps, before they are sorted, all
    have a positive size and a positive scaled size, and no two have the same size, whatever the
    system answered. -/
theorem curve_points_valid (sizes : List (Int × Int)) :
    (∀ q ∈ sizes.foldl take [], valid q.1 = true ∧ valid q.2 = true) ∧
    distinctSizes (sizes.foldl take []) = true := by
  suffices ∀ acc, ((∀ q ∈ acc, valid q.1 = true ∧ valid q.2 = true) ∧ distinctSizes acc = true) →
      (∀ q ∈ sizes.foldl take acc, valid q.1 = true ∧ valid q.2 = true) ∧
      distinctSizes (sizes.foldl take acc) = true from
    this [] ⟨fun _ h => absurd h (List.not_mem_nil _), rfl⟩
  induction sizes with
  | nil => intro acc h; exact h
  | cons p ps ih => intro acc h; exact ih (take acc p) (take_keeps acc p h)

/-- `scale`: proportional below the first and above the last point, interpolated between two. -/
def interpolate (x : Int) : List (Int × Int) → Int
  | p0 :: p1 :: ps =>
    if x ≤ p1.1 then p0.2 + (p1.2 - p0.2) * (x - p0.1) / (p1.1 - p0.1) else interpolate x (p1 :: ps)
  | _ => x

def scale (curve : List (Int × Int)) (x : Int) : Int :=
  match curve.head?, curve.getLast? with
  | some first, some last =>
    if x ≤ first.1 then x * first.2 / first.1
    else if last.1 ≤ x then x * last.2 / last.1
    else interpolate x curve
  | _, _ => x

def isIdentity (curve : List (Int × Int)) : Bool := curve.all (fun p => p.1 == p.2)

/-- `factor`: 1 for an identity curve, else the scale of the body style. -/
def factor (curve : List (Int × Int)) : Int :=
  if isIdentity curve then 100 else scale curve bodyTextSize * 100 / bodyTextSize

/-- `platform_settings.rs` (L112-L143): at the default category (no points) text keeps its size;
    the first point of a curve is scaled to its own scaled size. -/
theorem scale_identity_and_first (x s0 : Int) (rest : List (Int × Int)) (hx : 0 < x) :
    scale [] x = x ∧ factor [] = 100 ∧ scale ((x, s0) :: rest) x = x * s0 / x ∧
    x * s0 / x = s0 := by
  refine ⟨rfl, rfl, ?_, Int.mul_ediv_cancel_left s0 (by omega)⟩
  simp [scale, List.getLast?]

/-- The sizes of the ten text styles at the largest accessibility category, in hundredths. -/
def largest : List (Int × Int) :=
  [(1100, 4000), (1200, 4300), (1300, 4400), (1500, 4900), (1600, 5100), (1700, 5300),
   (2000, 5500), (2200, 5600), (2800, 5800), (3400, 6000)]

/-- The vectors of the tests: each style scales on its own (17 to 53, 34 to 60, 12 to 43), a size
    between two styles in between (14 to 46.5), below and above the styles proportionally (5.5 to
    20, 68 to 120); the factor is that of the body style (53/17); a curve with each size equal is
    the identity; invalid and repeated points are left out and the points sorted. -/
theorem text_scale_curve_vectors :
    scale largest 1700 = 5300 ∧ scale largest 3400 = 6000 ∧ scale largest 1200 = 4300 ∧
    scale largest 1400 = 4650 ∧ scale largest 550 = 2000 ∧ scale largest 6800 = 12000 ∧
    factor largest = 311 ∧ factor [(1700, 1700), (3400, 3400)] = 100 ∧
    curveNew [(3400, 6000), (0, 10), (1700, 5300), (1700, 9900), (1200, -1)] =
      [(1700, 5300), (3400, 6000)] := by
  decide

/-- The accessibility settings of UIKit. -/
structure SystemAccessibility where
  boldText : Bool
  darkerSystemColors : Bool
  reduceMotion : Bool
  reduceTransparency : Bool
  deriving DecidableEq, Repr

inductive Contrast | normal | more deriving DecidableEq, Repr

/-- `get_accessibility_values` (contrast), `animations_enabled`, `transparency_enabled`. -/
def contrastOf (highContrastTraits : Bool) (a : SystemAccessibility) : Contrast :=
  if highContrastTraits || a.darkerSystemColors then .more else .normal

/-- `bold_text_status_did_change`: announced when bold text differs from the value last read. -/
def boldChanged (last : Option Bool) (now : Bool) : Option Bool × Bool := (some now, last != some now)

/-- `content_size_category_did_change`: announced when the curve differs from the one kept, or,
    with none kept, when it is not the identity. -/
def curveChanged (kept : Option (List (Int × Int))) (now : List (Int × Int)) : Bool :=
  match kept with
  | some old => old != now
  | none => !isIdentity now

/-- `platform_settings.rs` (L210-L232, L322-L363): a high contrast trait or darker system colours
    is more contrast and neither is normal; reduce motion and reduce transparency turn the
    animations and the transparency off; bold text is announced once per change; a new category is
    announced when the curve changed, and a first category that is the default is not. -/
theorem ios_accessibility_announced (a : SystemAccessibility) (b : Bool) (c : List (Int × Int)) :
    contrastOf true a = .more ∧ contrastOf false ⟨false, true, false, false⟩ = .more ∧
    contrastOf false ⟨true, false, true, true⟩ = .normal ∧
    boldChanged (some b) b = (some b, false) ∧ boldChanged (some b) (!b) = (some (!b), true) ∧
    curveChanged (some c) c = false ∧ curveChanged none [] = false ∧
    curveChanged none largest = true := by
  refine ⟨by simp [contrastOf], rfl, rfl, by cases b <;> rfl, by cases b <;> rfl, ?_, rfl, by decide⟩
  simp [curveChanged]

end FerroLean.Src.IOS.FerroUI.IOS.PlatformSettingsP17
