/-!
  # FerroUI.Controls.Presentation: sounds and videos of a show, and printed slides

  The model of `ShowMediaFile` in `show/media.rs`, in milliseconds, and of `grid_of` in `print.rs`.
-/

namespace FerroLean.Src.FerroUIControlsPresentation.Show

/-- What is cut off a file. -/
structure Cut where
  start : Nat
  stop : Nat

/-- `ShowMediaFile::end`. -/
def Cut.finish (cut : Cut) (duration : Nat) : Nat := max (duration - cut.stop) cut.start

/-- `show/media.rs`: a file never ends before it starts, and not after its own end when it starts
    inside of it. -/
theorem show_media_ends_after_its_start (cut : Cut) (duration : Nat) :
    cut.start ≤ cut.finish duration ∧ (cut.start ≤ duration → cut.finish duration ≤ duration) := by
  simp only [Cut.finish]
  omega

/-- `grid_of`: the columns and the rows of the slides on a page. -/
def gridOf (count : Nat) (isWide : Bool) : Nat × Nat :=
  let (short, long) := match count with
    | 0 | 1 => (1, 1)
    | 2 => (1, 2)
    | 3 => (1, 3)
    | 4 => (2, 2)
    | 5 | 6 => (2, 3)
    | _ => (3, 3)
  if isWide && count != 3 then (long, short) else (short, long)

/-- `print.rs`: a page has a place for each of its slides, up to nine. -/
theorem print_page_has_a_place_for_each_slide :
    ∀ count ∈ List.range 10, ∀ isWide : Bool, count ≤ (gridOf count isWide).1 * (gridOf count isWide).2 := by
  decide

end FerroLean.Src.FerroUIControlsPresentation.Show
