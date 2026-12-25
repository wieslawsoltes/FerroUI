/-!
  # FerroLean.Bindings.DotNet.TurnsSeen

  What the platform hears of the turns that .NET adds to the queue of FerroUI (`FerroJobs.Place`): it is asked once for a row of them.
-/

namespace FerroLean.Bindings.DotNet.TurnsSeen

/-- What the platform hears of: a turn, which has it asked to call for the jobs unless it is already, and the call. -/
inductive Side where
  | added
  | called

def asks : Bool → List Side → Nat
  | _, [] => 0
  | isAsked, .added :: rest => (if isAsked then 0 else 1) + asks true rest
  | _, .called :: rest => asks false rest

theorem asked_once (n : Nat) : asks true (List.replicate n .added) = 0 := by
  induction n with
  | zero => rfl
  | succ n ih => simp [List.replicate_succ, asks, ih]

/-- However many turns come one after the other, of whichever priorities, they are one call. -/
theorem one_call_for_a_row (n : Nat) : asks false (List.replicate (n + 1) .added) = 1 := by
  simp [List.replicate_succ, asks, asked_once]

end FerroLean.Bindings.DotNet.TurnsSeen
