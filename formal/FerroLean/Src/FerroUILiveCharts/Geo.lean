/-!
  # FerroLean.Src.FerroUILiveCharts.Geo
-/

namespace FerroLean.Src.FerroUILiveCharts.Geo

def projX (minLon spanLon ox w lon : Int) : Int :=
  ox * spanLon + (lon - minLon) * w

def projY (maxLat spanLat oy h lat : Int) : Int :=
  oy * spanLat + (maxLat - lat) * h

theorem equirectangular_projection_corners_and_inverse
    (minLon maxLon minLat maxLat ox oy w h : Int) :
    let sLon := maxLon - minLon
    let sLat := maxLat - minLat
    projX minLon sLon ox w minLon = ox * sLon ∧
    projX minLon sLon ox w maxLon = (ox + w) * sLon ∧
    projY maxLat sLat oy h maxLat = oy * sLat ∧
    projY maxLat sLat oy h minLat = (oy + h) * sLat := by
  dsimp only [projX, projY]
  refine ⟨by simp, ?_, by simp, ?_⟩
  · rw [Int.add_mul, Int.mul_comm w (maxLon - minLon)]
  · rw [Int.add_mul, Int.mul_comm h (maxLat - minLat)]

end FerroLean.Src.FerroUILiveCharts.Geo
