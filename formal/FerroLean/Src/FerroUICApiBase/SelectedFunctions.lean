import FerroLean.Src.FerroUICApi.SelectedFunctions

/-!
  # FerroLean.Src.FerroUICApiBase.SelectedFunctions

  The build script of the crate of the base selects the generated functions a library calls.
-/

namespace FerroLean.Src.FerroUICApiBase.SelectedFunctions
open FerroLean.Src.FerroUICApi.SelectedFunctions

/-- Every function that is called is there, with its text as it was generated. -/
theorem a_function_that_is_called_is_there (source : List Item) (names : List String) (i : Item) (name : String) (here : i ∈ source)
    (is_ : i.function = some name) (called : name ∈ names) : i ∈ select source names := by
  simp [select, keeps, here, is_, called]

end FerroLean.Src.FerroUICApiBase.SelectedFunctions
