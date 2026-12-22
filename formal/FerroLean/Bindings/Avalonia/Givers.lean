/-!
  # FerroLean.Bindings.Avalonia.Givers

  Who gives a value of .NET and the one FerroUI has beside it (`bindings/avalonia/native/src/store.rs`, `settled` and `tell`).

  Each side has a value of the object itself or none, and shows the nearest one above where it has none. The two sides show the
  same wherever an object is put exactly when each object has a value of its own on both sides or on neither. That both show the
  same at the moment says nothing: the value may come from above on one side only.
-/

namespace FerroLean.Bindings.Avalonia.Givers

variable {V W : Type}

/-- What an object shows: the nearest value from itself up. -/
def shown (own : Nat → Option V) (path : List Nat) : Option V := path.findSome? own

/-- Each object has a value of its own on both sides, or on neither. -/
def Settled (form : V → W) (net : Nat → Option V) (ferro : Nat → Option W) : Prop := ∀ n, ferro n = (net n).map form

/-- A write, or a taking away, on one side. -/
def write (own : Nat → Option V) (at_ : Nat) (value : Option V) : Nat → Option V := fun n => if n = at_ then value else own n

/-- Wherever an object is, both sides show the same: what is inherited needs not be given. -/
theorem settled_sides_show_the_same (form : V → W) (net : Nat → Option V) (ferro : Nat → Option W)
    (settled : Settled form net ferro) (path : List Nat) : shown ferro path = (shown net path).map form := by
  induction path with
  | nil => rfl
  | cons n rest ih =>
    unfold shown at *
    simp only [List.findSome?, settled n]
    cases net n with
    | none => simpa using ih
    | some value => rfl

/-- `settled`: a write that both sides follow keeps them so, whether it changes what is shown or not. -/
theorem a_write_on_both_sides_settles (form : V → W) (net : Nat → Option V) (ferro : Nat → Option W)
    (settled : Settled form net ferro) (at_ : Nat) (value : Option V) :
    Settled form (write net at_ value) (write ferro at_ (value.map form)) := by
  intro n
  unfold write
  by_cases h : n = at_
  · simp [h]
  · simp [h, settled n]

/-- To leave out the write that changes nothing now is an error: the object 1 below 0 has the value of 0 as its own in .NET only,
and shows none in FerroUI when it is taken from there. -/
theorem an_equal_value_is_no_giver :
    ∃ (net ferro : Nat → Option Nat), shown ferro [1, 0] = shown net [1, 0] ∧ shown ferro [1] ≠ shown net [1] :=
  ⟨fun _ => some 7, fun n => if n = 0 then some 7 else none, by decide⟩

end FerroLean.Bindings.Avalonia.Givers
