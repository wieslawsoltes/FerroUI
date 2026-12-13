/-!
  # FerroLean.Src.FerroUI.Controls.PullToRefresh
-/

namespace FerroLean.Controls.PullToRefresh

inductive RefreshState | idle | peeking | interacting | pending | refreshing
  deriving DecidableEq, Repr

def onRelease : RefreshState → RefreshState
  | .pending | .refreshing => .refreshing
  | _ => .idle

theorem refresh_visualizer_fsm_refreshing_absorbing_and_release (s : RefreshState) :
    onRelease .refreshing = .refreshing ∧
    onRelease .pending = .refreshing ∧
    (s ≠ .pending → s ≠ .refreshing → onRelease s = .idle) := by
  cases s <;> decide

end FerroLean.Controls.PullToRefresh
