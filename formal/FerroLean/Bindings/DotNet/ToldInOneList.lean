/-!
  # FerroLean.Bindings.DotNet.ToldInOneList

  A value of .NET that others inherit (`bindings/dotnet/native/src/heirs.rs`). The original tells those below one after the other, and looks at each turn whether the next one
  has a value of its own. FerroUI makes the list of those who have none and gives it to .NET in one call. .NET ends the list after a handler that changed who has a value
  of its own, and those after it are told one by one.

  Objects are numbers in the order the way down reaches them; `owns` says who has a value of its own.
-/

namespace FerroLean.Bindings.DotNet.ToldInOneList

abbrev Owns := Nat → Bool

/-- What the handlers of an object make of who has a value of its own. -/
abbrev Handlers := Nat → Owns → Owns

/-- The original: each one is looked at when its turn comes. -/
def oneByOne (handlers : Handlers) : List Nat → Owns → List Nat
  | [], _ => []
  | object :: rest, owns => if owns object then oneByOne handlers rest owns else object :: oneByOne handlers rest (handlers object owns)

/-- One list, made before the first is told. It ends after an object whose handlers changed something, and the way goes on from there. -/
def inOneList (handlers : Handlers) (isChanged : Nat → Bool) : List Nat → Owns → List Nat
  | [], _ => []
  | object :: rest, owns =>
    if owns object then inOneList handlers isChanged rest owns
    else object :: (if isChanged object then oneByOne handlers rest (handlers object owns) else inOneList handlers isChanged rest owns)

/-- Whatever handlers do, the same objects are told in the same order, as long as a change is seen where there was one. -/
theorem told_as_by_the_original (handlers : Handlers) (isChanged : Nat → Bool)
    (seen : ∀ object owns, isChanged object = false → handlers object owns = owns) (below : List Nat) (owns : Owns) :
    inOneList handlers isChanged below owns = oneByOne handlers below owns := by
  induction below generalizing owns with
  | nil => rfl
  | cons object rest later =>
    rw [inOneList, oneByOne]
    split
    · exact later owns
    · cases h : isChanged object with
      | true => rfl
      | false => simp only [seen object owns h, later owns, Bool.false_eq_true, ite_false]

/-- Where no handler changes who has a value, the list has all who have none, and one call tells them. -/
theorem all_in_one_call (handlers : Handlers) (below : List Nat) (owns : Owns) :
    inOneList handlers (fun _ => false) below owns = below.filter (fun object => !owns object) := by
  induction below with
  | nil => rfl
  | cons object rest later =>
    unfold inOneList
    cases h : owns object <;> simp [h, later]

/-- Counterexample: a list that did not end would tell one that got a value of its own meanwhile. -/
theorem a_list_that_goes_on_tells_too_many :
    [0, 1].filter (fun object => !(fun _ : Nat => false) object) ≠ oneByOne (fun object owns other => owns other || (object == 0 && other == 1)) [0, 1] (fun _ => false) := by
  decide

end FerroLean.Bindings.DotNet.ToldInOneList
