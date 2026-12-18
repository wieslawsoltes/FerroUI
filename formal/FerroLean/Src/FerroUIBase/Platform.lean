/-!
  # FerroLean.Src.FerroUIBase.Platform
-/

namespace FerroLean.Src.FerroUIBase.Platform

def allPixelBpp : List (Nat × Bool) :=
  [(16,false),(24,false),(32,false),(32,true),(32,true),(16,false),(24,false),
   (32,false),(8,false),(8,false),(64,true),(16,false),(32,false),(64,false),(32,false),(1,false)]

theorem pixel_format_bpp_pos_and_alpha_byte_aligned :
    allPixelBpp.length = 16 ∧
    allPixelBpp.all (fun p => 1 ≤ p.1 && p.1 ≤ 64 && (!p.2 || (32 ≤ p.1 && p.1 % 8 == 0))) = true := by
  decide

end FerroLean.Src.FerroUIBase.Platform
