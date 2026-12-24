/-!
  # FerroLean.Src.FerroUIMediaVideoAndroid.Root
-/

namespace FerroLean.Src.FerroUIMediaVideoAndroid.Root

-- 17. src/FerroUI.Media.Video.Android (`lib.rs:L269-278`)
def androidVideoDeliver (reqSeek completedSeek : Nat) : Bool :=
  decide (reqSeek ≤ completedSeek)

theorem media_video_android_seek_fence_blocks_stale (req done : Nat)
    (h : done < req) :
    androidVideoDeliver req done = false := by
  unfold androidVideoDeliver
  simp only [decide_eq_false_iff_not]; omega

end FerroLean.Src.FerroUIMediaVideoAndroid.Root
