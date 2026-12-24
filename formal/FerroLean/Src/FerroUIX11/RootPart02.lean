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

/-- Model of `x_fixes_set_bounding_shape` region handle lifecycle (`src/FerroUI.X11/xlib.rs`). -/
def xfixesShapeLiveRegionsAfterCall (hasRects : Bool) (createdRegion : Nat) : Nat :=
  let region := if hasRects then createdRegion else 0
  let created := if hasRects && region ≠ 0 then 1 else 0
  let destroyed := if region ≠ 0 then 1 else 0
  created - destroyed

/-- `src/FerroUI.X11/xlib.rs`: `x_fixes_set_bounding_shape` leaks zero XFixes regions for both
    `None` (reset to region `0`) and `Some(rectangles)` (always destroys any non-zero region). -/
theorem x11_xfixes_bounding_shape_zero_region_leak (hasRects : Bool) (regionId : Nat) :
    xfixesShapeLiveRegionsAfterCall hasRects regionId = 0 := by
  unfold xfixesShapeLiveRegionsAfterCall
  cases hasRects <;> by_cases h : regionId = 0 <;> simp [h]

end FerroLean.Src.FerroUIX11.RootPart02
