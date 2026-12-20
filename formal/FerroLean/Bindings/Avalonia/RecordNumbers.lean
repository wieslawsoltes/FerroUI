/-!
  # FerroLean.Bindings.Avalonia.RecordNumbers

  An object of FerroUI knows the number of its handle, and its record is the one with this number. A number goes to
  another object when the last handle is released, and memory goes to another object too. So the record goes with the last
  handle, before the number is free (`on_last_release`).
-/

namespace FerroLean.Bindings.Avalonia.RecordNumbers

/-- An object: where it is in memory, and which one of those that were there. -/
structure Object where
  address : Nat
  serial : Nat
  deriving DecidableEq, Repr

structure State where
  /-- The object each number belongs to, while it has a handle. -/
  slot : Nat → Option Object := fun _ => none
  /-- The object each record is of. -/
  record : Nat → Option Object := fun _ => none

def put {α : Type} (f : Nat → α) (n : Nat) (a : α) : Nat → α := fun m => if m = n then a else f m

inductive Step where
  /-- The first handle of an object, with a number that is free. -/
  | handle (o : Object) (n : Nat)
  /-- The object of .NET is there: its record is made. -/
  | attach (o : Object) (n : Nat)
  /-- The object of .NET gives the record back. -/
  | forget (o : Object) (n : Nat)
  /-- The last handle goes. -/
  | release (o : Object) (n : Nat)

/-- `withHandle`: the last handle takes the record with it. A step that does not fit the state does nothing. -/
def step (withHandle : Bool) (s : State) : Step → State
  | .handle o n => if s.slot n = none then { s with slot := put s.slot n (some o) } else s
  | .attach o n => if s.slot n = some o ∧ s.record n = none then { s with record := put s.record n (some o) } else s
  | .forget o n => if s.slot n = some o then { s with record := put s.record n none } else s
  | .release o n => if s.slot n = some o then { slot := put s.slot n none, record := if withHandle then put s.record n none else s.record } else s
def run (withHandle : Bool) (steps : List Step) : State := steps.foldl (step withHandle) {}

/-- What an object finds: the record with its number. `asks`: only if the record is of an object at the same address. -/
def found (s : State) (asks : Bool) (o : Object) (n : Nat) : Option Object :=
  if s.slot n = some o then (s.record n).filter (fun r => !asks || r.address == o.address) else none

/-- The record stays when the last handle goes: the next object with the number finds the record of another one. To compare
    the address is not enough, for the next object may be where the first one was. -/
theorem an_address_does_not_say_who_it_was :
    let s := run false [.handle ⟨16, 1⟩ 7, .attach ⟨16, 1⟩ 7, .release ⟨16, 1⟩ 7, .handle ⟨16, 2⟩ 7]
    found s true ⟨16, 2⟩ 7 = some ⟨16, 1⟩ := by decide

/-- Each record is of the object that has its number. -/
def Right (s : State) : Prop := ∀ n o, s.record n = some o → s.slot n = some o

theorem step_is_right (s : State) (h : Right s) (a : Step) : Right (step true s a) := by
  cases a with
  | handle o n =>
    simp only [step]; split
    · rename_i free
      intro m x hx
      by_cases c : m = n
      · subst c; have := h m x hx; rw [free] at this; cases this
      · simpa [put, c] using h m x hx
    · exact h
  | attach o n =>
    simp only [step]; split
    · rename_i fits
      intro m x hx
      by_cases c : m = n
      · subst c; simp only [put, ite_true, Option.some.injEq] at hx; subst hx; exact fits.1
      · exact h m x (by simpa [put, c] using hx)
    · exact h
  | forget o n =>
    simp only [step]; split
    · intro m x hx
      by_cases c : m = n
      · subst c; simp [put] at hx
      · exact h m x (by simpa [put, c] using hx)
    · exact h
  | release o n =>
    simp only [step]; split
    · intro m x hx
      by_cases c : m = n
      · subst c; simp [put] at hx
      · simpa [put, c] using h m x (by simpa [put, c] using hx)
    · exact h

theorem every_record_has_its_object (steps : List Step) : Right (run true steps) := by
  suffices ∀ s, Right s → Right (steps.foldl (step true) s) from this {} (fun _ _ h => by cases h)
  induction steps with
  | nil => exact fun _ h => h
  | cons a rest ih => exact fun s h => ih _ (step_is_right s h a)

/-- Whatever order handles and objects of .NET come and go in, a number finds no record of another object. -/
theorem a_number_finds_no_record_of_another (steps : List Step) (o r : Object) (n : Nat) (h : found (run true steps) false o n = some r) : r = o := by
  have right := every_record_has_its_object steps
  unfold found at h
  split at h
  · rename_i mine
    obtain ⟨is_, _⟩ := Option.filter_eq_some_iff.mp h
    have := right n r is_
    rw [mine] at this; exact (Option.some.inj this).symm
  · cases h

end FerroLean.Bindings.Avalonia.RecordNumbers
