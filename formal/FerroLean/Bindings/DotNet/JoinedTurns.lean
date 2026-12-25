/-!
  # FerroLean.Bindings.DotNet.JoinedTurns

  The jobs of .NET among those of FerroUI (`src/FerroUI.Base/threading/dispatcher_priority_queue.rs`, `FerroJobs.Place`).

  .NET keeps its jobs, and the queue of FerroUI has a turn for each, with its priority. Between two jobs of FerroUI it has only the number of the turns of
  each priority, so that .NET adds one by writing that number and does not call. Which of two turns of different priorities came first is not kept: nobody
  sees it, as a turn keeps its priority. For every history of jobs that come, change their priority and run, the same ones run in the same order as with an
  item for each turn.
-/

namespace FerroLean.Bindings.DotNet.JoinedTurns

/-- How many turns of each priority came one after the other, with no job of FerroUI between. -/
abbrev Row := Nat → Nat

def Row.more (p : Nat) (row : Row) : Row := fun o => if o = p then row o + 1 else row o
def Row.less (p : Nat) (row : Row) : Row := fun o => if o = p then row o - 1 else row o

/-- The queue: the turns before each job of FerroUI, and those after the last one, which another turn joins. -/
inductive Queue where
  | last (row : Row)
  | job (before : Row) (priority id : Nat) (rest : Queue)

def empty : Queue := .last fun _ => 0

/-- One more turn. -/
def post (p : Nat) : Queue → Queue
  | .last row => .last (row.more p)
  | .job row o id rest => .job row o id (post p rest)

/-- A job of FerroUI: the turns after it have numbers of their own. -/
def queued (p id : Nat) : Queue → Queue
  | .last row => .job row p id empty
  | .job row o i rest => .job row o i (queued p id rest)

/-- A job of FerroUI gets another priority, and keeps its place in the order of arrival. -/
def moved (id now : Nat) : Queue → Queue
  | .last row => .last row
  | .job row o i rest => .job row (if i = id then now else o) i (moved id now rest)

/-- The turns from before a job that has run come before those after it. -/
def after (row : Row) : Queue → Queue
  | .last next => .last fun o => row o + next o
  | .job next o id rest => .job (fun o => row o + next o) o id rest

/-- What runs next at a priority, the first of what came: a turn (`none`) or a job of FerroUI. -/
def take (p : Nat) : Queue → Option (Option Nat) × Queue
  | .last row => if row p = 0 then (none, .last row) else (some none, .last (row.less p))
  | .job row o id rest =>
    if row p ≠ 0 then (some none, .job (row.less p) o id rest)
    else if o = p then (some (some id), after row rest)
    else ((take p rest).1, .job row o id (take p rest).2)

/-- With an item for each turn. -/
inductive Item where
  | turn (priority : Nat)
  | job (priority id : Nat)

def Item.moved (id now : Nat) : Item → Item
  | .turn o => .turn o
  | .job o i => .job (if i = id then now else o) i

def takeItem (p : Nat) : List Item → Option (Option Nat) × List Item
  | [] => (none, [])
  | .turn o :: rest => if o = p then (some none, rest) else ((takeItem p rest).1, .turn o :: (takeItem p rest).2)
  | .job o id :: rest => if o = p then (some (some id), rest) else ((takeItem p rest).1, .job o id :: (takeItem p rest).2)

/-- One more turn before all others. -/
def Queue.before (p : Nat) : Queue → Queue
  | .last row => .last (row.more p)
  | .job row o id rest => .job (row.more p) o id rest

/-- The numbers of a list of items. -/
def counted : List Item → Queue
  | [] => empty
  | .turn p :: rest => (counted rest).before p
  | .job p id :: rest => .job (fun _ => 0) p id (counted rest)

theorem more_more (p o : Nat) (row : Row) : (row.more p).more o = (row.more o).more p := by
  funext here
  by_cases isO : here = o
  · subst isO
    by_cases isP : here = p
    · subst isP; rfl
    · simp [Row.more, isP]
  · by_cases isP : here = p
    · subst isP; simp [Row.more, isO]
    · simp [Row.more, isO, isP]

theorem less_more (p : Nat) (row : Row) : (row.more p).less p = row := by
  funext here
  by_cases isP : here = p <;> simp [Row.less, Row.more, isP]

