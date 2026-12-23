/-!
  # FerroLean.Src.FerroUIMediaCameraControls.Root
-/

namespace FerroLean.Src.FerroUIMediaCameraControls.Root

-- 8. src/FerroUI.Media.Camera.Controls (`qr_preview.rs:L200-220`)
def qrCornerUnit (x y S : Int) : Bool :=
  decide (0 ≤ x) && decide (x ≤ S) && decide (0 ≤ y) && decide (y ≤ S)

theorem media_camera_controls_qr_corner_in_unit_square (x y S : Int)
    (h : qrCornerUnit x y S = true) :
    0 ≤ x ∧ x ≤ S ∧ 0 ≤ y ∧ y ≤ S := by
  unfold qrCornerUnit at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  exact ⟨h.1.1.1, h.1.1.2, h.1.2, h.2⟩

end FerroLean.Src.FerroUIMediaCameraControls.Root
