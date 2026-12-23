/-!
  # FerroLean.Src.FerroUIMediaVideoControls.Root
-/

namespace FerroLean.Src.FerroUIMediaVideoControls.Root

/-- `MediaTransportControls` skip seek clamping stays strictly inside `[0, duration]`. -/
def mediaSkipClamp (pos delta duration : Int) : Int :=
  max 0 (min (pos + delta) (max 0 duration))

theorem media_seek_skip_in_bounds (pos delta duration : Int) (hDur : 0 ≤ duration) :
    let t := mediaSkipClamp pos delta duration
    0 ≤ t ∧ t ≤ duration := by
  unfold mediaSkipClamp
  omega

end FerroLean.Src.FerroUIMediaVideoControls.Root
