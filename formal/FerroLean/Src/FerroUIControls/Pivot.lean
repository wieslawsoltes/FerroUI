/-!
  # FerroLean.Src.FerroUIControls.Pivot
-/

namespace FerroLean.Src.FerroUIControls.Pivot

def pivotStep (right : Bool) (sw w hdr crv pnl : Int) : Int × Int × Int :=
  if right then (hdr + w, crv + (sw - w), pnl + sw)
  else (hdr - w, crv - (sw - w), pnl - sw)

theorem pivot_curve_parallax_offset_conservation (right : Bool) (sw w hdr crv pnl : Int) :
    let (h', c', p') := pivotStep right sw w hdr crv pnl
    h' + c' - p' = hdr + crv - pnl := by
  unfold pivotStep
  cases right <;> simp <;> omega

end FerroLean.Src.FerroUIControls.Pivot
