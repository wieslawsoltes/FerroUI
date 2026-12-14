/-!
  # FerroLean.Src.FerroUIDesigner.WorkspaceAnimation
-/

namespace FerroLean.Src.FerroUIDesigner.WorkspaceAnimation

structure Route where
  src : Option Nat
  dst : Nat
  deriving DecidableEq

def pruneRoutes (s : Nat) (rs : List Route) : List Route :=
  rs.filter (fun r => decide (r.src ≠ some s) && decide (r.dst ≠ s))

theorem remove_state_preserves_transition_referential_integrity (s : Nat) (rs : List Route) (r : Route) :
    r ∈ pruneRoutes s rs → r.src ≠ some s ∧ r.dst ≠ s := by
  unfold pruneRoutes
  intro h
  simp only [List.mem_filter, Bool.and_eq_true, decide_eq_true_eq] at h
  exact h.2

end FerroLean.Src.FerroUIDesigner.WorkspaceAnimation
