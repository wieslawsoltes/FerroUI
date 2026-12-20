/-!
  # FerroLean.Bindings.Avalonia.CommandRing

  Writes and operations of a drawing wait as records in a buffer and go with one call (`ferro_avalonia_ring_flush`). The
  records are copied before they run, so what a handler adds meanwhile is of the next batch. Whoever calls FerroUI for
  something else sends the records first (`FlushIfPending`).
-/

namespace FerroLean.Bindings.Avalonia.CommandRing

structure State where
  /-- What FerroUI has done, in order. -/
  done : List Nat := []
  waiting : List Nat := []
  deriving DecidableEq, Repr

inductive Step where
  /-- A write as a record. -/
  | record (n : Nat)
  /-- A call that must find everything written before it. `adds`: what its handlers write as records. -/
  | call (n : Nat) (adds : List Nat)
  /-- The records go. `adds`: what handlers write while they run. -/
  | flush (adds : List Nat)

/-- `sends`: a call sends the records first. -/
def step (sends : Bool) (s : State) : Step → State
  | .record n => { s with waiting := s.waiting ++ [n] }
  | .call n adds => if sends then ⟨s.done ++ s.waiting ++ [n], adds⟩ else ⟨s.done ++ [n], s.waiting ++ adds⟩
  | .flush adds => ⟨s.done ++ s.waiting, adds⟩
def run (sends : Bool) (steps : List Step) : State := steps.foldl (step sends) {}

/-- Everything in the order it was written: what single calls would have done. -/
def written : List Step → List Nat
  | [] => []
  | .record n :: rest => n :: written rest
  | .call n adds :: rest => n :: adds ++ written rest
  | .flush adds :: rest => adds ++ written rest

theorem a_call_that_does_not_send_passes_the_records : (run false [.record 1, .call 2 [], .flush []]).done = [2, 1] := by decide

/-- Nothing is lost, nothing runs twice and nothing passes another, whatever handlers add while a batch runs. -/
theorem records_run_in_the_order_they_were_written (steps : List Step) :
    (run true steps).done ++ (run true steps).waiting = written steps := by
  suffices ∀ s : State, (steps.foldl (step true) s).done ++ (steps.foldl (step true) s).waiting = s.done ++ s.waiting ++ written steps by
    simpa [run] using this {}
  induction steps with
  | nil => intro s; simp [written]
  | cons a rest ih => intro s; rw [List.foldl_cons, ih]; cases a <;> simp [step, written]

/-- When the last records went, FerroUI has done everything. -/
theorem after_a_flush_nothing_waits (steps : List Step) : (run true (steps ++ [.flush []])).done = written steps := by
  have h := records_run_in_the_order_they_were_written (steps ++ [.flush []])
  have all : ∀ l : List Step, written (l ++ [.flush []]) = written l := by
    intro l
    induction l with
    | nil => rfl
    | cons a rest ih => cases a <;> simp [written, ih]
  rw [all] at h
  simpa [run, List.foldl_append, step] using h

end FerroLean.Bindings.Avalonia.CommandRing
