/-!
  # FerroLean.Src.FerroUIControlsRepeater.Layouts
-/

namespace FerroLean.Src.FerroUIControlsRepeater.Layouts

def toRect (horiz : Bool) (mi ma mis mas : Int) : Int × Int × Int × Int :=
  if horiz then (ma, mi, mas, mis) else (mi, ma, mis, mas)

def fromRect (horiz : Bool) (r : Int × Int × Int × Int) : Int × Int × Int × Int :=
  if horiz then (r.2.1, r.1, r.2.2.2, r.2.2.1) else r

theorem orientation_rect_isomorphism_and_endpoints (h : Bool) (mi ma mis mas : Int) :
    fromRect h (toRect h mi ma mis mas) = (mi, ma, mis, mas) := by
  cases h <;> rfl

end FerroLean.Src.FerroUIControlsRepeater.Layouts
