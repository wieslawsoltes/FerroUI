/-!
  # FerroLean.Src.FerroUILiveCharts.VisualStates
-/

namespace FerroLean.Src.FerroUILiveCharts.VisualStates

inductive StateOrigin | theme | user deriving DecidableEq

structure StateEntry where
  origin : StateOrigin
  val : Nat
  deriving DecidableEq

def insertState (prev : Option StateEntry) (next : StateEntry) : Bool × StateEntry :=
  match prev with
  | some p =>
    if p.origin = .user ∧ next.origin = .theme then (false, p) else (true, next)
  | none => (true, next)

theorem visual_state_user_origin_strictly_dominates_theme (u t : Nat) (prev : Option StateEntry) :
    insertState (some ⟨.user, u⟩) ⟨.theme, t⟩ = (false, ⟨.user, u⟩) ∧
    insertState prev ⟨.user, u⟩ = (true, ⟨.user, u⟩) := by
  cases prev with
  | none => simp [insertState]
  | some p => cases p.origin <;> simp [insertState]

end FerroLean.Src.FerroUILiveCharts.VisualStates
