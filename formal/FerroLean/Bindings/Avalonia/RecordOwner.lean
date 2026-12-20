/-!
  # FerroLean.Bindings.Avalonia.RecordOwner

  The record of an element names its .NET object by the weak handle (`native/src/records.rs`). .NET may lose its object of
  an element that FerroUI keeps, and make another one when it meets the element again (`Existing`), while the release of
  the first one still waits for the UI thread. So an element has releases to come that are not of the object it has now.
-/

namespace FerroLean.Bindings.Avalonia.RecordOwner

structure Element where
  /-- `Record.data`. -/
  data : Option Nat
  /-- The objects of .NET that were made for it and not released yet. -/
  waiting : List Nat
  deriving DecidableEq, Repr

inductive Step where
  /-- A new object with the handle `h`: `ferro_avalonia_managed_attach`. -/
  | attach (h : Nat)
  /-- The release of the object with the handle `h`. -/
  | release (h : Nat)

/-- `asks`: the release takes the record only from its own object. -/
def step (asks : Bool) (e : Element) : Step → Element
  | .attach h => ⟨some h, h :: e.waiting⟩
  | .release h => ⟨if asks ∧ e.data ≠ some h then e.data else none, e.waiting.filter (· != h)⟩

def run (asks : Bool) (steps : List Step) : Element := steps.foldl (step asks) ⟨none, []⟩

/-- A release that does not ask: the second object lives, and FerroUI has forgotten it. No measure, no event, no change reaches it. -/
theorem a_late_release_takes_the_record_of_the_next_object :
    run false [.attach 1, .attach 2, .release 1] = ⟨none, [2]⟩ := by decide

/-- A release that asks, as `forget` does: the object that came last keeps its record until it is released itself. -/
theorem the_last_object_keeps_its_record (before after : List Step) (h : Nat)
    (mine : ∀ a ∈ after, ∃ other, a = .release other ∧ other ≠ h) :
    (run true (before ++ .attach h :: after)).data = some h := by
  suffices ∀ e, e.data = some h → (after.foldl (step true) e).data = some h by
    simpa [run, List.foldl_append] using this _ rfl
  clear before
  induction after with
  | nil => exact fun _ c => c
  | cons a rest ih =>
    intro e c
    obtain ⟨other, rfl, differs⟩ := mine a (by simp)
    refine ih (fun b hb => mine b (by simp [hb])) _ ?_
    have : e.data ≠ some other := by rw [c]; intro same; exact differs (Option.some.inj same).symm
    rw [step]
    simp only [true_and, ne_eq, this, not_false_eq_true, ite_true]
    exact c

/-- And its own release takes it. -/
theorem its_own_release_takes_the_record (e : Element) (h : Nat) (c : e.data = some h) :
    (step true e (.release h)).data = none := by simp [step, c]

end FerroLean.Bindings.Avalonia.RecordOwner
