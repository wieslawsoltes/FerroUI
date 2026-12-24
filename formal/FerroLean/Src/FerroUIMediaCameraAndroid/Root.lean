import FerroLean.Core.Models.UnicodeBidiAndBreaking

/-!
  # FerroLean.Src.FerroUIMediaCameraAndroid.Root
-/

namespace FerroLean.Src.FerroUIMediaCameraAndroid.Root
open FerroLean.Core.Models.UnicodeBidiAndBreaking

-- 5. src/FerroUI.Media.Camera.Android (`lib.rs:L333-367`)
def maxAndroidPhotoBytes : Int := 64 * 1024 * 1024

def androidPhotoLenOk (len : Int) : Bool := decide (0 < len) && decide (len ≤ maxAndroidPhotoBytes)

theorem media_camera_android_photo_len_positive_and_64mib_bounded (len : Int)
    (h : androidPhotoLenOk len = true) :
    0 < len ∧ len ≤ 64 * 1024 * 1024 := by
  unfold androidPhotoLenOk maxAndroidPhotoBytes at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  exact h

end FerroLean.Src.FerroUIMediaCameraAndroid.Root
