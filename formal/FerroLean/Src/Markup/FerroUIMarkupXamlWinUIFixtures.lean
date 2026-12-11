/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlWinUIFixtures
-/

namespace FerroLean.MarkupXamlWinUI.Fixtures

def winuiFixtureDocs : List String :=
  ["Basic.xaml", "Compiled.xaml", "Functions.xaml", "Mode.xaml", "Relative.xaml"]

theorem winui_fixture_documents_5_pairwise_distinct :
    winuiFixtureDocs.length = 5 ∧ winuiFixtureDocs.Nodup := by
  decide

end FerroLean.MarkupXamlWinUI.Fixtures