theorem less_more_other (p o : Nat) (other : ¬ o = p) (row : Row) : (row.more o).less p = (row.less p).more o := by
  funext here
  by_cases isP : here = p
  · subst isP
    have isNot : ¬ here = o := fun same => other same.symm
    simp [Row.less, Row.more, isNot]
  · simp [Row.less, Row.more, isP]

theorem post_counted (p : Nat) (q : List Item) : counted (q ++ [.turn p]) = post p (counted q) := by
  induction q with
  | nil => rfl
  | cons item rest ih =>
    cases item with
    | job o id =>
      show Queue.job (fun _ => 0) o id (counted (rest ++ [.turn p])) = Queue.job (fun _ => 0) o id (post p (counted rest))
      rw [ih]
    | turn o =>
      show (counted (rest ++ [.turn p])).before o = post p ((counted rest).before o)
      rw [ih]
      cases counted rest with
      | last row => exact congrArg Queue.last (more_more p o row)
      | job row a b c => rfl

theorem queued_counted (p id : Nat) (q : List Item) : counted (q ++ [.job p id]) = queued p id (counted q) := by
  induction q with
  | nil => rfl
  | cons item rest ih =>
    cases item with
    | job o i =>
      show Queue.job (fun _ => 0) o i (counted (rest ++ [.job p id])) = Queue.job (fun _ => 0) o i (queued p id (counted rest))
      rw [ih]
    | turn o =>
      show (counted (rest ++ [.job p id])).before o = queued p id ((counted rest).before o)
      rw [ih]
      cases counted rest <;> rfl

theorem moved_counted (id now : Nat) (q : List Item) : counted (q.map (Item.moved id now)) = moved id now (counted q) := by
  induction q with
  | nil => rfl
  | cons item rest ih =>
    cases item with
    | job o i =>
      show Queue.job (fun _ => 0) (if i = id then now else o) i (counted (rest.map (Item.moved id now))) =
        Queue.job (fun _ => 0) (if i = id then now else o) i (moved id now (counted rest))
      rw [ih]
    | turn o =>
      show (counted (rest.map (Item.moved id now))).before o = moved id now ((counted rest).before o)
      rw [ih]
      cases counted rest <;> rfl

theorem after_none (q : Queue) : after (fun _ => 0) q = q := by
  have same (next : Row) : (fun o => 0 + next o) = next := funext fun o => Nat.zero_add (next o)
  cases q with
  | last next => exact congrArg Queue.last (same next)
  | job next o id rest => exact congrArg (Queue.job · o id rest) (same next)

theorem after_before (o : Nat) (row : Row) (q : Queue) : after (row.more o) q = (after row q).before o := by
  have same (next : Row) : (fun a => row.more o a + next a) = Row.more o fun a => row a + next a := by
    funext a
    by_cases isO : a = o
    · subst isO
      have one : row.more a a = row a + 1 := ite_eq_left rfl
      have both : Row.more a (fun a => row a + next a) a = row a + next a + 1 := ite_eq_left rfl
      rw [one, both]; omega
    · simp [Row.more, isO]
  cases q with
  | last next => exact congrArg Queue.last (same next)
  | job next a id rest => exact congrArg (Queue.job · a id rest) (same next)

theorem take_last (p : Nat) (row : Row) :
    take p (.last row) = if row p = 0 then (none, .last row) else (some none, .last (row.less p)) := rfl

theorem take_job (p : Nat) (row : Row) (o id : Nat) (rest : Queue) :
    take p (.job row o id rest) =
      if row p ≠ 0 then (some none, .job (row.less p) o id rest)
      else if o = p then (some (some id), after row rest) else ((take p rest).1, .job row o id (take p rest).2) := rfl

theorem take_before (p : Nat) (q : Queue) : take p (q.before p) = (some none, q) := by
  have one (row : Row) : row.more p p ≠ 0 := by simp [Row.more]
  cases q with
  | last row => exact ((take_last p _).trans (ite_eq_right (one row))).trans (congrArg (fun r => (some none, Queue.last r)) (less_more p row))
  | job row o id rest =>
    exact ((take_job p _ o id rest).trans (ite_eq_left (one row))).trans (congrArg (fun r => (some none, Queue.job r o id rest)) (less_more p row))

