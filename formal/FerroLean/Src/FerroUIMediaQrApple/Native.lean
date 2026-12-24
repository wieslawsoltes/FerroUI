/-!
  # FerroLean.Src.FerroUIMediaQrApple.Native
-/

namespace FerroLean.Src.FerroUIMediaQrApple.Native

def qrStatus (count encodedLen : Nat) : Nat :=
  if count > 64 ∨ encodedLen > 1048576 then 2 else 0

def flipY (scale y : Nat) : Nat := scale - y

theorem apple_qr_limits_and_vision_y_flip_involution (count encodedLen scale y : Nat) (hy : y ≤ scale) :
    (qrStatus count encodedLen = 0 ↔ count ≤ 64 ∧ encodedLen ≤ 1048576) ∧
    flipY scale y ≤ scale ∧
    flipY scale (flipY scale y) = y := by
  unfold qrStatus flipY
  refine ⟨?_, by omega, by omega⟩
  split <;> omega

end FerroLean.Src.FerroUIMediaQrApple.Native
