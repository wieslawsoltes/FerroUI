/-!
  # FerroLean.Src.FerroUIControls.ContentOnDemand

  Items of a document that wait for the first reader (`templates/content_on_demand.rs`).

  An object holds its items and what a document has yet to add to them. Everything that reads or changes the items adds
  first what waits. Whoever does so finds the items the object would have had they been added where they are declared.
-/

namespace FerroLean.Src.FerroUIControls.ContentOnDemand

structure Owner (α : Type) where
  waiting : Option (List α)
  items : List α

/-- `ContentOnDemand::add_to`. -/
def Owner.filled {α : Type} (owner : Owner α) : Owner α :=
  match owner.waiting with
  | none => owner
  | some content => ⟨none, owner.items ++ content⟩

/-- `ContentOnDemand::leave`. -/
def Owner.leave {α : Type} (owner : Owner α) (content : List α) : Owner α := ⟨some content, owner.filled.items⟩

/-- The object of a document that adds the items where they are declared. -/
def Owner.add {α : Type} (owner : Owner α) (content : List α) : Owner α := ⟨none, owner.filled.items ++ content⟩

/-- Who reads the items finds those of an object that got them at once. -/
theorem a_reader_finds_the_items_of_the_document {α : Type} (owner : Owner α) (content : List α) :
    (owner.leave content).filled = owner.add content := rfl

/-- The second reader adds nothing. -/
theorem the_second_reader_adds_nothing {α : Type} (owner : Owner α) : owner.filled.filled = owner.filled := by
  cases owner with
  | mk waiting items => cases waiting <;> rfl

/-- The items of two documents come in the order of the documents. -/
theorem documents_keep_their_order {α : Type} (owner : Owner α) (first second : List α) :
    ((owner.leave first).leave second).filled.items = owner.filled.items ++ first ++ second := rfl

/-- `on_demand::start_of_last`: the elements at the end of what a document adds can wait, and those before them are there. -/
theorem the_last_elements_can_wait {α : Type} (owner : Owner α) (before last : List α) :
    ((owner.add before).leave last).filled = owner.add (before ++ last) := by
  simp [Owner.add, Owner.leave, Owner.filled, List.append_assoc]

end FerroLean.Src.FerroUIControls.ContentOnDemand
