/-!
  # FerroLean.Src.FerroUIThemesWinUI.Accents
-/

namespace FerroLean.Src.FerroUIThemesWinUI.Accents

inductive PlatVar | light | dark deriving DecidableEq
inductive HcScheme | white | black deriving DecidableEq

def hcFallback (p : Option PlatVar) : HcScheme :=
  match p with | some .light => .white | _ => .black

def winuiSysKeys : List String :=
  ["SystemColorWindowTextColor", "SystemColorWindowColor", "SystemColorButtonFaceColor",
   "SystemColorButtonTextColor", "SystemColorHighlightColor", "SystemColorHighlightTextColor",
   "SystemColorHotlightColor", "SystemColorGrayTextColor"]

theorem winui_system_colors_variant_selection_and_eight_keys :
    hcFallback (some .light) = .white ∧
    hcFallback (some .dark) = .black ∧
    hcFallback none = .black ∧
    winuiSysKeys.length = 8 ∧ winuiSysKeys.Nodup := by
  decide

end FerroLean.Src.FerroUIThemesWinUI.Accents
