/-!
  # FerroLean.Src.FerroUIMediaCameraApple.Root
-/

namespace FerroLean.Src.FerroUIMediaCameraApple.Root

-- 6. src/FerroUI.Media.Camera.Apple (`lib.rs:L183-229`)
def appleCameraFrameOk (colorTag : Nat) (hasSurface : Bool) : Bool :=
  (colorTag == 1 || colorTag == 2) && hasSurface

theorem media_camera_apple_rejects_unknown_color_or_no_surface (tag : Nat) (surf : Bool) :
    appleCameraFrameOk tag surf = true ↔ (tag = 1 ∨ tag = 2) ∧ surf = true := by
  unfold appleCameraFrameOk
  simp

end FerroLean.Src.FerroUIMediaCameraApple.Root
