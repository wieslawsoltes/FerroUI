/-!
  # FerroLean.Src.Dock.FerroDockControlsDeferredContentControl.Root
-/

namespace FerroLean.Src.Dock.FerroDockControlsDeferredContentControl.Root

-- 8. src/Dock/FerroDock.Controls.DeferredContentControl (`timeline_queue.rs:L106-219`)
def deferredBatchSize (maxPerPass : Int) (dueLen : Nat) : Nat :=
  min (Int.toNat (max 1 maxPerPass)) dueLen

theorem dock_deferred_batch_size_bounded (maxPerPass : Int) (dueLen : Nat) (hdue : 0 < dueLen) :
    1 ≤ deferredBatchSize maxPerPass dueLen ∧
    deferredBatchSize maxPerPass dueLen ≤ dueLen := by
  unfold deferredBatchSize
  omega

end FerroLean.Src.Dock.FerroDockControlsDeferredContentControl.Root
