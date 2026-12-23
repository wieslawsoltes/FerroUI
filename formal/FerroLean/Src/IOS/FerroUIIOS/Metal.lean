/-!
  # FerroLean.Src.IOS.FerroUIIOS.Metal
-/

namespace FerroLean.Src.IOS.FerroUIIOS.Metal

inductive IosPixFmt | bgra | rgba deriving DecidableEq

def toFourCC : IosPixFmt → Nat
  | .bgra => 0x42475241
  | .rgba => 0x52474241

def fromFourCC (c : Nat) : Option IosPixFmt :=
  if c = 0x42475241 then some .bgra else if c = 0x52474241 then some .rgba else none

theorem ios_metal_iosurface_fourcc_bijection_and_dispose (f : IosPixFmt) :
    fromFourCC (toFourCC f) = some f ∧
    toFourCC .bgra ≠ toFourCC .rgba := by
  cases f <;> decide

end FerroLean.Src.IOS.FerroUIIOS.Metal
