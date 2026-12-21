/-!
  # FerroLean.Src.Pretext.FerroUIPretext.Root
-/

namespace FerroLean.Src.Pretext.FerroUIPretext.Root

/-- Correct `slice_shaped_run` origin (`pretext_layout_shaping.rs:441`):
    subtracting `originX = firstGlyphX - firstGlyphXOffset` (and `originY = 0`) preserves
    exact `firstGlyphXOffset` and prevents vertical shifting of the entire sliced line! -/
def pretextSliceOriginX (firstGlyphX firstGlyphXOffset : Int) : Int :=
  firstGlyphX - firstGlyphXOffset

theorem pretext_slice_preserves_first_x_offset (firstX firstXOff : Int) :
    firstX - pretextSliceOriginX firstX firstXOff = firstXOff := by
  unfold pretextSliceOriginX
  omega

end FerroLean.Src.Pretext.FerroUIPretext.Root
