/-!
  # FerroLean.Src.FerroUIMediaCameraBrowser.Root
-/

namespace FerroLean.Src.FerroUIMediaCameraBrowser.Root

-- 7. src/FerroUI.Media.Camera.Browser (`lib.rs:L271-288`)
def browserCamSettingsOk (w h fps : Int) : Bool :=
  decide (0 < w) && decide (0 < h) && decide (0 < fps)

theorem media_camera_browser_settings_strictly_positive (w h fps : Int) :
    browserCamSettingsOk w h fps = true ↔ 0 < w ∧ 0 < h ∧ 0 < fps := by
  unfold browserCamSettingsOk
  simp [and_assoc]

end FerroLean.Src.FerroUIMediaCameraBrowser.Root
