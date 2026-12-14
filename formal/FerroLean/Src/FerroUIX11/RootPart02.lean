/-!
  # FerroLean.Src.FerroUIX11.RootPart02
-/

namespace FerroLean.Src.FerroUIX11.RootPart02

def x11BufLen (w h : Int) : Nat := (max w 0).toNat * (max h 0).toNat * 4

theorem x11_bgra8888_pixel_buffer_alignment_and_zero_guard (w h : Int) :
    x11BufLen w h % 4 = 0 ∧
    x11BufLen w h / 4 = (max w 0).toNat * (max h 0).toNat ∧
    (w ≤ 0 ∨ h ≤ 0 → x11BufLen w h = 0) := by
  unfold x11BufLen
  refine ⟨Nat.mul_mod_left _ _, Nat.mul_div_cancel _ (by decide), ?_⟩
  rintro (hw | hh)
  · have : (max w 0).toNat = 0 := by omega
    simp [this]
  · have : (max h 0).toNat = 0 := by omega
    simp [this]

end FerroLean.Src.FerroUIX11.RootPart02
