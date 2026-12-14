/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.FerroUIMarkupXamlWinUIFixtures
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.FerroUIMarkupXamlWinUIFixtures

def winuiFixtureDocs : List String :=
  ["Basic.xaml", "Compiled.xaml", "Functions.xaml", "Mode.xaml", "Relative.xaml"]

theorem winui_fixture_documents_5_pairwise_distinct :
    winuiFixtureDocs.length = 5 ∧ winuiFixtureDocs.Nodup := by
  decide

end FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.FerroUIMarkupXamlWinUIFixtures
