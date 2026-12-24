/-!
  # FerroLean.Src.FerroUIOspreyNative.Root
-/

namespace FerroLean.Src.FerroUIOspreyNative.Root

/-- `OspreyNative::Placement::of` zoom cap: scale never exceeds positive `zoom` or `wholeFit`. -/
def ospreyEffectiveScale (wholeFit zoom : Nat) : Nat :=
  if zoom > 0 then min wholeFit zoom else wholeFit

theorem osprey_placement_respects_zoom_cap (wholeFit zoom : Nat) (hZ : zoom > 0) :
    ospreyEffectiveScale wholeFit zoom ≤ zoom ∧ ospreyEffectiveScale wholeFit zoom ≤ wholeFit := by
  unfold ospreyEffectiveScale
  simp only [hZ, ↓reduceIte]
  omega

end FerroLean.Src.FerroUIOspreyNative.Root
