/-!
  # FerroLean.Bindings.Avalonia.JoinedTurns

  The jobs of .NET among those of FerroUI (`src/FerroUI.Base/threading/dispatcher_priority_queue.rs`, `FerroJobs.Place`).

  .NET keeps its jobs, and the queue of FerroUI has a turn for each, with its priority. Turns of one priority that come one after the
  other, with nothing else queued between, are one item with their number, so that .NET adds one by writing the number and does not call.
  For every history of jobs that come, change their priority and run, the same ones run in the same order as with an item for each turn.
-/

namespace FerroLean.Bindings.Avalonia.JoinedTurns

/-- What is in the queue: `more + 1` turns of .NET, or a job of FerroUI. -/
inductive Item where
  | turns (priority more : Nat)
  | job (priority id : Nat)

/-- The items in the order in which they came. -/
abbrev Queue := List Item

/-- One more turn: of the last item where that has turns of this priority, of a new one otherwise. -/
def post (p : Nat) : Queue → Queue
  | [] => [.turns p 0]
  | [.turns o n] => if o = p then [.turns p (n + 1)] else [.turns o n, .turns p 0]
  | item :: rest => item :: post p rest

/-- What runs next at a priority, the first of what came: a turn (`none`) or a job of FerroUI. -/
def take (p : Nat) : Queue → Option (Option Nat) × Queue
  | [] => (none, [])
  | .turns o n :: rest =>
    if o = p then (some none, match n with | 0 => rest | m + 1 => .turns o m :: rest)
    else ((take p rest).1, .turns o n :: (take p rest).2)
  | .job o id :: rest => if o = p then (some (some id), rest) else ((take p rest).1, .job o id :: (take p rest).2)

/-- A job of FerroUI gets another priority, and keeps its place in the order of arrival. -/
def Item.moved (id now : Nat) : Item → Item
  | .job o i => if i = id then .job now i else .job o i
  | .turns o n => .turns o n

/-- The same with an item for each turn. -/
def single : Item → List Item
  | .turns o n => List.replicate (n + 1) (.turns o 0)
  | .job o id => [.job o id]

def apart (q : Queue) : Queue := q.flatMap single

theorem apart_cons (item : Item) (rest : Queue) : apart (item :: rest) = single item ++ apart rest := by
  simp [apart]

