/-!
  # FerroLean.Src.FerroUIControlsColorPicker.RootPart01
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.RootPart01

-- 7. src/FerroUI.Controls.ColorPicker (`helpers/color_helper.rs:L27-44`)
def rec709LumaScaled (r g b : Nat) : Nat := 2126 * r + 7152 * g + 722 * b

theorem controls_colorpicker_rec709_unity_and_monotone (r1 g1 b1 r2 g2 b2 : Nat)
    (hr : r1 ≤ r2) (hg : g1 ≤ g2) (hb : b1 ≤ b2) :
    rec709LumaScaled 1 1 1 = 10000 ∧
    rec709LumaScaled 0 0 0 = 0 ∧
    rec709LumaScaled r1 g1 b1 ≤ rec709LumaScaled r2 g2 b2 := by
  unfold rec709LumaScaled
  omega

end FerroLean.Src.FerroUIControlsColorPicker.RootPart01
