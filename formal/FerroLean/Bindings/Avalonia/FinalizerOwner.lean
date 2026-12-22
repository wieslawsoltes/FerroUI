/-!
  # FerroLean.Bindings.Avalonia.FinalizerOwner

  What FerroUI keeps for an object of .NET is owned by a small object beside it (`FerroOwner`), whose finalizer gives it
  back. Finalizers run in any order, and one that ran before may hand the object to somebody. So the small object looks
  whether the memory of the object is there (its weak handle tracks that), and waits for the next collection if it is.

  Elements have no owner of their own: after a collection there is one look over them (`FerroElements`). It asks about those
  whose object the collection may have taken, and about no others.
-/

namespace FerroLean.Bindings.Avalonia.FinalizerOwner

structure State where
  /-- The memory of the object is there. -/
  memory : Bool := true
  /-- FerroUI keeps what is owned. -/
  kept : Bool := true
  /-- The object was used after FerroUI gave up what it owned. -/
  usedAfter : Bool := false
  deriving DecidableEq, Repr

inductive Event where
  /-- The finalizer of the owner runs. -/
  | finalizer
  /-- Somebody uses the object, from the program or from another finalizer. -/
  | use
  /-- The collector takes the memory of the object. -/
  | taken

/-- `asks`: the finalizer releases only when the memory of the object is gone, else it registers itself again. -/
def step (asks : Bool) (s : State) : Event → State
  | .finalizer => if asks && s.memory then s else { s with kept := false }
  | .use => if s.memory && !s.kept then { s with usedAfter := true } else s
  | .taken => { s with memory := false }
def run (asks : Bool) (events : List Event) : State := events.foldl (step asks) {}

theorem an_owner_that_does_not_ask_is_used_after_its_release : (run false [.finalizer, .use]).usedAfter = true := by decide

/-- In whatever order finalizers run and objects come back, nothing is used that FerroUI has released. -/
theorem an_owner_that_asks_outlives_its_object (events : List Event) : (run true events).usedAfter = false := by
  suffices ∀ s : State, (s.memory = true → s.kept = true) ∧ s.usedAfter = false → (events.foldl (step true) s).usedAfter = false from
    this {} ⟨fun _ => rfl, rfl⟩
  induction events with
  | nil => exact fun _ h => h.2
  | cons e rest ih =>
    rintro ⟨m, k, u⟩ ⟨keeps, unused⟩
    refine ih _ ?_
    cases e <;> cases m <;> cases k <;> simp_all [step]

/-- And it ends: the first finalizer after the memory is gone gives it back. -/
theorem an_owner_ends_with_the_next_collection (events : List Event) :
    (run true (events ++ [.taken, .finalizer])).kept = false := by
  simp [run, List.foldl_append, step]

/-- An element as the looks see it. -/
structure Waiting where
  /-- The generation of its object, of 0, 1 and 2. -/
  generation : Nat := 0
  /-- It is in the list that only a full collection asks about. -/
  isOld : Bool := false
  memory : Bool := true
  kept : Bool := true
  deriving DecidableEq, Repr

/-- A collection of the generations up to `upTo`. It takes an object nobody refers to; another one may move up. -/
structure Collection where
  upTo : Nat
  isReferredTo : Bool
  movesUp : Bool

def collected (w : Waiting) (c : Collection) : Waiting :=
  if w.memory && w.generation ≤ c.upTo then
    if c.isReferredTo then { w with generation := if c.movesUp then min 2 (w.generation + 1) else w.generation }
    else { w with memory := false }
  else w

/-- The look after it: at the elements of the first list always, at the others after a full collection. -/
def looked (isFull : Bool) (w : Waiting) : Waiting :=
  if w.isOld && !isFull then w
  else if w.memory then { w with isOld := w.isOld || 2 ≤ w.generation }
  else { w with kept := false }

def live (all : List Collection) : Waiting := all.foldl (fun w c => looked (2 ≤ c.upTo) (collected w c)) {}

/-- What the lists promise: the second has only objects of the last generation, and what is kept is there. -/
def Right (w : Waiting) : Prop := (w.isOld = true → w.generation = 2) ∧ w.generation ≤ 2 ∧ w.kept = w.memory

theorem right_after_a_look (w : Waiting) (c : Collection) (h : Right w) : Right (looked (2 ≤ c.upTo) (collected w c)) := by
  obtain ⟨g, o, m, k⟩ := w
  obtain ⟨upTo, referred, moves⟩ := c
  obtain ⟨old, small, same⟩ := h
  simp only at old small same
  subst same
  cases k
  · cases o <;> by_cases full : 2 ≤ upTo <;> simp_all [Right, collected, looked]
  · by_cases reached : g ≤ upTo
    · cases referred
      · cases o
        · simp [Right, collected, looked, reached, small]
        · have last := old rfl
          have full : 2 ≤ upTo := by omega
          simp [Right, collected, looked, full, last]
      · have ends : (2 ≤ min 2 (g + 1) → min 2 (g + 1) = 2) ∧ min 2 (g + 1) ≤ 2 := by omega
        have stays : (2 ≤ g → g = 2) ∧ g ≤ 2 := by omega
        cases o
        · cases moves <;> simp [Right, collected, looked, reached, ends, stays] <;> omega
        · have last := old rfl
          cases moves <;> by_cases full : 2 ≤ upTo <;> simp [Right, collected, looked, full, last] <;> omega
    · have stays : (2 ≤ g → g = 2) ∧ g ≤ 2 := by omega
      cases o
      · simp [Right, collected, looked, reached, stays] <;> omega
      · have last := old rfl
        by_cases full : 2 ≤ upTo <;> simp [Right, collected, looked, full, last] <;> omega

/-- Whatever is collected and in whatever order, an element is given back at the look after the collection that took the memory
    of its object, and never before. -/
theorem a_look_gives_back_what_its_collection_took (all : List Collection) : (live all).kept = (live all).memory := by
  suffices ∀ w : Waiting, Right w → Right (all.foldl (fun w c => looked (2 ≤ c.upTo) (collected w c)) w) from
    (this {} ⟨by simp, by simp, rfl⟩).2.2
  induction all with
  | nil => exact fun _ h => h
  | cons c rest ih => exact fun w h => ih _ (right_after_a_look w c h)

end FerroLean.Bindings.Avalonia.FinalizerOwner
