/-!
  # FerroLean.Src.FerroUIFreeDesktop.RootPart01
-/

namespace FerroLean.Src.FerroUIFreeDesktop.RootPart01

/-- `FreeDesktop` `AT-SPI` `relative_to`: translating origin preserves exact `(width, height)`. -/
def atSpiRelativeTo (x y w h ox oy : Int) : Int × Int × Int × Int := (x - ox, y - oy, w, h)

theorem freedesktop_relative_to_preserves_size (x y w h ox oy : Int) :
    let (_, _, w', h') := atSpiRelativeTo x y w h ox oy
    w' = w ∧ h' = h := ⟨rfl, rfl⟩

end FerroLean.Src.FerroUIFreeDesktop.RootPart01
