/-!
  # FerroLean.Src.FerroUIMediaVideoApple.Native
-/

namespace FerroLean.Src.FerroUIMediaVideoApple.Native

def cleanRectFlipY (bigH y h : Nat) : Nat := bigH - (y + h)

theorem apple_video_clean_rect_y_flip_involution (bigH y h : Nat) (hfit : y + h ≤ bigH) :
    cleanRectFlipY bigH y h + h ≤ bigH ∧
    cleanRectFlipY bigH (cleanRectFlipY bigH y h) h = y := by
  unfold cleanRectFlipY
  omega

end FerroLean.Src.FerroUIMediaVideoApple.Native
