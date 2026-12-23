/-!
  # FerroLean.Src.FerroUIMediaWindows.Root
-/

namespace FerroLean.Src.FerroUIMediaWindows.Root

-- 22. src/FerroUI.Media.Windows (`lib.rs:L147-208`)
def winStreamQueueAdmit (frameEpoch activeEpoch : Nat) : Bool := frameEpoch == activeEpoch

theorem media_windows_epoch_retire_rejects_stale (fe ae : Nat) :
    winStreamQueueAdmit fe ae = true ↔ fe = ae := by
  unfold winStreamQueueAdmit; simp

end FerroLean.Src.FerroUIMediaWindows.Root
