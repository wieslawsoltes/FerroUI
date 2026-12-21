/-!
  # src/Android/FerroUI.Android :: Android Sharesheet (`platform/android_share.rs`, #1847)
-/

namespace FerroLean.Src.Android.FerroUIAndroid.Share

/-- Total attachment count handed to Android `ACTION_SEND` vs `ACTION_SEND_MULTIPLE`. -/
def androidAttachmentCount (hasBitmap : Bool) (fileCount : Nat) : Nat :=
  (if hasBitmap then 1 else 0) + fileCount

/-- `platform/android_share.rs`: `ACTION_SEND_MULTIPLE` is selected iff total attachments > 1. -/
theorem android_share_send_multiple_iff_gt_one (hasBitmap : Bool) (fileCount : Nat) :
    (androidAttachmentCount hasBitmap fileCount > 1) ↔
      (hasBitmap = true ∧ fileCount ≥ 1) ∨ fileCount ≥ 2 := by
  unfold androidAttachmentCount
  cases hasBitmap <;> simp <;> omega

end FerroLean.Src.Android.FerroUIAndroid.Share
