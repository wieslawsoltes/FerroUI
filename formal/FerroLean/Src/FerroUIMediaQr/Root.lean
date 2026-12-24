/-!
  # FerroLean.Src.FerroUIMediaQr.Root
-/

namespace FerroLean.Src.FerroUIMediaQr.Root

/-- `Media.Qr` `AnalysisPlane::validate`:
    validates `w > 0, h > 0, pxStride > 0, w ≤ 1280, h ≤ 720`, `(w - 1)*pxStride + 1 ≤ rowStride`,
    and `(h - 1)*rowStride + row ≤ dataLen`, guaranteeing EVERY pixel `(x, y)` indexes `< dataLen`! -/
def qrPlaneValid (w h rowStride pxStride dataLen : Nat) : Bool :=
  w > 0 && h > 0 && pxStride > 0 && w ≤ 1280 && h ≤ 720 &&
  (w - 1) * pxStride + 1 ≤ rowStride &&
  (h - 1) * rowStride + ((w - 1) * pxStride + 1) ≤ dataLen

theorem media_qr_plane_pixel_in_bounds (w h rowStride pxStride dataLen x y : Nat)
    (hValid : qrPlaneValid w h rowStride pxStride dataLen = true)
    (hx : x < w) (hy : y < h) :
    y * rowStride + x * pxStride < dataLen := by
  unfold qrPlaneValid at hValid
  simp only [Bool.and_eq_true, decide_eq_true_eq] at hValid
  rcases hValid with ⟨⟨⟨⟨⟨⟨_, _⟩, _⟩, _⟩, _⟩, _⟩, hReq⟩
  have hx' : x ≤ w - 1 := by omega
  have hy' : y ≤ h - 1 := by omega
  have h1 : x * pxStride ≤ (w - 1) * pxStride := Nat.mul_le_mul_right pxStride hx'
  have h2 : y * rowStride ≤ (h - 1) * rowStride := Nat.mul_le_mul_right rowStride hy'
  omega

end FerroLean.Src.FerroUIMediaQr.Root