/-- A turn that joins others is one that comes last. -/
theorem post_apart (p : Nat) (q : Queue) : apart (post p q) = apart q ++ [.turns p 0] := by
  induction q with
  | nil => simp [post, apart, single]
  | cons item rest ih =>
    cases rest with
    | nil =>
      cases item with
      | job o id => simp [post, apart, single]
      | turns o n =>
        by_cases same : o = p
        · subst same
          simp [post, apart, single, List.replicate_succ']
        · simp [post, same, apart, single]
    | cons next more =>
      have step : post p (item :: next :: more) = item :: post p (next :: more) := by
        cases item <;> rfl
      rw [step, apart_cons, ih, apart_cons item, List.append_assoc]

theorem skip (p o : Nat) (other : ¬ o = p) (n : Nat) (rest : Queue) :
    take p (List.replicate n (.turns o 0) ++ rest) = ((take p rest).1, List.replicate n (.turns o 0) ++ (take p rest).2) := by
  induction n with
  | zero => simp
  | succ n ih => simp [List.replicate_succ, take, other, ih]

/-- At every priority the same comes next, and leaves the same behind. -/
theorem take_apart (p : Nat) (q : Queue) : take p (apart q) = ((take p q).1, apart (take p q).2) := by
  induction q with
  | nil => rfl
  | cons item rest ih =>
    rw [apart_cons]
    cases item with
    | job o id =>
      by_cases same : o = p
      · simp [single, take, same]
      · simp [single, take, same, ih, apart_cons]
    | turns o n =>
      by_cases same : o = p
      · subst same
        cases n with
        | zero => simp [single, take]
        | succ n => simp [single, take, apart_cons, List.replicate_succ]
      · simp only [single]
        rw [skip p o same, ih]
        simp [take, same, apart_cons, single]

/-- An item of another priority. -/
def Item.isOther (p : Nat) : Item → Prop
  | .turns o _ => ¬ o = p
  | .job o _ => ¬ o = p

/-- Where turns are the first item of their priority, .NET takes one by writing the number: that is what FerroUI would take next. -/
theorem one_less_is_the_next_turn (p n : Nat) (before : Queue) (first : ∀ item ∈ before, item.isOther p) :
    take p (before ++ [.turns p (n + 1)]) = (some none, before ++ [.turns p n]) := by
  induction before with
  | nil => simp [take]
  | cons item rest ih =>
    have here := first item (by simp)
    have there := ih (fun other isIn => first other (by simp [isIn]))
    cases item with
    | turns o m => simp only [Item.isOther] at here; simp [take, here, there]
    | job o id => simp only [Item.isOther] at here; simp [take, here, there]

theorem moved_single (id now : Nat) (item : Item) : single (item.moved id now) = (single item).map (·.moved id now) := by
  cases item with
  | job o i => by_cases same : i = id <;> simp [single, Item.moved, same]
  | turns o n => simp [single, Item.moved]

theorem moved_apart (id now : Nat) (q : Queue) : apart (q.map (·.moved id now)) = (apart q).map (·.moved id now) := by
  induction q with
  | nil => rfl
  | cons item rest ih => rw [List.map_cons, apart_cons, apart_cons, List.map_append, ih, moved_single]

/-- What happens to the queue. The priority something runs at is the highest one that waits, or the lowest one asked for. -/
inductive Act where
  | turn (priority : Nat)
  | job (priority id : Nat)
  | change (id now : Nat)
  | run (priority : Nat)

/-- What runs, with turns that join others. -/
def joined : List Act → Queue → List (Option (Option Nat))
  | [], _ => []
  | .turn p :: rest, q => joined rest (post p q)
  | .job p id :: rest, q => joined rest (q ++ [.job p id])
  | .change id now :: rest, q => joined rest (q.map (·.moved id now))
  | .run p :: rest, q => (take p q).1 :: joined rest (take p q).2

/-- What runs, with an item for each turn. -/
def alone : List Act → Queue → List (Option (Option Nat))
  | [], _ => []
  | .turn p :: rest, q => alone rest (q ++ [.turns p 0])
  | .job p id :: rest, q => alone rest (q ++ [.job p id])
  | .change id now :: rest, q => alone rest (q.map (·.moved id now))
  | .run p :: rest, q => (take p q).1 :: alone rest (take p q).2

theorem same_jobs_from (acts : List Act) (q : Queue) : joined acts q = alone acts (apart q) := by
  induction acts generalizing q with
  | nil => rfl
  | cons act rest ih =>
    cases act with
    | turn p => simp only [joined, alone, ih, post_apart]
    | job p id =>
      have last : apart (q ++ [.job p id]) = apart q ++ [.job p id] := by simp [apart, single]
      simp only [joined, alone, ih, last]
    | change id now => simp only [joined, alone, ih, moved_apart]
    | run p => simp only [joined, alone, ih, take_apart]

/-- The same jobs run, in the same order. -/
theorem the_same_jobs_run (acts : List Act) : joined acts [] = alone acts [] :=
  same_jobs_from acts []

/-- Counterexample: a turn that joins the one before a job of FerroUI (`.turns 1 1` first, then the job 7) runs before that job. -/
theorem joined_across_a_job_it_is_too_early :
    (take 1 (take 1 [.turns 1 1, .job 1 7]).2).1 = some none ∧ joined [.turn 1, .job 1 7, .turn 1, .run 1, .run 1] [] = [some none, some (some 7)] := by
  decide

/-- How many calls a history of turns and jobs takes: one for each item of turns. -/
def calls (q : Queue) : Nat := (q.filter (fun | .turns _ _ => true | .job _ _ => false)).length

/-- However many turns come one after the other, they are one call. -/
theorem one_call_for_a_row (p n : Nat) : calls (Nat.repeat (post p) (n + 1) []) = 1 := by
  have row : ∀ n, Nat.repeat (post p) (n + 1) [] = [.turns p n] := by
    intro n
    induction n with
    | zero => rfl
    | succ n ih => rw [Nat.repeat, ih]; simp [post]
  rw [row]; rfl

end FerroLean.Bindings.Avalonia.JoinedTurns
