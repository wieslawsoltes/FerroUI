/-!
  # FerroLean.Src.FerroUIBase.DirectAccessors

  The getter and the setter of a direct property are kept without the class they are for (`src/FerroUI.Base/direct_property.rs`): they take any
  object, and are right for objects of that class only. What finds and checks them is written once for all types of values, so it is the one
  place that has to make sure of it.

  * The accessors that are found for an object are those of a class it derives from, for values of the type that is asked for.
  * An object gets the ones of its own class at once where the property is that of the class.
  * A write goes to a setter or is refused, never both.
-/

namespace FerroLean.Src.FerroUIBase.DirectAccessors

structure Property where
  id : Nat
  /-- The class the accessors are for. -/
  owner : Nat
  type : Nat
  readOnly : Bool
  deriving DecidableEq

structure World where
  /-- `is_assignable_from`: the first is a class the second derives from, or the same. -/
  derives : Nat → Nat → Bool
  itself : ∀ c, derives c c = true
  /-- `direct_of`: the property a class has for an identity. -/
  registered : Nat → Nat → Option Property

/-- `property_on`. -/
def propertyOn (w : World) (class_ : Nat) (p : Property) : Option Property := match w.registered class_ p.id with
  | some found => if found.type = p.type ∧ w.derives found.owner class_ then some found else none
  | none => none

/-- `DirectPropertyBase::on`. -/
def accessors (w : World) (class_ : Nat) (p : Property) : Option Property := if p.owner = class_ then some p else propertyOn w class_ p

/-- Whatever is found has accessors for this object, and values of the type of the one that was asked for: the address may be read as that. -/
theorem found_for_the_object (w : World) (class_ : Nat) (p found : Property) (is : accessors w class_ p = some found) :
    w.derives found.owner class_ = true ∧ found.type = p.type := by
  unfold accessors at is
  split at is
  · rename_i same
    cases is
    exact ⟨by rw [same]; exact w.itself class_, rfl⟩
  · unfold propertyOn at is
    split at is
    · split at is
      · rename_i fine
        cases is
        exact ⟨fine.2, fine.1⟩
      · cases is
    · cases is

inductive Written where
  | setter (owner : Nat)
  | refused
  deriving DecidableEq

/-- `may_write` and the setter, for the very property that is given. -/
def write (w : World) (class_ : Nat) (p : Property) : Written :=
  if p.readOnly then .refused else if w.derives p.owner class_ then .setter p.owner else .refused

theorem written_to_its_class (w : World) (class_ : Nat) (p : Property) (owner : Nat) (is : write w class_ p = .setter owner) :
    w.derives owner class_ = true ∧ p.readOnly = false := by
  unfold write at is
  split at is
  · cases is
  · split at is
    · rename_i other fine
      cases is
      exact ⟨fine, by simpa using other⟩
    · cases is

/-- Counterexample: without the look at the class, a property that is not registered on the class of the object has a setter for another one. -/
theorem without_the_look_it_is_for_another :
    ∃ (w : World) (class_ : Nat) (p : Property), p.readOnly = false ∧ w.derives p.owner class_ = false :=
  ⟨⟨fun a b => a == b, by simp, fun _ _ => none⟩, 1, ⟨0, 2, 0, false⟩, rfl, by decide⟩

end FerroLean.Src.FerroUIBase.DirectAccessors
