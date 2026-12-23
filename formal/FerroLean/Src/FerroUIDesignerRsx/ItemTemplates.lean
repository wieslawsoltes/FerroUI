/-!
  # FerroLean.Src.FerroUIDesignerRsx.ItemTemplates
-/

namespace FerroLean.Src.FerroUIDesignerRsx.ItemTemplates

def isViewRsx (segs : List (String × Bool)) : Bool :=
  segs == [("ferroui_view", false), ("rsx", false)] ||
  segs == [("ferroui_view", false), ("prelude", false), ("rsx", false)]

theorem rsx_view_macro_path_exact_two_accepted_forms :
    isViewRsx [("ferroui_view", false), ("rsx", false)] = true ∧
    isViewRsx [("ferroui_view", false), ("prelude", false), ("rsx", false)] = true ∧
    isViewRsx [("ferroui_view", true), ("rsx", false)] = false ∧
    isViewRsx [("other", false), ("rsx", false)] = false := by
  decide

end FerroLean.Src.FerroUIDesignerRsx.ItemTemplates
