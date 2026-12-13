/-!
  # FerroLean.Src.FerroUI.Svg
-/

namespace FerroLean.Graphics

/-- `Svg` `view_transform`: uniform `meet` uses `min(sx, sy)` (`≤` both), `slice` uses `max(sx, sy)` (`≥` both). -/
theorem svg_meet_le_slice (sx sy : Int) :
    min sx sy ≤ sx ∧ min sx sy ≤ sy ∧ sx ≤ max sx sy ∧ sy ≤ max sx sy := by
  omega

end FerroLean.Graphics

namespace FerroLean.Text

/-- `Svg/text_layout.rs:127` chunk width excludes `runs[start].dx`, so `text-anchor="end"`
    shifts by `-chunkWidth` and preserves `runs[start].dx` on the anchor position. -/
def svgAnchoredStart (x firstDx chunkWidth : Int) : Int :=
  x + firstDx - chunkWidth

theorem svg_end_anchor_preserves_first_dx (x firstDx chunkWidth : Int) :
    svgAnchoredStart x firstDx chunkWidth - svgAnchoredStart x 0 chunkWidth = firstDx := by
  unfold svgAnchoredStart
  omega

end FerroLean.Text
