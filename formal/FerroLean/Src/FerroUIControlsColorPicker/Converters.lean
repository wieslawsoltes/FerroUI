/-!
  # FerroLean.Src.FerroUIControlsColorPicker.Converters
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.Converters

def packLead (a r g b : Nat) : Nat := a * 16777216 + r * 65536 + g * 256 + b
def packTrail (a r g b : Nat) : Nat := r * 16777216 + g * 65536 + b * 256 + a
def unpackLead (v : Nat) : Nat × Nat × Nat × Nat :=
  ((v / 16777216) % 256, (v / 65536) % 256, (v / 256) % 256, v % 256)
def unpackTrail (v : Nat) : Nat × Nat × Nat × Nat :=
  (v % 256, (v / 16777216) % 256, (v / 65536) % 256, (v / 256) % 256)

theorem color_to_hex_leading_trailing_pack_bijection (a r g b : Nat)
    (ha : a < 256) (hr : r < 256) (hg : g < 256) (hb : b < 256) :
    unpackLead (packLead a r g b) = (a, r, g, b) ∧
    unpackTrail (packTrail a r g b) = (a, r, g, b) := by
  unfold unpackLead packLead unpackTrail packTrail
  simp only [Prod.mk.injEq]
  omega

end FerroLean.Src.FerroUIControlsColorPicker.Converters
