import FerroLean.Src.FerroUICApi.SelectedFunctions

/-!
  # FerroLean.Src.FerroUICApiControls.SelectedFunctions

  The build script of the crate of the controls selects the generated functions a library calls.
-/

namespace FerroLean.Src.FerroUICApiControls.SelectedFunctions
open FerroLean.Src.FerroUICApi.SelectedFunctions

/-- The structs and the conversions of enumerations stay, whatever is called. -/
theorem what_is_no_function_stays (source : List Item) (names : List String) (i : Item) (here : i ∈ source) (none_ : i.function = none) :
    i ∈ select source names := by
  simp [select, keeps, here, none_]

end FerroLean.Src.FerroUICApiControls.SelectedFunctions
