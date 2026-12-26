/-!
  # FerroLean.Src.FerroUIPlatformCore.RefusedCalls

  FerroUI refuses what an object cannot do for an application (`src/FerroUI.Base/refusal.rs`). In the library of a binding of another language a
  refusal does not end the frames of that language: it is kept, and the exported function below which it happened gives it to its caller.

  Calls lie in each other: an application calls FerroUI, that calls a handler of the application, which calls FerroUI again. A refusal has the
  next number of one counter. A call reads the counter before and after its work (`count`); where the two differ it takes what has a later number
  than the first (`take`).
-/

namespace FerroLean.Src.FerroUIPlatformCore.RefusedCalls

/-- What happens in a call, one after the other. -/
inductive Work where
  | done
  /-- Something is refused here, or an exception thrown, and the work goes on. -/
  | fails (next : Work)
  /-- A call of its own, with what happens in it. -/
  | call (body next : Work)

structure State where
  count : Nat := 0
  /-- What nobody has taken, the oldest first. -/
  pending : List Nat := []

def refuse (s : State) : State := { count := s.count + 1, pending := s.pending ++ [s.count + 1] }

/-- What is left when a call ends that began at `before`. -/
def after (before : Nat) (s : State) : State :=
  if s.count = before then s else { s with pending := s.pending.filter (· ≤ before) }

/-- What that call gives to who called. -/
def heard (before : Nat) (s : State) : Option Nat :=
  if s.count = before then none else (s.pending.filter (before < ·)).head?

def run : Work → State → State
  | .done, s => s
  | .fails next, s => run next (refuse s)
  | .call body next, s => run next (after s.count (run body s))

/-- What is refused in the work itself, not in a call below it. -/
def own : Work → State → List Nat
  | .done, _ => []
  | .fails next, s => (s.count + 1) :: own next (refuse s)
  | .call body next, s => own next (after s.count (run body s))

/-- No refusal has a number that is still to come. -/
def Numbered (s : State) : Prop := ∀ n ∈ s.pending, n ≤ s.count

theorem numbered_refuse (s : State) (fine : Numbered s) : Numbered (refuse s) := by
  intro n has
  simp only [refuse, List.mem_append, List.mem_singleton] at has ⊢
  rcases has with old | new
  · have := fine n old; omega
  · omega

theorem count_after (before : Nat) (s : State) : (after before s).count = s.count := by
  simp only [after]; split <;> rfl

/-- All that holds of a work, by one induction: numbers grow, and only what the work itself refused is new. -/
theorem run_adds_its_own : ∀ (w : Work) (s : State), Numbered s →
    s.count ≤ (run w s).count ∧ (run w s).pending = s.pending ++ own w s ∧ (∀ n ∈ own w s, s.count < n ∧ n ≤ (run w s).count)
  | .done, s, _ => by simp [run, own]
  | .fails next, s, fine => by
    have ⟨grows, adds, late⟩ := run_adds_its_own next (refuse s) (numbered_refuse s fine)
    simp only [run, own]
    have one : (refuse s).count = s.count + 1 := rfl
    refine ⟨by omega, by rw [adds]; simp [refuse], ?_⟩
    intro n has
    rcases List.mem_cons.1 has with first | rest
    · subst first; omega
    · have := late n rest; omega
  | .call body next, s, fine => by
    have ⟨growsIn, addsIn, lateIn⟩ := run_adds_its_own body s fine
    have back : (after s.count (run body s)).pending = s.pending := by
      simp only [after]
      split
      · rename_i same
        have none : own body s = [] := by
          cases h : own body s with
          | nil => rfl
          | cons n rest => have := lateIn n (by simp [h]); omega
        simp [addsIn, none]
      · simp only [addsIn, List.filter_append]
        have kept : s.pending.filter (· ≤ s.count) = s.pending := List.filter_eq_self.2 (fun n has => by simpa using fine n has)
        have gone : (own body s).filter (· ≤ s.count) = [] := List.filter_eq_nil_iff.2 (fun n has => by have := lateIn n has; simp; omega)
        rw [kept, gone, List.append_nil]
    have fineAfter : Numbered (after s.count (run body s)) := by
      intro n has
      rw [back] at has
      rw [count_after]
      have := fine n has; omega
    have ⟨grows, adds, late⟩ := run_adds_its_own next _ fineAfter
    rw [count_after] at grows late
    simp only [run, own]
    refine ⟨by omega, by rw [adds, back], ?_⟩
    intro n has
    have := late n has; omega

/-- A call leaves what was refused around it as it was, and takes all of its own: nothing is heard twice, and nothing stays behind. -/
theorem a_call_leaves_the_older_ones (body : Work) (s : State) (fine : Numbered s) : (after s.count (run body s)).pending = s.pending := by
  have ⟨_, adds, _⟩ := run_adds_its_own (.call body .done) s fine
  simpa [run, own] using adds

/-- A call hears the first refusal of its own work: not one of a call around it, and not one a call below it has heard. -/
theorem a_call_hears_its_first (body : Work) (s : State) (fine : Numbered s) : heard s.count (run body s) = (own body s).head? := by
  have ⟨_, adds, late⟩ := run_adds_its_own body s fine
  simp only [heard]
  split
  · rename_i same
    cases h : own body s with
    | nil => rfl
    | cons n rest => have := late n (by simp [h]); omega
  · simp only [adds, List.filter_append]
    have none : s.pending.filter (s.count < ·) = [] := List.filter_eq_nil_iff.2 (fun n has => by have := fine n has; simp; omega)
    have all : (own body s).filter (s.count < ·) = own body s := List.filter_eq_self.2 (fun n has => by have := late n has; simp; omega)
    rw [none, all, List.nil_append]

/-- The list has room for 64: one more takes the place of the last. The newest is always in it, so a call in which something was refused hears one. -/
def keep (room : Nat) (pending : List Nat) (n : Nat) : List Nat := (if pending.length = room then pending.dropLast else pending) ++ [n]

theorem the_newest_is_kept (room : Nat) (pending : List Nat) (n : Nat) : (keep room pending n).getLast? = some n := by simp [keep]

theorem a_full_list_stays_as_long (room : Nat) (pending : List Nat) (n : Nat) (some : 0 < room) (fits : pending.length ≤ room) :
    (keep room pending n).length ≤ room := by
  simp only [keep]
  split
  · rename_i full
    simp only [List.length_append, List.length_dropLast, List.length_singleton]; omega
  · simp only [List.length_append, List.length_singleton]; omega

/-- Counterexample: with the question whether anything is refused, instead of the number, a call hears what was refused before it began. -/
theorem a_mark_is_heard_by_the_wrong_call :
    let s := run (.fails .done) {}
    s.pending.head? = some 1 ∧ heard s.count (run .done s) = none := by decide

end FerroLean.Src.FerroUIPlatformCore.RefusedCalls
