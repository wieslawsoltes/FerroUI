/-!
  # src/Browser/FerroUI.Browser :: native controls below the canvas (#2672)

  `webapp/modules/ferroui/nativeControlHost.ts`:

  - `setInputRegion`: an element over the canvas takes the pointer for the view. Its clip is an
    outer rectangle and the rectangles of the controls in one path, filled by the even-odd rule.
  - `place`: the stacking of the elements of a view.
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.NativeControls

abbrev Point := Int × Int

structure Rectangle where
  x : Int
  y : Int
  width : Int
  height : Int
  deriving DecidableEq, Repr

def Rectangle.holds (r : Rectangle) (p : Point) : Bool :=
  decide (r.x ≤ p.1 ∧ p.1 < r.x + r.width ∧ r.y ≤ p.2 ∧ p.2 < r.y + r.height)

/-- No point is in two of them: the rectangles of a pixel region. -/
def Apart (rectangles : List Rectangle) : Prop :=
  rectangles.Pairwise (fun a b => ∀ p, ¬(a.holds p = true ∧ b.holds p = true))

/-- `everythingBut` at a point inside the outer rectangle: how often the path goes around it is
    odd. -/
def clipHolds (rectangles : List Rectangle) (p : Point) : Bool :=
  (1 + rectangles.countP (·.holds p)) % 2 == 1

theorem at_most_one_holds (rectangles : List Rectangle) (apart : Apart rectangles) (p : Point) :
    rectangles.countP (·.holds p) ≤ 1 := by
  induction rectangles with
  | nil => simp
  | cons r rest ih =>
    have split := List.pairwise_cons.mp apart
    by_cases h : r.holds p = true
    · have none : rest.countP (·.holds p) = 0 := by
        rw [List.countP_eq_zero]
        intro other member held
        exact split.1 other member p ⟨h, held⟩
      simp [h, none]
    · simp only [List.countP_cons, h]
      simpa using ih split.2

/-- `nativeControlHost.ts` (`everythingBut`): the view takes the pointer exactly where no native
    control does. -/
theorem ts_input_shield_is_everything_but (rectangles : List Rectangle) (apart : Apart rectangles)
    (p : Point) :
    clipHolds rectangles p = true ↔ ∀ r ∈ rectangles, r.holds p = false := by
  have few := at_most_one_holds rectangles apart p
  have zero : rectangles.countP (·.holds p) = 0 ↔ ∀ r ∈ rectangles, r.holds p = false := by
    rw [List.countP_eq_zero]
    constructor
    · intro h r member
      simpa using h r member
    · intro h r member
      simp [h r member]
  rw [← zero]
  simp only [clipHolds, beq_iff_eq]
  omega

/-- The stacking of the elements of a view: `z-index` of each. -/
inductive Element
  | controlBelow
  | hiddenInput
  | canvas
  | accessibility
  | controlAbove
  deriving DecidableEq, Repr

def zIndex : Element → Int
  | .controlBelow => -2
  | .hiddenInput => -1
  | .canvas => 0
  | .accessibility => 1
  | .controlAbove => 2

/-- `nativeControlHost.ts` (`place`): a control below is below everything of the view, one above is
    over everything of it. -/
theorem ts_native_control_stacking (e : Element) :
    (e ≠ .controlBelow → zIndex .controlBelow < zIndex e) ∧
    (e ≠ .controlAbove → zIndex e < zIndex .controlAbove) := by
  cases e <;> decide

end FerroLean.Src.Browser.FerroUIBrowser.NativeControls
