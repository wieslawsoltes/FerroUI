/-!
  # FerroLean.Src.FerroUIX11.Glx
-/

namespace FerroLean.Src.FerroUIX11.Glx

def glxBufBits : List Nat := [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80]
def glxDrawBits : List Nat := [1, 2, 4]

theorem glx_buffer_drawable_and_profile_bitmasks_disjoint :
    glxBufBits.foldl (· ||| ·) 0 = 0xFF ∧
    glxDrawBits.foldl (· ||| ·) 0 = 0x7 ∧
    (glxBufBits.all fun a => glxBufBits.all fun b => !(a != b) || (a &&& b) == 0) = true ∧
    (glxDrawBits.all fun a => glxDrawBits.all fun b => !(a != b) || (a &&& b) == 0) = true := by
  decide

end FerroLean.Src.FerroUIX11.Glx
