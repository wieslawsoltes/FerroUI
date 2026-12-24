/-!
  # FerroLean.Src.Pretext.FerroUIPretextContracts.Root
-/

namespace FerroLean.Src.Pretext.FerroUIPretextContracts.Root

-- 14. src/Pretext/FerroUI.Pretext.Contracts (`pretext_font_descriptor.rs:L10-31`)
def normFontFamily (fam : String) : String :=
  if fam.toList.all (fun c => c == ' ' || c == '\t') then "Arial" else fam

theorem pretext_contracts_default_family_nonempty :
    normFontFamily "" = "Arial" ∧ normFontFamily "   " = "Arial" ∧ !(normFontFamily "Inter").isEmpty := by
  decide

end FerroLean.Src.Pretext.FerroUIPretextContracts.Root
