/-!
  # FerroLean.Bindings.Avalonia.FinalizerOwner

  What FerroUI keeps for an object of .NET is owned by a small object beside it (`FerroOwner`), whose finalizer gives it
  back. Finalizers run in any order, and one that ran before may hand the object to somebody. So the owner asks whether
  the memory of the object is there (its weak handle tracks that), and waits for the next collection if it is.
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

end FerroLean.Bindings.Avalonia.FinalizerOwner
