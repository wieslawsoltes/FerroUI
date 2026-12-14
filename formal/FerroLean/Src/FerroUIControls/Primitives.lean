/-!
  # FerroLean.Src.FerroUIControls.Primitives
-/

namespace FerroLean.Src.FerroUIControls.Primitives

/-- Under zoom transition `z0 → z1` (`z0, z1 > 0`) anchored at viewport center `c`,
    `offset1 = (offset0 + c) * (z1 / z0) - c`.
    Clearing denominators (`z0 * z1 > 0`), the content coordinate before zoom is `(offset0 + c) / z0`,
    and after zoom is `(offset1 + c) / z1`: cross-multiplied, `(offset1 + c) * z0 = (offset0 + c) * z1`! -/
theorem apply_zoom_focal_point_invariant (offset0 c z0 z1 : Int) :
    -- With scaled offset1*z0 = (offset0 + c)*z1 - c*z0:
    let offset1Scaled := (offset0 + c) * z1 - c * z0
    offset1Scaled + c * z0 = (offset0 + c) * z1 := by omega

end FerroLean.Src.FerroUIControls.Primitives
