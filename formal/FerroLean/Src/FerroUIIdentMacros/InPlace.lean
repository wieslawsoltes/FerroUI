/-!
  # FerroLean.Src.FerroUIIdentMacros.InPlace

  The macro `constructor` (`src/FerroUI.Ident.Macros/in_place.rs`) writes a second constructor beside `construct`: the value of the class
  is written to where its object stays, the fields of the base class first and then its own, each once, in the order they are
  written in. The value is not made on the stack and copied from there.

  A field that is left out does not compile, so a class has a value for each of its fields here.
-/

namespace FerroLean.Src.FerroUIIdentMacros.InPlace

/-- What a constructor ends with: values of fields alone, or a call of the constructor of the base class and then values. -/
inductive Value where
  | root (fields : List Nat)
  | derived (base : Value) (fields : List Nat)

/-- `construct`: the fields of the value, in the order of their places. -/
def construct : Value → List Nat
  | .root fields => fields
  | .derived base fields => construct base ++ fields

/-- Writes values one after the other from a place on. A copy of a value does the same. -/
def write (memory : Nat → Nat) (place : Nat) : List Nat → Nat → Nat
  | [] => memory
  | value :: rest => write (fun at_ => if at_ = place then value else memory at_) (place + 1) rest

/-- `construct_in`. -/
def constructIn (memory : Nat → Nat) (place : Nat) : Value → Nat → Nat
  | .root fields => write memory place fields
  | .derived base fields => write (constructIn memory place base) (place + (construct base).length) fields

theorem write_append (one other : List Nat) (memory : Nat → Nat) (place : Nat) :
    write memory place (one ++ other) = write (write memory place one) (place + one.length) other := by
  induction one generalizing memory place with
  | nil => rfl
  | cons value rest ih =>
    show write (fun at_ => if at_ = place then value else memory at_) (place + 1) (rest ++ other) =
      write (write (fun at_ => if at_ = place then value else memory at_) (place + 1) rest) (place + (rest.length + 1)) other
    rw [ih, show place + (rest.length + 1) = place + 1 + rest.length by omega]

/-- What is in the memory is the object `construct` gives, as if it had been copied there. -/
theorem in_place_it_is_the_same_object (value : Value) (memory : Nat → Nat) (place : Nat) :
    constructIn memory place value = write memory place (construct value) := by
  induction value with
  | root fields => rfl
  | derived base fields ih =>
    show write (constructIn memory place base) (place + (construct base).length) fields = write memory place (construct base ++ fields)
    rw [ih, write_append]

/-- Nothing beside the object is written. -/
theorem nothing_beside_it_is_written (values : List Nat) (memory : Nat → Nat) (place at_ : Nat)
    (beside : at_ < place ∨ place + values.length ≤ at_) : write memory place values at_ = memory at_ := by
  induction values generalizing memory place with
  | nil => rfl
  | cons value rest ih =>
    have length : (value :: rest).length = rest.length + 1 := rfl
    rw [length] at beside
    show write (fun x => if x = place then value else memory x) (place + 1) rest at_ = memory at_
    rw [ih _ _ (by omega)]
    exact ite_eq_right (by omega)

end FerroLean.Src.FerroUIIdentMacros.InPlace
