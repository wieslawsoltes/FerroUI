/-!
  # FerroLean.Components.FerroRibbon.FerroRibbon.Primitives
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.Primitives

def clampPopupAxis (o s w : Int) : Int :=
  if o + s > w - 4 then max 4 (w - s - 4) else o

theorem ribbon_popup_placement_stays_inside_4px_margins (ox oy sw sh ww wh : Int)
    (hox : 4 ≤ ox) (hoy : 4 ≤ oy) (hfw : sw + 8 ≤ ww) (hfh : sh + 8 ≤ wh) :
    let x := clampPopupAxis ox sw ww
    let y := clampPopupAxis oy sh wh
    4 ≤ x ∧ x + sw ≤ ww - 4 ∧ 4 ≤ y ∧ y + sh ≤ wh - 4 := by
  dsimp only [clampPopupAxis]
  split <;> split <;> omega

end FerroLean.Components.FerroRibbon.FerroRibbon.Primitives
