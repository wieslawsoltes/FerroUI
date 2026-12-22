/-!
  # FerroLean.Bindings.Avalonia.FirstElements

  The child of a decorator, told with the answer of the write that made it the child (`tell` in `native/src/store.rs`).

  .NET keeps the object of the child, and knows which one from the changes it is told. The other laws let an event wait only
  where nothing .NET can read changes after it (`AnswerRecords`). A child comes into the tree after its event, and handlers
  hear of that. Where nobody listens to the property the event has one effect, which object is kept, and it may wait still:

  - only a first child waits. The one that writes it holds it until it was told, so it is there at each moment, and the
    change names no child before it, which could be gone when the write is over (`what_waits_names_no_object_that_may_be_gone`);
  - a handler that writes the property again while a change waits tells that one first. The changes come in their order, and
    .NET keeps the child there is (`told_in_the_order_they_happened`). Without that the outer write is told last, and .NET
    keeps the child that is none any more (`an_outer_write_told_last_keeps_the_wrong_one`).

  Numbers stand for children, 0 for none. The writes are those of one property of one object: others tell each other nothing.
-/

namespace FerroLean.Bindings.Avalonia.FirstElements

/-- The child before and the child after. -/
abbrev Change := Nat × Nat

structure State where
  now : Nat := 0
  /-- The writes under way, the inner one first, with the change that waits for the answer. -/
  frames : List (Option Change) := []
  /-- What .NET was told, the last one first. -/
  told : List Change := []

def waiting (s : State) : List Change := s.frames.filterMap id

/-- The child .NET keeps: the one after the last change it was told. -/
def last : List Change → Nat
  | [] => 0
  | c :: _ => c.2

/-- Each change begins where the one before it ended. -/
def Chained : List Change → Prop
  | [] => True
  | c :: rest => c.1 = last rest ∧ Chained rest

inductive Act where
  | write (child : Nat)
  /-- The inner write is over, and .NET has its answer. -/
  | finish

/-- What waits in the writes under way is told (`deliver_all`). -/
def settle (s : State) : State := { s with frames := s.frames.map fun _ => none, told := waiting s ++ s.told }

def write (s : State) (child : Nat) : State :=
  if s.now = 0 then { s with now := child, frames := some (s.now, child) :: s.frames }
  else { now := child, frames := none :: s.frames, told := (s.now, child) :: s.told }

def finish (s : State) : State :=
  match s.frames with
  | [] => s
  | none :: rest => { s with frames := rest }
  | some c :: rest => { s with frames := rest, told := c :: s.told }

def step (settles : Bool) (s : State) : Act → State
  | .write child => write (if settles then settle s else s) child
  | .finish => finish s

def run (settles : Bool) (acts : List Act) : State := acts.foldl (step settles) {}

structure Good (s : State) : Prop where
  chained : Chained s.told
  waits : (waiting s = [] ∧ last s.told = s.now) ∨ ∃ c, waiting s = [c] ∧ c.1 = last s.told ∧ c.2 = s.now
  first : ∀ c, c ∈ waiting s → c.1 = 0

theorem nobody_waits (frames : List (Option Change)) : (frames.map fun _ => (none : Option Change)).filterMap id = [] := by
  induction frames with
  | nil => rfl
  | cons _ rest ih => exact ih

theorem settled (s : State) (h : Good s) :
    waiting (settle s) = [] ∧ Chained (settle s).told ∧ last (settle s).told = (settle s).now := by
  refine ⟨nobody_waits s.frames, ?_⟩
  show Chained (waiting s ++ s.told) ∧ last (waiting s ++ s.told) = s.now
  rcases h.waits with ⟨none, now⟩ | ⟨c, one, before, now⟩
  · rw [none]
    exact ⟨h.chained, now⟩
  · rw [one]
    exact ⟨And.intro before h.chained, now⟩

