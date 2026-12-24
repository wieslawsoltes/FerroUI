/-!
  # FerroLean.Src.FerroUIMediaCameraLinux.Root
-/

namespace FerroLean.Src.FerroUIMediaCameraLinux.Root

-- 9. src/FerroUI.Media.Camera.Linux (`lib.rs:L131-142`)
def linuxCamFpsQuantOk (n maxU32 : Int) : Bool :=
  decide (1 ≤ n) && decide (n ≤ maxU32)

theorem media_camera_linux_fps_quant_positive_and_u32_safe (n maxU32 : Int)
    (h : linuxCamFpsQuantOk n maxU32 = true) :
    1 ≤ n ∧ n ≤ maxU32 := by
  unfold linuxCamFpsQuantOk at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  exact h

end FerroLean.Src.FerroUIMediaCameraLinux.Root
