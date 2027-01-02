/-!
  # FerroUI.DrawingML: rotations and flips

  The model of `Transform2D` in `transform.rs`. Angles are 60,000ths of a degree, so a whole turn
  has 21,600,000 of them.
-/

namespace FerroLean.Src.OpenXml.FerroUIDrawingML.Transforms

/-- `set_rotation_degrees`: an angle is brought to less than one turn. -/
def turned (angle : Int) : Int := angle % 21600000

/-- `is_sideways`: the shape is nearer to a quarter turn than to none. -/
def isSideways (angle : Int) : Bool :=
  decide (2700000 ≤ angle % 10800000) && decide (angle % 10800000 < 8100000)

/-- `transform.rs`: a rotation that is set is less than a turn, and stays when it is set again. -/
theorem drawing_rotation_is_less_than_a_turn (angle : Int) :
    0 ≤ turned angle ∧ turned angle < 21600000 ∧ turned (turned angle) = turned angle := by
  simp only [turned]; omega

/-- `transform.rs`: whole turns do not change which way a shape is turned. -/
theorem drawing_whole_turns_do_not_matter (angle turns : Int) :
    turned (angle + turns * 21600000) = turned angle ∧
    isSideways (angle + turns * 21600000) = isSideways angle := by
  constructor
  · simp only [turned]; omega
  · have h : (angle + turns * 21600000) % 10800000 = angle % 10800000 := by omega
    simp only [isSideways, h]

/-- `transform.rs`: a quarter turn makes a shape sideways that was not, and the other way round;
    half a turn does not. -/
theorem drawing_quarter_turn_changes_sideways (angle : Int) :
    isSideways (angle + 5400000) = !isSideways angle ∧ isSideways (angle + 10800000) = isSideways angle := by
  constructor
  · by_cases h : isSideways angle = true
    · rw [h]
      simp only [isSideways, Bool.and_eq_true, decide_eq_true_eq] at h
      simp only [isSideways, Bool.not_true, Bool.and_eq_false_iff, decide_eq_false_iff_not]
      omega
    · rw [Bool.not_eq_true] at h
      rw [h]
      simp only [isSideways, Bool.and_eq_false_iff, decide_eq_false_iff_not] at h
      simp only [isSideways, Bool.not_false, Bool.and_eq_true, decide_eq_true_eq]
      omega
  · have h : (angle + 10800000) % 10800000 = angle % 10800000 := by omega
    simp only [isSideways, h]

/-- `transform.rs`: `out_of_group` adds the flips of the group; the same group a second time takes
    them back, and a shape is mirrored when just one of it and its group is. -/
theorem drawing_group_flips_take_themselves_back (x y groupX groupY : Bool) :
    (x ^^ groupX) ^^ groupX = x ∧
    ((x ^^ groupX) != (y ^^ groupY)) = ((x != y) != (groupX != groupY)) := by
  cases x <;> cases y <;> cases groupX <;> cases groupY <;> decide

end FerroLean.Src.OpenXml.FerroUIDrawingML.Transforms