theorem write_is_good (s : State) (child : Nat) (none : waiting s = []) (chained : Chained s.told) (now : last s.told = s.now) :
    Good (write s child) := by
  unfold write
  split
  · rename_i empty
    have one : waiting { s with now := child, frames := some (s.now, child) :: s.frames } = [(s.now, child)] := by
      show (s.now, child) :: waiting s = _
      rw [none]
    refine ⟨chained, .inr ⟨(s.now, child), one, now.symm, rfl⟩, ?_⟩
    intro c hc
    rw [one, List.mem_singleton] at hc
    rw [hc]
    exact empty
  · refine ⟨And.intro now.symm chained, .inl ⟨none, rfl⟩, ?_⟩
    intro c hc
    have here : c ∈ waiting s := hc
    rw [none] at here
    cases here

theorem finish_is_good (s : State) (h : Good s) : Good (finish s) := by
  obtain ⟨now, frames, told⟩ := s
  match frames with
  | [] => exact h
  | none :: rest => exact ⟨h.chained, h.waits, h.first⟩
  | some c :: rest =>
    have all : waiting ⟨now, some c :: rest, told⟩ = c :: rest.filterMap id := rfl
    rcases h.waits with ⟨none, _⟩ | ⟨d, one, before, after⟩
    · rw [all] at none
      cases none
    · rw [all, List.cons.injEq] at one
      obtain ⟨same, others⟩ := one
      subst same
      refine ⟨And.intro before h.chained, .inl ⟨others, after⟩, ?_⟩
      intro x hx
      have here : x ∈ rest.filterMap id := hx
      rw [others] at here
      cases here

theorem step_is_good (s : State) (h : Good s) (act : Act) : Good (step true s act) := by
  cases act with
  | write child =>
    have ⟨empty, chained, now⟩ := settled s h
    exact write_is_good (settle s) child empty chained now
  | finish => exact finish_is_good s h

theorem run_is_good (acts : List Act) (s : State) (h : Good s) : Good (acts.foldl (step true) s) := by
  induction acts generalizing s with
  | nil => exact h
  | cons act rest ih => exact ih _ (step_is_good s h act)

theorem good (acts : List Act) : Good (run true acts) :=
  run_is_good acts {} ⟨trivial, .inl ⟨rfl, rfl⟩, fun _ h => by cases h⟩

/-- .NET is told each change after the one before it, whatever handlers write meanwhile, and keeps the child there is when the
    writes are over. -/
theorem told_in_the_order_they_happened (acts : List Act) :
    Chained (run true acts).told ∧ ((run true acts).frames = [] → last (run true acts).told = (run true acts).now) := by
  have h := good acts
  refine ⟨h.chained, fun over => ?_⟩
  rcases h.waits with ⟨_, now⟩ | ⟨c, one, _⟩
  · exact now
  · rw [waiting, over] at one
    cases one

/-- At each moment .NET keeps the child there is, or the write that made it the child is under way and holds it. -/
theorem the_child_is_held_at_each_moment (acts : List Act) :
    last (run true acts).told = (run true acts).now ∨ ∃ c, c ∈ waiting (run true acts) ∧ c.2 = (run true acts).now := by
  rcases (good acts).waits with ⟨_, now⟩ | ⟨c, one, _, now⟩
  · exact .inl now
  · exact .inr ⟨c, by rw [one]; exact List.mem_singleton_self c, now⟩

/-- A change that is told after its write had no child before: nothing FerroUI let go of meanwhile is looked for. -/
theorem what_waits_names_no_object_that_may_be_gone (acts : List Act) (c : Change) (h : c ∈ waiting (run true acts)) : c.1 = 0 :=
  (good acts).first c h

/-- Counterexample: a handler that hears of the first child in the tree writes another one. Told at the end of its own write
    the first one comes last, and is the one .NET keeps. -/
theorem an_outer_write_told_last_keeps_the_wrong_one :
    let ends := fun settles => let s := run settles [.write 1, .write 2, .finish, .finish]; (s.told, last s.told, s.now)
    ends false = ([(0, 1), (1, 2)], 1, 2) ∧ ends true = ([(1, 2), (0, 1)], 2, 2) := by decide

end FerroLean.Bindings.Avalonia.FirstElements
