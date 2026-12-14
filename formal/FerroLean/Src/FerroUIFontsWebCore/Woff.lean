/-!
  # FerroLean.Src.FerroUIFontsWebCore.Woff
-/

namespace FerroLean.Src.FerroUIFontsWebCore.Woff

def woffAlign4 (v : Nat) : Nat := ((v + 3) / 4) * 4

theorem woff_align4_idempotent_and_bounds (v : Nat) :
    woffAlign4 v % 4 = 0 ∧ v ≤ woffAlign4 v ∧ woffAlign4 v < v + 4 ∧
    woffAlign4 (woffAlign4 v) = woffAlign4 v := by
  unfold woffAlign4
  omega

end FerroLean.Src.FerroUIFontsWebCore.Woff
