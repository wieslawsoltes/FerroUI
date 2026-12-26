/-!
  # src/Markup/FerroUI.Markup.Xaml.Loader :: Documents of another runtime (`runtime/foreign.rs`)

  A host gives a group of documents and asks for each by its index. The sources the compiler gets are in the order
  of the documents, one without a name gets its index as one, and an index past the group is an error.
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.ForeignDocuments

structure Document where
  xaml : String
  name : Option String
  deriving DecidableEq, Repr

structure Source where
  xaml : String
  name : String
  deriving DecidableEq, Repr

/-- `ForeignGroup::new`: the documents as sources. -/
def sourcesOf (documents : List Document) : List Source :=
  documents.zipIdx.map (fun (d, index) => ⟨d.xaml, d.name.getD s!"runtimexaml{index}"⟩)

/-- `build`, `populate` and `root_type`: `get(index).ok_or_else(missing)`. -/
def find {α : Type} (group : List α) (index : Nat) : Except String α :=
  match group[index]? with
  | some one => .ok one
  | none => .error "The group has no such document"

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/runtime/foreign.rs`: each index finds the document that was given there,
    with its own name if it has one, and an index past them is refused. -/
theorem foreign_group_finds_each_document_at_its_index (documents : List Document) (index : Nat) :
    (∀ d, documents[index]? = some d →
      find (sourcesOf documents) index = .ok ⟨d.xaml, d.name.getD s!"runtimexaml{index}"⟩) ∧
    (documents.length ≤ index → find (sourcesOf documents) index = .error "The group has no such document") := by
  constructor
  · intro d here
    simp [find, sourcesOf, here]
  · intro past
    simp [find, sourcesOf, past]

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.ForeignDocuments
