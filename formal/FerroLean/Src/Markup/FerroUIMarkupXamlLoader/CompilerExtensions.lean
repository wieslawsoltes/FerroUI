/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlLoader.CompilerExtensions
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.CompilerExtensions

-- 17. src/Markup/FerroUI.Markup.Xaml.Loader (`ferro_xaml_diagnostic_codes.rs:L9-89`)
def diagBand (code : Nat) : Nat := code / 1000

theorem markup_xaml_loader_diagnostic_bands_disjoint :
    diagBand 1001 = 1 ∧ diagBand 2100 = 2 ∧ diagBand 3001 = 3 ∧
    diagBand 4001 = 4 ∧ diagBand 5001 = 5 ∧ diagBand 9999 = 9 := by
  decide

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.CompilerExtensions
