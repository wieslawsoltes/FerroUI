/-!
  # FerroLean.Src.FerroUIControlsKeyTips.Root
-/

namespace FerroLean.Src.FerroUIControlsKeyTips.Root

-- 13. src/FerroUI.Controls.KeyTips (`key_tip_math.rs:L54-89`)
def keyTipLimit (v size room : Int) : Int := max 0 (min v (room - size))

theorem controls_keytips_limit_contained_and_idempotent (v size room : Int)
    (_hs : 0 ≤ size) (hfit : size ≤ room) :
    0 ≤ keyTipLimit v size room ∧
    keyTipLimit v size room + size ≤ room ∧
    keyTipLimit (keyTipLimit v size room) size room = keyTipLimit v size room := by
  unfold keyTipLimit
  omega

end FerroLean.Src.FerroUIControlsKeyTips.Root
