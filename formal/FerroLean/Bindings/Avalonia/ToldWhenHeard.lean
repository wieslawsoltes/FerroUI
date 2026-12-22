/-!
  # FerroLean.Bindings.Avalonia.ToldWhenHeard

  What .NET is told only where it takes part: an event from its first handler on (`hear_signal` in `native/src/managed.rs`), and the
  end of an update where something in .NET waits for it (`Record::updates` in `native/src/records.rs`).

  An event of an object was connected when the object was made, and called .NET with each turn. Now the first handler connects it, and
  it stays connected as long as the object lives. For every history of handlers that come and go, the same handlers run in the same
  order, and there is no call before the first.

  An update of a selecting control began and ended with a call each, and .NET counted along: what an application selects meanwhile waits
  for the end. Now FerroUI counts, and .NET has something that waits from where the application first reads or changes the selection.
  FerroUI tells it the end of the outermost update, once, and only then.
-/

namespace FerroLean.Bindings.Avalonia.ToldWhenHeard

/-- What happens to an event of one object. -/
inductive Act where
  | hear (handler : Nat)
  | leave (handler : Nat)
  | raise

/-- The handlers that run, with an event that is connected all the time. -/
def always : List Act → List Nat → List Nat
  | [], _ => []
  | .hear h :: rest, all => always rest (all ++ [h])
  | .leave h :: rest, all => always rest (all.erase h)
  | .raise :: rest, all => all ++ always rest all

/-- Those that run where the first handler connects it. -/
def fromTheFirst : List Act → List Nat → Bool → List Nat
  | [], _, _ => []
  | .hear h :: rest, all, _ => fromTheFirst rest (all ++ [h]) true
  | .leave h :: rest, all, isTold => fromTheFirst rest (all.erase h) isTold
  | .raise :: rest, all, isTold => (if isTold then all else []) ++ fromTheFirst rest all isTold

theorem connected_where_there_are_handlers (acts : List Act) (all : List Nat) (isTold : Bool) (ok : isTold = false → all = []) :
    fromTheFirst acts all isTold = always acts all := by
  induction acts generalizing all isTold with
  | nil => rfl
  | cons act rest ih =>
    cases act with
    | hear h => exact ih (all ++ [h]) true (by simp)
    | leave h => exact ih (all.erase h) isTold (fun no => by simp [ok no])
    | raise =>
      cases isTold with
      | true => simp [fromTheFirst, always, ih all true ok]
      | false =>
        have nobody : all = [] := ok rfl
        subst nobody
        simp [fromTheFirst, always, ih [] false ok]

/-- The same handlers run, in the same order. -/
theorem told_from_the_first_handler (acts : List Act) : fromTheFirst acts [] false = always acts [] :=
  connected_where_there_are_handlers acts [] false (fun _ => rfl)

/-- The calls of .NET. -/
def callbacks : List Act → Bool → Nat
  | [], _ => 0
  | .hear _ :: rest, _ => callbacks rest true
  | .leave _ :: rest, isTold => callbacks rest isTold
  | .raise :: rest, isTold => isTold.toNat + callbacks rest isTold

/-- An event nobody hears calls nobody, however often it is raised. -/
theorem nobody_is_called (n : Nat) : callbacks (List.replicate n .raise) false = 0 := by
  induction n with
  | zero => rfl
  | succ n ih => simp [List.replicate_succ, callbacks, ih]

/-- What happens to a selecting control: FerroUI begins and ends its updates, an application selects and reads. -/
inductive Step where
  | starts
  | ends
  | choose (value : Nat)
  | look

/-- .NET counts along. -/
structure Counting where
  depth : Nat
  waits : Option Nat
  chosen : Nat
  seen : List Nat

def counted : Step → Counting → Counting
  | .starts, s => { s with depth := s.depth + 1 }
  | .ends, s => if s.depth ≤ 1 then { s with depth := 0, waits := none, chosen := s.waits.getD s.chosen } else { s with depth := s.depth - 1 }
  | .choose v, s => if s.depth = 0 then { s with chosen := v } else { s with waits := some v }
  | .look, s => { s with seen := s.waits.getD s.chosen :: s.seen }

