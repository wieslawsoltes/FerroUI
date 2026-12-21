/-!
  # FerroLean.Src.Vello.FerroUIVello.DrawingContextImpl
-/

namespace FerroLean.Src.Vello.FerroUIVello.DrawingContextImpl

def closedFormOk (w h sigma r : Nat) : Bool :=
  decide (1 ≤ sigma) && decide (5 * sigma ≤ min w h) && decide (3 * r ≤ min w h)

theorem vello_box_shadow_closed_form_admissibility_bounds (w h sigma r : Nat)
    (hok : closedFormOk w h sigma r = true) :
    3 * r ≤ w ∧ 3 * r ≤ h ∧ 5 * sigma ≤ w ∧ 5 * sigma ≤ h := by
  unfold closedFormOk at hok
  simp only [Bool.and_eq_true, decide_eq_true_eq] at hok
  omega

/-- Row-vector pre-multiplication `T(dx, dy) * M` (`with_box_shadow_offset`, #2427 parity):
    applies the box-shadow offset in local logical coordinates before `M`. -/
def velloShadowOffsetTx (m11 m21 m31 dx dy : Int) : Int :=
  dx * m11 + dy * m21 + m31

def velloShadowOffsetTy (m12 m22 m32 dx dy : Int) : Int :=
  dx * m12 + dy * m22 + m32

/-- `src/Vello/FerroUI.Vello/drawing_context_impl/box_shadows.rs` (`with_box_shadow_offset`):
    under pure DPI scale `(sx, sy)` with translation `(tx, ty)`, local offset `(dx, dy)`
    maps to `(dx * sx + tx, dy * sy + ty)`, matching Skia, Quartz, and Direct2D. -/
theorem vello_box_shadow_offset_scales_in_local_space (sx sy tx ty dx dy : Int) :
    velloShadowOffsetTx sx 0 tx dx dy = dx * sx + tx ∧
    velloShadowOffsetTy 0 sy ty dx dy = dy * sy + ty ∧
    velloShadowOffsetTx 1 0 tx dx dy = dx + tx ∧
    velloShadowOffsetTy 0 1 ty dx dy = dy + ty := by
  simp [velloShadowOffsetTx, velloShadowOffsetTy]

end FerroLean.Src.Vello.FerroUIVello.DrawingContextImpl
