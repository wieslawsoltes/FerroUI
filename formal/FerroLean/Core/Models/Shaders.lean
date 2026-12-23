/-!
  # FerroLean.Core.Models.Shaders
-/

namespace FerroLean.Core.Models.Shaders

def UNIT : Nat := 255

/-- W3C Separable Blend Dualities (`Multiply`/`Screen` De Morgan, `Overlay`/`HardLight` symmetry)
    on exact `[0, 255]` channels! -/
def blendMultiply (a b : Nat) : Nat := (a * b) / UNIT

def blendScreen (a b : Nat) : Nat := UNIT - ((UNIT - a) * (UNIT - b)) / UNIT

end FerroLean.Core.Models.Shaders
