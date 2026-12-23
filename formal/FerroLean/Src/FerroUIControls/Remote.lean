/-!
  # FerroLean.Src.FerroUIControls.Remote
-/

namespace FerroLean.Src.FerroUIControls.Remote

def fbBpp (is565 : Bool) : Nat := if is565 then 2 else 4
def fbStride (is565 : Bool) (w h : Nat) : Nat := if w == 0 || h == 0 then 0 else w * fbBpp is565

theorem remote_framebuffer_bpp_even_and_stride_zero_iff (is565 : Bool) (w h : Nat) :
    fbBpp is565 % 2 = 0 ∧
    fbStride is565 w h % fbBpp is565 = 0 ∧
    (fbStride is565 w h = 0 ↔ w = 0 ∨ h = 0) := by
  unfold fbStride fbBpp
  cases is565 <;> by_cases hw : w = 0 <;> by_cases hh : h = 0 <;> simp [hw, hh] <;> omega

end FerroLean.Src.FerroUIControls.Remote
