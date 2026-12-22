/-!
  # FerroLean.Bindings.Avalonia.SeenValues

  What .NET reads of an inherited property without a call (`FerroUI.Avalonia.Interop/FerroSlots.cs`, `Inherited`).

  An object knows its holder: the nearest object above it with a value of any inherited property. What the last read of a
  property found is used again for every object with the same holder and no value of its own, while no inherited value changed
  and no holder got another one above it; that is what the version tells, and is no part of the model. The default is no part of what was found:
  it is that of the class of the object that reads.
-/

namespace FerroLean.Bindings.Avalonia.SeenValues

variable {V : Type}

/-- The value the objects above give, the nearest first. -/
def inherited (own : Nat → Nat → Option V) (p : Nat) (above : List Nat) : Option V := above.findSome? (fun n => own n p)

/-- The holder with what is above it: empty without one. -/
def holder (holds : Nat → Bool) (above : List Nat) : List Nat := above.dropWhile (fun n => !holds n)

/-- What an object reads: its own value, an inherited one, or the default of its class. -/
def value (own : Nat → Nat → Option V) (default : Nat → V) (n p : Nat) (above : List Nat) : V :=
  ((own n p).or (inherited own p above)).getD (default n)

/-- The objects below the holder have nothing to give. -/
theorem the_holder_gives_all (own : Nat → Nat → Option V) (holds : Nat → Bool) (p : Nat)
    (told : ∀ n, holds n = false → own n p = none) (above : List Nat) :
    inherited own p above = inherited own p (holder holds above) := by
  induction above with
  | nil => rfl
  | cons n rest ih =>
    unfold holder inherited at *
    cases h : holds n with
    | false => simp [List.dropWhile, List.findSome?, h, told n h, ih]
    | true => simp [List.dropWhile, h]

/-- Objects with the same holder inherit the same. -/
theorem one_holder_one_value (own : Nat → Nat → Option V) (holds : Nat → Bool) (p : Nat)
    (told : ∀ n, holds n = false → own n p = none) (above other : List Nat) (same : holder holds above = holder holds other) :
    inherited own p above = inherited own p other := by
  rw [the_holder_gives_all own holds p told above, same, ← the_holder_gives_all own holds p told other]

/-- `Inherited`: what was found for another object with the same holder, else the default of its own class, is what it reads. -/
theorem what_was_seen_is_read (own : Nat → Nat → Option V) (default : Nat → V) (holds : Nat → Bool) (n p : Nat)
    (told : ∀ n, holds n = false → own n p = none) (above other : List Nat) (same : holder holds above = holder holds other)
    (none_of_its_own : own n p = none) :
    value own default n p above = (inherited own p other).getD (default n) := by
  simp [value, none_of_its_own, one_holder_one_value own holds p told above other same]

/-- The value another object reads is not enough: with nothing to inherit it is the default of the class of that object. -/
theorem a_default_is_not_for_others :
    ∃ (default : Nat → Nat), value (fun _ _ => none) default 0 0 [] ≠ value (fun _ _ => none) default 1 0 [] :=
  ⟨id, by decide⟩

end FerroLean.Bindings.Avalonia.SeenValues
