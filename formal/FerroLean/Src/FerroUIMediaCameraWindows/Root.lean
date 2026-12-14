/-!
  # FerroLean.Src.FerroUIMediaCameraWindows.Root
-/

namespace FerroLean.Src.FerroUIMediaCameraWindows.Root

-- 10. src/FerroUI.Media.Camera.Windows (`lib.rs:L200-214`)
def winCamFpsRationalOk (num den : Nat) : Bool := (num != 0) && (den != 0)

theorem media_camera_windows_rational_fps_nonzero_den (n d : Nat)
    (h : winCamFpsRationalOk n d = true) :
    1 ≤ n ∧ 1 ≤ d := by
  unfold winCamFpsRationalOk at h
  simp only [Bool.and_eq_true, bne_iff_ne] at h
  omega

end FerroLean.Src.FerroUIMediaCameraWindows.Root