theorem take_before_other (p o : Nat) (other : ¬ o = p) (q : Queue) : take p (q.before o) = ((take p q).1, (take p q).2.before o) := by
  have here (row : Row) : row.more o p = row p := ite_eq_right fun same => other same.symm
  cases q with
  | last row =>
    show take p (.last (row.more o)) = _
    rw [take_last, take_last, here]
    by_cases none_ : row p = 0
    · rw [ite_eq_left none_, ite_eq_left none_] <;> rfl
    · rw [ite_eq_right none_, ite_eq_right none_, less_more_other p o other] <;> rfl
  | job row a id rest =>
    show take p (.job (row.more o) a id rest) = _
    rw [take_job, take_job, here]
    by_cases some_ : row p ≠ 0
    · rw [ite_eq_left some_, ite_eq_left some_, less_more_other p o other] <;> rfl
    · rw [ite_eq_right some_, ite_eq_right some_]
      by_cases same : a = p
      · rw [ite_eq_left same, ite_eq_left same, after_before] <;> rfl
      · rw [ite_eq_right same, ite_eq_right same] <;> rfl

theorem take_turn (p o : Nat) (rest : List Item) :
    takeItem p (.turn o :: rest) = if o = p then (some none, rest) else ((takeItem p rest).1, .turn o :: (takeItem p rest).2) := rfl

theorem take_own (p o id : Nat) (rest : List Item) :
    takeItem p (.job o id :: rest) = if o = p then (some (some id), rest) else ((takeItem p rest).1, .job o id :: (takeItem p rest).2) := rfl

/-- At every priority the same comes next, and leaves the same behind. -/
theorem take_counted (p : Nat) (q : List Item) : take p (counted q) = ((takeItem p q).1, counted (takeItem p q).2) := by
  induction q with
  | nil => exact (take_last p _).trans (ite_eq_left rfl)
  | cons item rest ih =>
    cases item with
    | turn o =>
      show take p ((counted rest).before o) = _
      by_cases same : o = p
      · rw [take_turn, ite_eq_left same, same, take_before] <;> rfl
      · rw [take_turn, ite_eq_right same, take_before_other p o same, ih] <;> rfl
    | job o id =>
      show take p (.job (fun _ => 0) o id (counted rest)) = _
      rw [take_job, take_own, ite_eq_right fun some_ => some_ rfl]
      by_cases same : o = p
      · rw [ite_eq_left same, ite_eq_left same, after_none] <;> rfl
      · rw [ite_eq_right same, ite_eq_right same, ih] <;> rfl

/-- What happens to the queue. The priority something runs at is the highest one that waits, or the lowest one asked for. -/
inductive Act where
  | turn (priority : Nat)
  | job (priority id : Nat)
  | change (id now : Nat)
  | run (priority : Nat)

/-- What runs, with the numbers of the turns. -/
def joined : List Act → Queue → List (Option (Option Nat))
  | [], _ => []
  | .turn p :: rest, q => joined rest (post p q)
  | .job p id :: rest, q => joined rest (queued p id q)
  | .change id now :: rest, q => joined rest (moved id now q)
  | .run p :: rest, q => (take p q).1 :: joined rest (take p q).2

/-- What runs, with an item for each turn. -/
def alone : List Act → List Item → List (Option (Option Nat))
  | [], _ => []
  | .turn p :: rest, q => alone rest (q ++ [.turn p])
  | .job p id :: rest, q => alone rest (q ++ [.job p id])
  | .change id now :: rest, q => alone rest (q.map (Item.moved id now))
  | .run p :: rest, q => (takeItem p q).1 :: alone rest (takeItem p q).2

theorem same_jobs_from (acts : List Act) (q : List Item) : joined acts (counted q) = alone acts q := by
  induction acts generalizing q with
  | nil => rfl
  | cons act rest ih =>
    cases act with
    | turn p => simp only [joined, alone, ← ih, post_counted]
    | job p id => simp only [joined, alone, ← ih, queued_counted]
    | change id now => simp only [joined, alone, ← ih, moved_counted]
    | run p => simp only [joined, alone, ← ih, take_counted]

/-- The same jobs run, in the same order. -/
theorem the_same_jobs_run (acts : List Act) : joined acts empty = alone acts [] :=
  same_jobs_from acts []

/-- Counterexample: a turn that joins one from before a job of FerroUI (two turns, then the job 7) runs before that job. -/
theorem joined_across_a_job_it_is_too_early :
    (take 1 (take 1 (.job (fun _ => 2) 1 7 empty)).2).1 = some none ∧
      joined [.turn 1, .job 1 7, .turn 1, .run 1, .run 1] empty = [some none, some (some 7)] := by
  decide

