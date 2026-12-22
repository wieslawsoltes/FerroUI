/-!
  # FerroLean.Bindings.Avalonia.ValuesByPlace

  What FerroUI got from .NET it names by its place, and .NET has the object there.

  A converter (`ferro_avalonia_convert`) gets values that FerroUI makes of the forms of .NET, each at an address of its own, and after them the
  parameter. An answer that is one of them (`form_of`) goes back as its place, found by its address and not by what it is equal to: .NET has the
  object it gave, and no copy.

  A class of a crate beside the controls (`ferro_avalonia_type_beside`) has the next number after those that are known, whenever its crate is
  asked for first. .NET finds the class of an object by that number.
-/

namespace FerroLean.Bindings.Avalonia.ValuesByPlace

/-- The place of what is at an address, the first one (`Iterator::position`). -/
def placeOf (address : Nat) : List Nat → Option Nat
  | [] => none
  | one :: rest => if one = address then some 0 else (placeOf address rest).map (· + 1)

theorem place_of_the_one_there (all : List Nat) (alone : all.Nodup) :
    ∀ (place address : Nat), all[place]? = some address → placeOf address all = some place := by
  induction all with
  | nil => intro place address there; simp at there
  | cons one rest ih =>
    intro place address there
    have ⟨other, others⟩ := List.nodup_cons.mp alone
    cases place with
    | zero => simp_all [placeOf]
    | succ place =>
      simp only [List.getElem?_cons_succ] at there
      have differs : one ≠ address := fun same => other (same ▸ List.mem_of_getElem? there)
      simp [placeOf, differs, ih others place address there]

theorem no_place_of_another (all : List Nat) (address : Nat) (absent : address ∉ all) : placeOf address all = none := by
  induction all with
  | nil => rfl
  | cons one rest ih =>
    simp only [List.mem_cons, not_or] at absent
    simp [placeOf, Ne.symm absent.1, ih absent.2]

theorem a_place_stays (all more : List Nat) (address : Nat) :
    ∀ place, placeOf address all = some place → placeOf address (all ++ more) = some place := by
  induction all with
  | nil => intro place is; simp [placeOf] at is
  | cons one rest ih =>
    intro place is
    simp only [placeOf, List.cons_append] at is ⊢
    split at is
    · simp_all
    · rename_i differs
      simp only [differs, ite_false]
      cases found : placeOf address rest with
      | none => simp [found] at is
      | some at_ => simp_all [ih at_ found]

/-- What a converter answers: no value, that nothing is to be done, or a value at an address. -/
inductive Answer where
  | unset
  | nothing
  | value (address : Nat)

/-- What .NET is told of it (`UNSET`, `GIVEN`, `NOTHING`, or a value). -/
inductive Form where
  | unset
  | given (place : Nat)
  | nothing
  | value (address : Nat)

/-- `form_of`. `all` are the addresses of the values and of the parameter. -/
def tell (all : List Nat) : Answer → Form
  | .unset => .unset
  | .nothing => .nothing
  | .value address => (placeOf address all).elim (.value address) .given

/-- What the caller in .NET has: an object of its own, or one that is made of a value of FerroUI. -/
inductive Result (Object : Type) where
  | unset
  | nothing
  | own (object : Object)
  | made (address : Nat)
  deriving DecidableEq

def taken {Object : Type} (objects : List Object) : Form → Result Object
  | .unset => .unset
  | .nothing => .nothing
  | .given place =>
    match objects[place]? with
    | some object => .own object
    | none => .unset
  | .value address => .made address

/-- A converter that gives back what it got gives .NET the same object. -/
theorem a_value_that_comes_back_is_the_same_object {Object : Type} (given : List Object) (all : List Nat) (alone : all.Nodup)
    (place address : Nat) (object : Object) (made : all[place]? = some address) (of : given[place]? = some object) :
    taken given (tell all (.value address)) = .own object := by
  simp [tell, place_of_the_one_there all alone place address made, taken, of]

/-- The parameter comes after the values, however many there are. -/
theorem the_parameter_comes_back_as_well {Object : Type} (values : List Object) (parameter : Object) (all : List Nat) (last : Nat)
    (alone : (all ++ [last]).Nodup) (same : all.length = values.length) :
    taken (values ++ [parameter]) (tell (all ++ [last]) (.value last)) = .own parameter :=
  a_value_that_comes_back_is_the_same_object _ _ alone all.length last parameter (by simp) (by simp [same])

/-- What a converter makes is not taken for one of the values it got. -/
theorem a_new_value_is_none_of_them {Object : Type} (given : List Object) (all : List Nat) (address : Nat) (isNew : address ∉ all) :
    taken given (tell all (.value address)) = .made address := by
  simp [tell, no_place_of_another all address isNew, taken]

/-- Counterexample: found by what they are equal to, two values that are equal have one place, and .NET gets the first object for the second. -/
theorem equal_values_would_be_one_object : taken ["first", "second"] (tell [5, 5] (.value 5)) = .own "first" := by
  simp [tell, placeOf, taken]

/-- .NET has the class of an object by its number, however many classes become known after it was asked for the number. -/
theorem an_object_has_its_own_class (known later : List Nat) (alone : (known ++ later).Nodup) (number name : Nat)
    (asked : placeOf name known = some number) (of : Nat) (is : (known ++ later)[number]? = some of) : of = name := by
  have there := place_of_the_one_there _ alone number of is
  have stays := a_place_stays known later name number asked
  by_cases same : of = name
  · exact same
  · have found : ∀ (all : List Nat) (one place : Nat), placeOf one all = some place → all[place]? = some one := by
      intro all
      induction all with
      | nil => intro one place is; simp [placeOf] at is
      | cons first rest ih =>
        intro one place is
        simp only [placeOf] at is
        split at is
        · next same => subst same; cases is; simp
        · cases found : placeOf one rest with
          | none => simp [found] at is
          | some at_ =>
            simp only [found, Option.map_some, Option.some.injEq] at is
            subst is
            simpa using ih one at_ found
    have last := found _ name number stays
    rw [is] at last
    exact Option.some.inj last

end FerroLean.Bindings.Avalonia.ValuesByPlace
