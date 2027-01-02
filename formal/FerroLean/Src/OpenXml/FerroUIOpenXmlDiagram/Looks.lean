/-!
  # FerroUI.OpenXml.Diagram: the colors of shapes, and the points of an axis

  The model of `color_at` in `layout/look.rs`, and of `step_through` in `layout/graph.rs`. Parts of the
  way through a list of colors are counted in steps, of which the whole way has `count - 1`.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlDiagram.Looks

/-- `ColorMethod::Cycle` for three shapes or more: `1 - |2 * part - 1|`, times the steps. -/
def cycle (index count : Int) : Int := (count - 1) - (2 * index - (count - 1)).natAbs

/-- `layout/look.rs`: the first and the last shape have the first color, the colors of a shape and of
    the one as far from the other end are the same, and the way does not leave the list. -/
theorem diagram_colors_go_there_and_back (index count : Int) (h : 3 ≤ count) (h_low : 0 ≤ index)
    (h_high : index < count) :
    cycle 0 count = 0 ∧ cycle (count - 1) count = 0 ∧ cycle index count = cycle (count - 1 - index) count ∧
    0 ≤ cycle index count ∧ cycle index count ≤ count - 1 := by
  simp only [cycle]
  omega

/-- `layout/look.rs`: with an odd number of shapes the one in the middle has the last color. -/
theorem diagram_middle_shape_has_the_last_color (half : Int) :
    cycle half (2 * half + 1) = (2 * half + 1) - 1 := by
  simp only [cycle]
  omega

/-- The places of `step_through`, which begin with 1. `fuel` bounds the steps for the definition. -/
def steps (count at' stride : Int) : Nat → List Int
  | 0 => []
  | fuel + 1 => if 1 ≤ at' ∧ at' ≤ count then at' :: steps count (at' + stride) stride fuel else []

/-- `layout/graph.rs`: only points that are there are taken, whatever a layout asks for, and not more
    than it asks for. -/
theorem diagram_steps_stay_inside (count start stride : Int) (limit : Nat) :
    (∀ at' ∈ steps count start stride limit, 1 ≤ at' ∧ at' ≤ count) ∧
    (steps count start stride limit).length ≤ limit := by
  induction limit generalizing start with
  | zero => simp [steps]
  | succ limit ih =>
    simp only [steps]
    split
    · next h =>
      refine ⟨fun at' h_in => ?_, by simpa using (ih (start + stride)).2⟩
      rcases List.mem_cons.mp h_in with rfl | h_in
      · exact h
      · exact (ih (start + stride)).1 at' h_in
    · simp

end FerroLean.Src.OpenXml.FerroUIOpenXmlDiagram.Looks
