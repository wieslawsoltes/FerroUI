/-!
  # FerroLean.Src.FerroUIMediaVideoWindows.Root
-/

namespace FerroLean.Src.FerroUIMediaVideoWindows.Root

-- 21. src/FerroUI.Media.Video.Windows (`lib.rs:L100-121`)
def winPlayReady (state : Nat) (restartEpoch : Option Nat) (seekDone : Nat) : Bool :=
  (state == 2) && match restartEpoch with | none => true | some ep => decide (ep ≤ seekDone)

theorem media_video_windows_eos_restart_requires_seek_flush (state ep done : Nat)
    (h : winPlayReady state (some ep) done = true) :
    state = 2 ∧ ep ≤ done := by
  unfold winPlayReady at h
  simp only [Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at h
  exact h

end FerroLean.Src.FerroUIMediaVideoWindows.Root
