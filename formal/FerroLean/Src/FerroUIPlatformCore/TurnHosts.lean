/-!
  # FerroLean.Src.FerroUIPlatformCore.TurnHosts

  A host whose jobs are written in another language has turns in the queue of a dispatcher (`src/FerroUI.Base/threading/turn_host.rs`): in that of
  its thread, or in one beside it.

  * What happens in one dispatcher is nothing to another one, on whichever thread they are.
  * A host that leaves takes only itself: where another one came meanwhile, that one stays.
  * A dispatcher that was closed never has a turn again.
-/

namespace FerroLean.Src.FerroUIPlatformCore.TurnHosts

/-- What a dispatcher has for its host. -/
structure Queue where
  host : Option Nat := none
  turns : Nat := 0
  closed : Bool := false

inductive Step where
  /-- `set_turn_host`. -/
  | sets (host : Nat)
  /-- `take_turn_host`. -/
  | leaves (host : Nat)
  /-- `post_turn`. -/
  | posts
  /-- `run_jobs`. -/
  | runs
  /-- `close_beside`. -/
  | closes

def act (q : Queue) : Step → Queue
  | .sets host => { q with host := some host }
  | .leaves host => if q.host = some host then { q with host := none } else q
  | .posts => if q.closed = true then q else { q with turns := q.turns + 1 }
  | .runs => { q with turns := 0 }
  | .closes => { q with turns := 0, closed := true }

/-- The dispatchers by their numbers, and a step of one of them. -/
def step (all : Nat → Queue) (one : Nat × Step) : Nat → Queue := fun d => if d = one.1 then act (all d) one.2 else all d

/-- A dispatcher is what its own steps make of it, in their order. -/
theorem a_dispatcher_has_its_own_turns (d : Nat) (steps : List (Nat × Step)) : ∀ all : Nat → Queue,
    steps.foldl step all d = ((steps.filter (fun one => one.1 = d)).map (·.2)).foldl act (all d) := by
  induction steps with
  | nil => intro all; rfl
  | cons one rest ih =>
    intro all
    obtain ⟨place, what⟩ := one
    rw [List.foldl_cons, ih]
    by_cases same : place = d
    · subst same
      simp [step]
    · have other : ¬ d = place := fun e => same e.symm
      simp [step, same, other]

/-- What leaves a host in its place: nobody comes after it, and it does not leave. -/
def Keeps (host : Nat) : Step → Prop
  | .sets _ => False
  | .leaves other => other ≠ host
  | _ => True

/-- Who leaves late takes nothing from the host that came after it. -/
theorem the_last_host_stays (host : Nat) (steps : List Step) : ∀ q : Queue, q.host = some host → (∀ one ∈ steps, Keeps host one) →
    (steps.foldl act q).host = some host := by
  induction steps with
  | nil => intro q is _; exact is
  | cons one rest ih =>
    intro q is all
    have keeps : Keeps host one := all one List.mem_cons_self
    refine ih (act q one) ?_ (fun other further => all other (List.mem_cons_of_mem one further))
    cases one with
    | sets other => exact False.elim keeps
    | leaves other =>
      have differs : other ≠ host := keeps
      have apart : ¬ q.host = some other := fun e => differs (Option.some.inj (e.symm.trans is))
      simp only [act, apart, ite_false]
      exact is
    | posts => simp only [act]; split <;> exact is
    | runs => exact is
    | closes => exact is

/-- A dispatcher that was closed has no turn again, whatever is asked of it. -/
theorem no_turn_after_the_end (steps : List Step) : ∀ q : Queue, q.closed = true → q.turns = 0 →
    (steps.foldl act q).closed = true ∧ (steps.foldl act q).turns = 0 := by
  induction steps with
  | nil => intro q closed no; exact ⟨closed, no⟩
  | cons one rest ih =>
    intro q closed no
    refine ih (act q one) ?_ ?_
    · cases one with
      | sets _ => exact closed
      | leaves _ => simp only [act]; split <;> exact closed
      | posts => simp only [act, closed, ite_true]
      | runs => exact closed
      | closes => rfl
    · cases one with
      | sets _ => exact no
      | leaves _ => simp only [act]; split <;> exact no
      | posts => simp only [act, closed, ite_true]; exact no
      | runs => rfl
      | closes => rfl

/-- The first of two hosts leaves after the second came. -/
theorem the_second_host_stays : ([Step.sets 1, .sets 2, .leaves 1].foldl act {}).host = some 2 := by decide

end FerroLean.Src.FerroUIPlatformCore.TurnHosts
