/-!
  # FerroLean.Src.IOS.FerroUIIOS.Eagl
-/

namespace FerroLean.Src.IOS.FerroUIIOS.Eagl

def swizzleRB (p : UInt8 × UInt8 × UInt8 × UInt8) : UInt8 × UInt8 × UInt8 × UInt8 :=
  (p.2.2.1, p.2.1, p.1, p.2.2.2)

def flipRow (h y : Nat) : Nat := h - 1 - y

theorem ios_eagl_vertical_flip_and_bgra_swizzle_involutions
    (p : UInt8 × UInt8 × UInt8 × UInt8) (h y : Nat) (hy : y < h) :
    swizzleRB (swizzleRB p) = p ∧
    (swizzleRB p).2.1 = p.2.1 ∧ (swizzleRB p).2.2.2 = p.2.2.2 ∧
    flipRow h y < h ∧ flipRow h (flipRow h y) = y := by
  refine ⟨rfl, rfl, rfl, by unfold flipRow; omega, by unfold flipRow; omega⟩

end FerroLean.Src.IOS.FerroUIIOS.Eagl
