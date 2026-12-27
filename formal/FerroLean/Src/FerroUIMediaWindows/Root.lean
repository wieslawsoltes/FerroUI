/-!
  # FerroLean.Src.FerroUIMediaWindows.Root
-/

namespace FerroLean.Src.FerroUIMediaWindows.Root

-- 22. src/FerroUI.Media.Windows (`lib.rs:L147-208`)
def winStreamQueueAdmit (frameEpoch activeEpoch : Nat) : Bool := frameEpoch == activeEpoch

theorem media_windows_epoch_retire_rejects_stale (fe ae : Nat) :
    winStreamQueueAdmit fe ae = true ↔ fe = ae := by
  unfold winStreamQueueAdmit; simp

/-- Classifies a Media Foundation zero-copy ProGPU video surface as HDR10 when its format
    is P010 or its color transfer is BT.2020 ST.2084 PQ. -/
def isWindowsVideoHdr10 (isP010 isBt2020Pq : Bool) : Bool :=
  isP010 || isBt2020Pq

/-- **Media Foundation P010 HDR10 Surface Law (`src/FerroUI.Media.Windows/lib.rs`)**:
    Any P010 surface is HDR10, and an NV12 SDR BT.709 surface is never misclassified as HDR10. -/
theorem media_windows_p010_hdr10_classification (isP010 isBt2020Pq : Bool) :
    isWindowsVideoHdr10 true isBt2020Pq = true ∧
    isWindowsVideoHdr10 false false = false ∧
    (isWindowsVideoHdr10 isP010 isBt2020Pq = true ↔ isP010 = true ∨ isBt2020Pq = true) := by
  unfold isWindowsVideoHdr10
  cases isP010 <;> cases isBt2020Pq <;> simp

end FerroLean.Src.FerroUIMediaWindows.Root
