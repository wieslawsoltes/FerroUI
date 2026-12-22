/-!
  # FerroLean.Bindings.Avalonia.ElementsThatLeft

  FerroUI counts the elements that are in no tree any more and may wait for the collector of .NET (`LEFT` in `records.rs`), so that the collector
  knows what their memory is worth (`FerroElements.Weigh`). Each has a mark in its record. Two threads take marks away: the UI thread, when the
  element is in a tree again or its record is given back, and the one of the finalizers, when the object of .NET is gone. That one counts all it took
  in a look together, or one by one (`ferro_avalonia_elements_looked`).

  Whoever takes the mark counts it down, and taking it is one step of the processor (`swap`, `Interlocked.Exchange`). Then the count is the number
  of the marks after every sequence of steps of both threads.
-/

namespace FerroLean.Bindings.Avalonia.ElementsThatLeft

structure State where
  /-- The records with the mark, each once. -/
  marked : List Nat := []
  count : Int := 0
  /-- What the look took and has not counted yet. -/
  taken : Nat := 0
  /-- Marks the look saw, for one that sees first and takes later. -/
  saw : List Nat := []
  deriving DecidableEq, Repr

inductive Step where
  /-- The element leaves its tree: `Record::leave`. -/
  | leave (r : Nat)
  /-- It is in a tree again: `Record::unleave`. -/
  | back (r : Nat)
  /-- Its record is given back: `take_record`. -/
  | release (r : Nat)
  /-- The look sees the mark. -/
  | sees (r : Nat)
  /-- The look takes the mark it saw. -/
  | takes (r : Nat)
  /-- The look counts what it took. -/
  | counts

/-- `swaps`: the look takes a mark only if it is there still. `releases`: a record that is given back counts its mark. -/
def step (swaps releases : Bool) (s : State) : Step → State
  | .leave r => if r ∈ s.marked then s else { s with marked := r :: s.marked, count := s.count + 1 }
  | .back r => if r ∈ s.marked then { s with marked := s.marked.erase r, count := s.count - 1 } else s
  | .release r => if r ∈ s.marked then { s with marked := s.marked.erase r, count := if releases then s.count - 1 else s.count } else s
  | .sees r => if r ∈ s.marked then { s with saw := r :: s.saw } else s
  | .takes r =>
    if r ∈ s.saw then
      let s := { s with saw := s.saw.erase r }
      if r ∈ s.marked then { s with marked := s.marked.erase r, taken := s.taken + 1 }
      else if swaps then s else { s with taken := s.taken + 1 }
    else s
  | .counts => { s with count := s.count - s.taken, taken := 0 }

def run (swaps releases : Bool) (steps : List Step) : State := steps.foldl (step swaps releases) {}

/-- The count is the marks and what a look has still to count. -/
def Right (s : State) : Prop := s.count = s.marked.length + s.taken

theorem step_is_right (s : State) (h : Right s) (a : Step) : Right (step true true s a) := by
  have fewer : ∀ r, r ∈ s.marked → (s.marked.erase r).length + 1 = s.marked.length := by
    intro r has
    have := List.length_erase_of_mem has
    have := List.length_pos_of_mem has
    omega
  unfold Right at h ⊢
  cases a with
  | leave r =>
    simp only [step]; split
    · exact h
    · simp only [List.length_cons]; omega
  | back r =>
    simp only [step]; split
    · rename_i has; have := fewer r has; simp only; omega
    · exact h
  | release r =>
    simp only [step, ite_true]; split
    · rename_i has; have := fewer r has; simp only; omega
    · exact h
  | sees r => simp only [step]; split <;> exact h
  | takes r =>
    simp only [step, ite_true]; split
    · split
      · rename_i has; have := fewer r has; simp only; omega
      · exact h
    · exact h
  | counts => simp only [step]; omega

theorem always_right (steps : List Step) : Right (run true true steps) := by
  suffices ∀ s, Right s → Right (steps.foldl (step true true) s) from this {} (by simp [Right])
  induction steps with
  | nil => exact fun _ h => h
  | cons a rest ih => exact fun s h => ih _ (step_is_right s h a)

/-- When a look has counted, the count is the number of the elements that left, whatever both threads did. -/
theorem the_count_is_the_number_of_marks (steps : List Step) :
    (run true true (steps ++ [.counts])).count = (run true true (steps ++ [.counts])).marked.length := by
  have h := always_right (steps ++ [.counts])
  have none : (run true true (steps ++ [.counts])).taken = 0 := by simp [run, List.foldl_append, step]
  unfold Right at h
  rw [none] at h
  simpa using h

/-- It is never below zero, so the collector is never told to forget more than it was told. -/
theorem the_count_is_never_negative (steps : List Step) : 0 ≤ (run true true steps).count := by
  have h := always_right steps
  unfold Right at h
  omega

/-- Counterexample: a look that sees the mark and then writes it. The element came back in between, and is counted down twice. -/
theorem a_mark_seen_is_not_a_mark_taken : (run false true [.leave 1, .sees 1, .back 1, .takes 1, .counts]).count = -1 := by decide

/-- Counterexample: an element is released at once after it left. If its record only clears the mark, it is counted forever. -/
theorem a_release_that_counts_nothing_leaves_one : (run true false [.leave 1, .release 1, .counts]).count = 1 := by decide

end FerroLean.Bindings.Avalonia.ElementsThatLeft