/-- FerroUI counts. `state` is what .NET has made for the update, with the value that waits in it. -/
structure Asking where
  depth : Nat
  state : Option (Option Nat)
  chosen : Nat
  seen : List Nat
  calls : Nat

def asked : Step → Asking → Asking
  | .starts, s => { s with depth := s.depth + 1 }
  | .ends, ⟨depth, state, chosen, seen, calls⟩ =>
    if depth ≤ 1 then
      match state with
      | none => ⟨0, none, chosen, seen, calls⟩
      | some waits => ⟨0, none, waits.getD chosen, seen, calls + 1⟩
    else ⟨depth - 1, state, chosen, seen, calls⟩
  | .choose v, s => if s.depth = 0 then { s with chosen := v } else { s with state := some (some v) }
  | .look, ⟨depth, state, chosen, seen, calls⟩ =>
    ⟨depth, if depth = 0 then state else some (state.getD none), chosen, (state.getD none).getD chosen :: seen, calls⟩

/-- What an application can see of it. -/
def Asking.plain (s : Asking) : Counting := ⟨s.depth, s.state.getD none, s.chosen, s.seen⟩

theorem one_step_is_the_same (step : Step) (s : Asking) : (asked step s).plain = counted step s.plain := by
  obtain ⟨depth, state, chosen, seen, calls⟩ := s
  cases step with
  | starts => rfl
  | ends =>
    by_cases last : depth ≤ 1
    · cases state <;> simp [asked, counted, Asking.plain, last]
    · simp [asked, counted, Asking.plain, last]
  | choose v => by_cases outside : depth = 0 <;> simp [asked, counted, Asking.plain, outside]
  | look => by_cases outside : depth = 0 <;> simp [asked, counted, Asking.plain, outside]

def run : List Step → Asking → Asking
  | [], s => s
  | step :: rest, s => run rest (asked step s)

def runCounted : List Step → Counting → Counting
  | [], s => s
  | step :: rest, s => runCounted rest (counted step s)

/-- An application sees and leaves the same, whatever it does and whenever. -/
theorem an_end_told_once_is_enough (steps : List Step) (s : Asking) : (run steps s).plain = runCounted steps s.plain := by
  induction steps generalizing s with
  | nil => rfl
  | cons step rest ih => rw [run, runCounted, ih, one_step_is_the_same]

/-- Updates nobody asks about call nobody. -/
theorem an_update_nobody_asks_about_is_not_told (steps : List Step) (depth chosen calls : Nat) (seen : List Nat)
    (quiet : ∀ step ∈ steps, step = .starts ∨ step = .ends) : (run steps ⟨depth, none, chosen, seen, calls⟩).calls = calls := by
  induction steps generalizing depth with
  | nil => rfl
  | cons step rest ih =>
    have rests : ∀ step ∈ rest, step = .starts ∨ step = .ends := fun one is => quiet one (List.mem_cons_of_mem step is)
    rcases quiet step (List.Mem.head rest) with is | is
    · subst is
      exact ih (depth + 1) rests
    · subst is
      by_cases last : depth ≤ 1
      · have once : asked .ends ⟨depth, none, chosen, seen, calls⟩ = ⟨0, none, chosen, seen, calls⟩ := by simp [asked, last]
        rw [run, once]
        exact ih 0 rests
      · have once : asked .ends ⟨depth, none, chosen, seen, calls⟩ = ⟨depth - 1, none, chosen, seen, calls⟩ := by simp [asked, last]
        rw [run, once]
        exact ih (depth - 1) rests

/-- Without the wait, what an application selects in an update would be there before its end. -/
theorem a_value_waits_for_the_outermost_end :
    ((run [.starts, .starts, .choose 5, .ends, .look] ⟨0, none, 3, [], 0⟩).chosen = 3)
      ∧ (run [.starts, .starts, .choose 5, .ends, .look] ⟨0, none, 3, [], 0⟩).seen = [5]
      ∧ (run [.starts, .starts, .choose 5, .ends, .look, .ends] ⟨0, none, 3, [], 0⟩).chosen = 5
      ∧ (run [.starts, .starts, .choose 5, .ends, .look, .ends] ⟨0, none, 3, [], 0⟩).calls = 1 := by
  refine ⟨rfl, rfl, rfl, rfl⟩

end FerroLean.Bindings.Avalonia.ToldWhenHeard
