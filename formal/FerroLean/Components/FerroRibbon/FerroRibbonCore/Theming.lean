/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonCore.Theming
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.Theming

def packArgb (a r g b : Nat) : Nat := a * 16777216 + r * 65536 + g * 256 + b
def unpackArgb (v : Nat) : Nat × Nat × Nat × Nat :=
  ((v / 16777216) % 256, (v / 65536) % 256, (v / 256) % 256, v % 256)

theorem ribbon_color_argb_pack_unpack_exact_bijection (a r g b : Nat)
    (ha : a < 256) (hr : r < 256) (hg : g < 256) (hb : b < 256) :
    unpackArgb (packArgb a r g b) = (a, r, g, b) := by
  unfold unpackArgb packArgb
  simp only [Prod.mk.injEq]
  omega

end FerroLean.Components.FerroRibbon.FerroRibbonCore.Theming
