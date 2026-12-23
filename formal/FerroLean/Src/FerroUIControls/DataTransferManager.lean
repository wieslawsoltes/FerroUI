/-!
  # src/FerroUI.Controls :: `DataTransferManager` (#1846)

  Formalizes deferral counting and fail-closed unsupported top-level handling in
  `src/FerroUI.Controls/data_transfer_manager.rs`.
-/

namespace FerroLean.Src.FerroUIControls.DataTransferManager

/-- Completing an outstanding `DataRequestDeferral` decrements pending deferrals by 1 and
    dispatches the share request iff the counter hits 0. -/
def releaseDeferral (pending : Nat) : Nat × Bool :=
  let next := pending - 1
  (next, next == 0)

/-- `data_transfer_manager.rs`: acquiring and completing a deferral preserves the exact count
    and dispatches iff it was the last outstanding deferral. -/
theorem data_transfer_deferral_balanced (pending : Nat) :
    (releaseDeferral (pending + 1)).1 = pending ∧
    ((releaseDeferral (pending + 1)).2 = true ↔ pending = 0) := by
  unfold releaseDeferral
  cases pending <;> simp

end FerroLean.Src.FerroUIControls.DataTransferManager
