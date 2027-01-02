/-!
  # FerroLean.Src.Browser.FerroUIBrowser.MediaFrames

  `webapp/modules/ferroui/rendering/sharedGlFrames.ts`:

  - `hasAlpha`: whether the pictures of a video let through what is behind them.
  - `writeImage`: a picture is uploaded with premultiplied colors, as the scene is drawn.
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.MediaFrames

/-- One channel of an 8-bit color, multiplied by its alpha. -/
def premultiplied (color alpha : Nat) : Nat := color * alpha / 255

/-- The channel that is seen where a premultiplied picture lies over a scene. -/
def over (source alpha scene : Nat) : Nat := source + scene * (255 - alpha) / 255

/-- A premultiplied picture over a scene is a color again. Where the picture is opaque it alone is
    seen, and where it is empty the scene is, unchanged. -/
theorem ts_see_through_frame_over_scene (color alpha scene : Nat)
    (hc : color ≤ 255) (ha : alpha ≤ 255) (hs : scene ≤ 255) :
    premultiplied color alpha ≤ alpha ∧
    over (premultiplied color alpha) alpha scene ≤ 255 ∧
    over (premultiplied color 255) 255 scene = color ∧
    over (premultiplied color 0) 0 scene = scene := by
  have h1 : color * alpha / 255 ≤ alpha :=
    Nat.div_le_of_le_mul (Nat.mul_le_mul_right alpha hc)
  have h2 : scene * (255 - alpha) / 255 ≤ 255 - alpha :=
    Nat.div_le_of_le_mul (Nat.mul_le_mul_right (255 - alpha) hs)
  refine ⟨h1, ?_, ?_, ?_⟩
  · unfold over premultiplied; omega
  · unfold over premultiplied; omega
  · unfold over premultiplied; omega

end FerroLean.Src.Browser.FerroUIBrowser.MediaFrames
