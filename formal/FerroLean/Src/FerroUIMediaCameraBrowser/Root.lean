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

/-! ## The size of a sample

  `camera.js` (`BrowserCamera.sample`): a browser crops and scales the picture of a camera to the size
  that was asked for, and a texture is made for the size that the sample names.
-/

/-- What a sample names as its size, once there was a frame and its picture has a size. -/
def browserCamSampleSize (frames width height : Nat) : Option (Nat × Nat) :=
  if frames = 0 ∨ width = 0 ∨ height = 0 then none else some (width, height)

/-- The upload takes a picture only at the size that was named. -/
def browserCamUploads (named picture : Nat × Nat) : Bool := named == picture

/-- A sample that is given out can be uploaded. One that names the size of the camera cannot, as soon
    as the browser has made the picture another size. -/
theorem media_camera_browser_sample_names_its_picture (frames width height : Nat) (camera : Nat × Nat) :
    (∀ size, browserCamSampleSize frames width height = some size →
      browserCamUploads size (width, height) = true ∧ 0 < size.1 ∧ 0 < size.2) ∧
    (camera ≠ (width, height) → browserCamUploads camera (width, height) = false) := by
  constructor
  · intro size named
    unfold browserCamSampleSize at named
    split at named
    · cases named
    · rename_i has
      simp only [Option.some.injEq] at named
      subst named
      refine ⟨by simp [browserCamUploads], ?_, ?_⟩ <;> simp <;> omega
  · intro other
    simpa [browserCamUploads] using other

end FerroLean.Src.FerroUIMediaCameraBrowser.Root
