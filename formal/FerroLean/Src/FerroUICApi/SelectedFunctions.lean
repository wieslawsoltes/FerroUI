/-!
  # FerroLean.Src.FerroUICApi.SelectedFunctions

  A library compiles the generated functions it calls only (`selected_functions.rs`, the build script of the crates
  with generated functions). The generated file is a list of items; `select` keeps a function when its name is in one of
  the files that are named, and everything that is no function.
-/

namespace FerroLean.Src.FerroUICApi.SelectedFunctions

/-- An item of the generated file: the name when it is a function of the C ABI, and its text with what is above it. -/
structure Item where
  function : Option String
  text : String
  deriving DecidableEq, Repr

def keeps (names : List String) (i : Item) : Bool := match i.function with
  | none => true
  | some name => names.contains name
def select (source : List Item) (names : List String) : List Item := source.filter (keeps names)

/-- Nothing is there that was not generated, or that nobody names. -/
theorem nothing_else_is_there (source : List Item) (names : List String) (i : Item) (h : i ∈ select source names) :
    i ∈ source ∧ ∀ name, i.function = some name → name ∈ names := by
  simp only [select, List.mem_filter, keeps] at h
  refine ⟨h.1, fun name is_ => ?_⟩
  simpa [is_] using h.2

end FerroLean.Src.FerroUICApi.SelectedFunctions
