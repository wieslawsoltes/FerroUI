/-!
  # FerroLean.Src.FerroUINative.NativeViewsBelow

  Native views below the view of a top-level on macOS (#2672).

  `a_pixel_comes_back_from_its_point`: `point_rectangles` (`src/FerroUI.Native/overlay_surface_provider.rs`). The
  region comes in pixels and goes to AppKit in points, by a scale that is always above zero.

  `the_last_word_reaches_the_native_side`: `set_below_surface` (`src/FerroUI.Native/native_control_host_impl.rs`).
-/

namespace FerroLean.Src.FerroUINative.NativeViewsBelow

/-- The scale the rectangles are divided by. -/
def usable (scale : Rat) : Rat := if 0 < scale then scale else 1

theorem a_pixel_comes_back_from_its_point (scale pixel : Rat) :
    0 < usable scale ∧ pixel / usable scale * usable scale = pixel := by
  have above : 0 < usable scale := by
    unfold usable
    split
    · assumption
    · decide
  refine ⟨above, Rat.div_mul_cancel ?_⟩
  intro zero
  rw [zero] at above
  exact absurd above (by decide)

/-- The native side keeps the place it was told last, which counts when the control is shown next. -/
def told (place : Bool) (words : List Bool) : Bool := words.foldl (fun _ word => word) place

theorem the_last_word_reaches_the_native_side (place last : Bool) (words : List Bool) :
    told place (words ++ [last]) = last := by
  simp [told]

end FerroLean.Src.FerroUINative.NativeViewsBelow
