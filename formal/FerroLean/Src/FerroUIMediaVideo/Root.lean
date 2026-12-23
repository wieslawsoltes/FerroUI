/-!
  # FerroLean.Src.FerroUIMediaVideo.Root
-/

namespace FerroLean.Src.FerroUIMediaVideo.Root

-- 16. src/FerroUI.Media.Video (`player.rs:L409-452`)
def videoVolOk (v100 : Int) : Bool := decide (0 ≤ v100) && decide (v100 ≤ 100)

def videoRateOk (r100 : Int) : Bool := decide (50 ≤ r100) && decide (r100 ≤ 200)

theorem media_video_volume_and_rate_closed_intervals (v r : Int) :
    (videoVolOk v = true ↔ 0 ≤ v ∧ v ≤ 100) ∧
    (videoRateOk r = true ↔ 50 ≤ r ∧ r ≤ 200) := by
  unfold videoVolOk videoRateOk; simp

end FerroLean.Src.FerroUIMediaVideo.Root
