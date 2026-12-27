/-!
# Android Media Zero-Copy AHardwareBuffer Descriptor Proofs (`src/FerroUI.Media.Android`)

Formalizes `AndroidHardwareBufferFrameDescriptor::is_valid_zero_copy`
(`src/FerroUI.Media.Android/lib.rs`):
Zero-copy AHB frame descriptors are valid iff both width and height are strictly positive,
guaranteeing zero-extent frames are rejected without CPU readback.
-/

namespace FerroLean.Src.FerroUIMediaAndroid.AhbZeroCopy

def ahbFrameValidZeroCopy (width height : Nat) : Bool :=
  width > 0 && height > 0

theorem media_android_ahb_frame_valid_iff_positive_extent (w h : Nat) :
    ahbFrameValidZeroCopy w h = true ↔ (w > 0 ∧ h > 0) := by
  unfold ahbFrameValidZeroCopy
  simp [Bool.and_eq_true]

end FerroLean.Src.FerroUIMediaAndroid.AhbZeroCopy
