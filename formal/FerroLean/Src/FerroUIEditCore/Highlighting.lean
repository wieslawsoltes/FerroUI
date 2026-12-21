/-!
  # FerroLean.Src.FerroUIEditCore.Highlighting
-/

namespace FerroLean.Src.FerroUIEditCore.Highlighting

theorem highlighted_line_boundary_split_conserves_span (s b e : Nat)
    (hsb : s < b) (hbe : b < e) :
    0 < b - s ∧ 0 < e - b ∧ (b - s) + (e - b) = e - s := by
  omega

end FerroLean.Src.FerroUIEditCore.Highlighting
