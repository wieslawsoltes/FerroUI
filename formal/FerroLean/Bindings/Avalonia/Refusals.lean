/-!
  # FerroLean.Bindings.Avalonia.Refusals

  FerroUI refuses what an object cannot do for an application, and code of .NET throws, while calls lie in each other: .NET calls FerroUI, that calls
  a handler of .NET, which calls FerroUI again. Neither may end the frames of the other side, so both are kept until the call returns.

  * A refusal has the next number of one counter (`refusal.rs`). A call reads the counter before and after its work; where the two differ it takes
    what has a later number than the first (`failed` in `error.rs`).
  * An exception is kept with the number of the calls around it (`Failed` in `FerroElementBridge.cs`). The call that ends takes the one with its own
    number (`Leave`).
-/

namespace FerroLean.Bindings.Avalonia.Refusals

/-- What happens in a call, one after the other. -/
inductive Work where
  | done
  /-- Something is refused or thrown here, and the work goes on. -/
  | fails (next : Work)
  /-- A call of its own, with what happens in it. -/
  | call (body next : Work)

/-! ## Refusals of FerroUI -/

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

/-! ## Exceptions of .NET -/

structure Calls where
  depth : Nat := 0
  /-- The number of the calls around each exception, the last first. -/
  thrown : List Nat := []
  /-- The calls that threw one, the last first. -/
  gave : List Nat := []

/-- Code of .NET threw below `depth` calls. The first of a call stays. -/
def throws (s : Calls) : Calls := match s.thrown with
  | top :: _ => if top < s.depth then { s with thrown := s.depth :: s.thrown } else s
  | [] => { s with thrown := [s.depth] }

/-- A call ends, and throws what has its number. -/
def leave (s : Calls) : Calls := match s.thrown with
  | top :: rest => if s.depth ≤ top then { depth := s.depth - 1, thrown := rest, gave := s.depth :: s.gave } else { s with depth := s.depth - 1 }
  | [] => { s with depth := s.depth - 1 }

def runs : Work → Calls → Calls
  | .done, s => s
  | .fails next, s => runs next (throws s)
  | .call body next, s => runs next (leave (runs body { s with depth := s.depth + 1 }))

/-- Whether code of .NET threw in the work itself. -/
def failsHere : Work → Bool
  | .done => false
  | .fails _ => true
  | .call _ next => failsHere next

/-- The exceptions of the calls around this one are below its own. -/
def Below (d : Nat) : List Nat → Prop
  | [] => True
  | top :: _ => top < d

/-- What a call finds when its work is done: those around it as they were, with its own above them if there is one. -/
theorem a_work_keeps_the_others : ∀ (w : Work) (s : Calls) (old : List Nat), Below s.depth old → (s.thrown = old ∨ s.thrown = s.depth :: old) →
    (runs w s).depth = s.depth ∧
      (runs w s).thrown = (if failsHere w ∨ s.thrown = s.depth :: old then s.depth :: old else old)
  | .done, s, old, below, has => by
    have differs : old ≠ s.depth :: old := fun same => by have := congrArg List.length same; simp at this
    rcases has with is | is <;> simp [runs, failsHere, is, differs]
  | .fails next, s, old, below, has => by
    have now : (throws s).depth = s.depth ∧ (throws s).thrown = s.depth :: old := by
      rcases has with is | is
      · cases old with
        | nil => simp [throws, is]
        | cons top rest => simp only [Below] at below; simp [throws, is, below]
      · simp [throws, is]
    have ⟨same, after⟩ := a_work_keeps_the_others next (throws s) old (by rw [now.1]; exact below) (.inr (by rw [now.1, now.2]))
    simp only [runs, failsHere]
    refine ⟨by rw [same, now.1], ?_⟩
    rw [after, now.1, now.2]; simp
  | .call body next, s, old, below, has => by
    have inner : Below (s.depth + 1) s.thrown := by
      rcases has with is | is
      · rw [is]; cases old with
        | nil => trivial
        | cons top rest => simp only [Below] at below ⊢; omega
      · rw [is]; simp [Below]
    have ⟨sameIn, afterIn⟩ := a_work_keeps_the_others body { s with depth := s.depth + 1 } s.thrown inner (.inl rfl)
    have left : (leave (runs body { s with depth := s.depth + 1 })).depth = s.depth ∧ (leave (runs body { s with depth := s.depth + 1 })).thrown = s.thrown := by
      by_cases own : failsHere body = true
      · have is : (runs body { s with depth := s.depth + 1 }).thrown = (s.depth + 1) :: s.thrown := by rw [afterIn]; simp [own]
        simp only [leave, is, sameIn]; simp
      · have is : (runs body { s with depth := s.depth + 1 }).thrown = s.thrown := by
          rw [afterIn]
          have differs : s.thrown ≠ (s.depth + 1) :: s.thrown := fun same => by have := congrArg List.length same; simp at this
          simp [own, differs]
        simp only [leave, is, sameIn]
        cases h : s.thrown with
        | nil => simp
        | cons top rest =>
          rw [h] at inner; simp only [Below] at inner
          have : ¬ s.depth + 1 ≤ top := by omega
          simp [this]
    have ⟨same, after⟩ := a_work_keeps_the_others next (leave (runs body { s with depth := s.depth + 1 })) old (by rw [left.1]; exact below) (by rw [left.1, left.2]; exact has)
    refine ⟨by simp only [runs]; rw [same, left.1], ?_⟩
    change (runs next (leave (runs body { s with depth := s.depth + 1 }))).thrown = if failsHere next = true ∨ s.thrown = s.depth :: old then s.depth :: old else old
    rw [after, left.1, left.2]

/-- A call throws exactly where code of .NET threw in its own work, and what is kept for the calls around it stays. -/
theorem a_call_throws_its_own (body : Work) (s : Calls) (below : Below (s.depth + 1) s.thrown) :
    let ends := runs body { s with depth := s.depth + 1 }
    (leave ends).thrown = s.thrown ∧ (leave ends).gave = (if failsHere body then [s.depth + 1] else []) ++ ends.gave := by
  have ⟨same, after⟩ := a_work_keeps_the_others body { s with depth := s.depth + 1 } s.thrown below (.inl rfl)
  by_cases own : failsHere body = true
  · have is : (runs body { s with depth := s.depth + 1 }).thrown = (s.depth + 1) :: s.thrown := by rw [after]; simp [own]
    simp only [leave, is, same]; simp [own]
  · have is : (runs body { s with depth := s.depth + 1 }).thrown = s.thrown := by
      rw [after]
      have differs : s.thrown ≠ (s.depth + 1) :: s.thrown := fun same => by have := congrArg List.length same; simp at this
      simp [own, differs]
    simp only [leave, is, same]
    cases h : s.thrown with
    | nil => simp [own]
    | cons top rest =>
      rw [h] at below; simp only [Below] at below
      have : ¬ s.depth + 1 ≤ top := by omega
      simp [this, own]

/-- Counterexample: with one place for an exception and the outermost call as the one that throws it, a handler that catches what its own call threw
catches nothing, and the program goes on behind a call that failed. -/
theorem one_place_is_thrown_too_late :
    let s := runs (.call (.call (.fails .done) .done) .done) {}
    s.gave = [2] ∧ s.thrown = [] := by decide

end FerroLean.Bindings.Avalonia.Refusals
