/-!
  # FerroLean.Bindings.Avalonia.KnownPlaces

  .NET has one object for an object of FerroUI, which FerroUI finds by the place of that in memory (`bindings/avalonia/native/src/known.rs`).
  A place is used again when its object is gone. So what is known of a place holds it: the object may go, and its place stays taken until
  what is known of it goes as well. Whoever asks for an object that is there gets what was recorded for that one, and never what was
  recorded for one that was at its place before.
-/

namespace FerroLean.Bindings.Avalonia.KnownPlaces

structure State where
  /-- Whose place it is, also when the object is gone and the place is held. -/
  owner : Nat → Option Nat := fun _ => none
  isThere : Nat → Bool := fun _ => false
  /-- What is known of a place: the object it was recorded for, and the weak handle of .NET. -/
  known : Nat → Option (Nat × Nat) := fun _ => none

def put {α : Type} (f : Nat → α) (at_ : Nat) (value : α) : Nat → α := fun x => if x = at_ then value else f x

inductive Act where
  /-- An object is made at a place nobody has. -/
  | make (object place : Nat)
  /-- Nobody has an object any more. -/
  | gone (place : Nat)
  /-- .NET gives the weak handle of its object for one that is there. -/
  | record (place weak : Nat)
  /-- What is known of an object that is gone goes, and the place with it. -/
  | sweep (place : Nat)

/-- `holds`: what is known of a place keeps it from being used again. -/
def step (holds : Bool) (s : State) : Act → State
  | .make object place => match s.owner place with
    | some _ => s
    | none => { s with owner := put s.owner place (some object), isThere := put s.isThere place true }
  | .gone place =>
    { s with isThere := put s.isThere place false,
             owner := if holds = true ∧ s.known place ≠ none then s.owner else put s.owner place none }
  | .record place weak => match s.owner place, s.isThere place with
    | some object, true => { s with known := put s.known place (some (object, weak)) }
    | _, _ => s
  | .sweep place => if s.isThere place = true then s else { s with known := put s.known place none, owner := put s.owner place none }

/-- What is known of a place was recorded for the object whose place it is. -/
def Fits (s : State) : Prop := ∀ place object weak, s.known place = some (object, weak) → s.owner place = some object

theorem put_same {α : Type} (f : Nat → α) (at_ : Nat) (value : α) : put f at_ value at_ = value := by simp [put]

theorem put_other {α : Type} (f : Nat → α) (at_ x : Nat) (value : α) (other : x ≠ at_) : put f at_ value x = f x := by simp [put, other]

theorem step_fits (s : State) (act : Act) (fits : Fits s) : Fits (step true s act) := by
  intro place object weak known
  cases act with
  | make made at_ =>
    cases is : s.owner at_ with
    | some _ =>
      have same : step true s (.make made at_) = s := by simp only [step, is]
      rw [same] at known ⊢
      exact fits place object weak known
    | none =>
      have after : step true s (.make made at_) = { s with owner := put s.owner at_ (some made), isThere := put s.isThere at_ true } := by
        simp only [step, is]
      rw [after] at known ⊢
      have was := fits place object weak known
      by_cases here : place = at_
      · rw [here, is] at was; cases was
      · exact (put_other _ _ _ _ here).trans was
  | gone at_ =>
    have was := fits place object weak known
    show (if true = true ∧ s.known at_ ≠ none then s.owner else put s.owner at_ none) place = some object
    by_cases held : true = true ∧ s.known at_ ≠ none
    · rw [ite_eq_left held]; exact was
    · rw [ite_eq_right held]
      by_cases here : place = at_
      · refine absurd ⟨rfl, fun nothing => ?_⟩ held
        have known : s.known place = some (object, weak) := known
        rw [here, nothing] at known; cases known
      · exact (put_other _ _ _ _ here).trans was
  | record at_ given =>
    cases owned : s.owner at_ with
    | none =>
      have same : step true s (.record at_ given) = s := by simp only [step, owned]
      rw [same] at known ⊢
      exact fits place object weak known
    | some mine =>
      cases there : s.isThere at_ with
      | false =>
        have same : step true s (.record at_ given) = s := by simp only [step, owned, there]
        rw [same] at known ⊢
        exact fits place object weak known
      | true =>
        have after : step true s (.record at_ given) = { s with known := put s.known at_ (some (mine, given)) } := by simp only [step, owned, there]
        rw [after] at known ⊢
        by_cases here : place = at_
        · have known : put s.known at_ (some (mine, given)) place = some (object, weak) := known
          rw [here, put_same] at known
          cases known
          rw [here]; exact owned
        · exact fits place object weak ((put_other _ _ _ _ here).symm.trans known)
  | sweep at_ =>
    cases there : s.isThere at_ with
    | true =>
      have same : step true s (.sweep at_) = s := by simp [step, there]
      rw [same] at known ⊢
      exact fits place object weak known
    | false =>
      have after : step true s (.sweep at_) = { s with known := put s.known at_ none, owner := put s.owner at_ none } := by
        simp [step, there]
      rw [after] at known ⊢
      by_cases here : place = at_
      · have known : put s.known at_ none place = some (object, weak) := known
        rw [here, put_same] at known; cases known
      · have was := fits place object weak ((put_other _ _ _ _ here).symm.trans known)
        exact (put_other _ _ _ _ here).trans was

/-- For every history: what is found by the place of an object was recorded for that object. -/
theorem found_for_the_object_that_is_there (acts : List Act) (place object other weak : Nat)
    (owned : (acts.foldl (step true) {}).owner place = some object) (known : (acts.foldl (step true) {}).known place = some (other, weak)) :
    other = object := by
  suffices all : ∀ s, Fits s → Fits (acts.foldl (step true) s) by
    have is := all {} (fun _ _ _ known => by cases known) place other weak known
    exact Option.some.inj (is.symm.trans owned)
  clear owned known
  induction acts with
  | nil => exact fun _ fits => fits
  | cons act rest ih => exact fun s fits => ih _ (step_fits s act fits)

/-- An object, what is known of it, its end, and another one at its place. -/
def reused (holds : Bool) : State := [Act.make 1 7, .record 7 100, .gone 7, .make 2 7].foldl (step holds) {}

/-- Counterexample: where nothing holds the place, the object of .NET for one that is gone is found for the next one at its place. -/
theorem without_the_hold_it_is_of_another_one : (reused false).owner 7 = some 2 ∧ (reused false).known 7 = some (1, 100) := by decide

end FerroLean.Bindings.Avalonia.KnownPlaces