/-- Of a priority nothing waits but turns after the last job of FerroUI. -/
def isFirst (p : Nat) : Queue → Prop
  | .last row => row p ≠ 0
  | .job row o _ rest => row p = 0 ∧ ¬ o = p ∧ isFirst p rest

/-- One turn less in the number that others join. -/
def written (p : Nat) : Queue → Queue
  | .last row => .last (row.less p)
  | .job row o id rest => .job row o id (written p rest)

/-- Where turns are the first item of their priority, .NET takes one by writing the number: that is what FerroUI would take next. -/
theorem one_less_is_the_next_turn (p : Nat) (q : Queue) (first : isFirst p q) : take p q = (some none, written p q) := by
  induction q with
  | last row => exact (take_last p row).trans (ite_eq_right first)
  | job row o id rest ih =>
    obtain ⟨none_, other, isFirst_⟩ := first
    rw [take_job, ite_eq_right fun some_ => some_ none_, ite_eq_right other, ih isFirst_] <;> rfl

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

/-- What FerroUI does with the two words others read without its lock, one after the other: the priorities of turns that have no item yet, and those of the
items. The items come after that, that of the highest priority first. -/
def words (arrived waiting : Nat → Bool) (items : List (Nat → Bool)) : List ((Nat → Bool) × (Nat → Bool)) :=
  (arrived, waiting) :: (arrived, fun p => waiting p || arrived p) :: ((fun _ => false), fun p => waiting p || arrived p) ::
    items.map fun waiting => ((fun _ => false), waiting)

/-- The first two times the turns are in the first word, and after the first one the highest priority is in the second. -/
theorem each_time (arrived waiting : Nat → Bool) (items : List (Nat → Bool)) (highest : Nat)
    (waits : arrived highest = true ∨ waiting highest = true) (kept : ∀ item ∈ items, item highest = true) (now : (Nat → Bool) × (Nat → Bool)) :
    ∀ k : Nat, (words arrived waiting items)[k]? = some now → (k < 2 → now.1 = arrived) ∧ (now.2 highest = true ∨ k = 0 ∧ now.2 = waiting) := by
  have both : (waiting highest || arrived highest) = true := by rcases waits with w | w <;> simp [w]
  intro k isThere
  match k, isThere with
  | 0, isThere => cases isThere; exact ⟨fun _ => rfl, .inr ⟨rfl, rfl⟩⟩
  | 1, isThere => cases isThere; exact ⟨fun _ => rfl, .inl both⟩
  | 2, isThere => cases isThere; exact ⟨fun early => absurd early (by decide), .inl both⟩
  | k + 3, isThere =>
    have later : (items.map fun waiting => ((fun _ => false : Nat → Bool), waiting))[k]? = some now := isThere
    rw [List.getElem?_map] at later
    cases item : items[k]? with
    | none => rw [item] at later; cases later
    | some one => rw [item] at later; cases later; exact ⟨fun early => absurd early (by omega), .inl (kept one (List.mem_of_getElem? item))⟩

/-- Who reads the first word and then the second one finds the highest priority that waits, whatever FerroUI does between the two. -/
theorem found_in_one_of_two_words (arrived waiting : Nat → Bool) (items : List (Nat → Bool)) (highest : Nat)
    (waits : arrived highest = true ∨ waiting highest = true) (kept : ∀ item ∈ items, item highest = true)
    (i j : Nat) (inOrder : i ≤ j) (first second : (Nat → Bool) × (Nat → Bool))
    (read : (words arrived waiting items)[i]? = some first) (readThen : (words arrived waiting items)[j]? = some second) :
    first.1 highest = true ∨ second.2 highest = true := by
  have atFirst := each_time arrived waiting items highest waits kept first i read
  have atSecond := each_time arrived waiting items highest waits kept second j readThen
  rcases atSecond.2 with isThere | ⟨begin_, isWaiting⟩
  · exact .inr isThere
  · rw [atFirst.1 (by omega), isWaiting]; exact waits

/-- Counterexample: where the first word is emptied before the second one has its priorities, a reader between the two misses them. -/
theorem emptied_first_it_is_missed :
    let steps : List ((Nat → Bool) × (Nat → Bool)) := [((· == 5), fun _ => false), ((fun _ => false), fun _ => false), ((fun _ => false), (· == 5))]
    ∃ step ∈ steps, step.1 5 = false ∧ step.2 5 = false :=
  ⟨((fun _ => false), fun _ => false), by simp, rfl, rfl⟩

end FerroLean.Bindings.DotNet.JoinedTurns
