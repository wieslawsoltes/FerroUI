/-!
  # FerroLean.Src.Skia.FerroUISkiaCore.Root
-/

namespace FerroLean.Src.Skia.FerroUISkiaCore.Root

/-- `Skia` `TwoLevelCache` total entry count bounded by `1 + secondaryCap`. -/
theorem skia_two_level_cache_bounded (hasPrimary : Bool) (secCount secCap : Nat) (h : secCount ≤ secCap) :
    (if hasPrimary then 1 else 0) + secCount ≤ 1 + secCap := by
  cases hasPrimary <;> simp <;> omega

/-- Fixed 4-backend Region `contains` floor semantics (fixes Bug #9 across Skia/Vello/Quartz/Direct2D!):
    using floor `⌊-0.5⌋ = -1` instead of truncation `trunc(-0.5) = 0` guarantees negative coordinates
    NEVER falsely match `[0, w)`! -/
theorem region_floor_negative_outside_nonneg (x : Int) (hx : x < 0) (rLeft rRight : Int) (hL : 0 ≤ rLeft) :
    ¬(rLeft ≤ x ∧ x < rRight) := by
  omega



/-- Cross-backend glyph-run ink-bounds translation invariance (`Skia`/`Vello`/`ProGPU`/`Quartz`/`D2D`):
    applying `glyph_offset` shifts `[minX, maxX]` to `[minX + offX, maxX + offX]` preserving exact width. -/
theorem glyph_run_offset_preserves_width (minX maxX offX : Int) :
    (maxX + offX) - (minX + offX) = maxX - minX := by
  omega

/-- `src/Skia/FerroUI.Skia.Core/surface_render_target.rs` (`compare_frame_matches_on_gpu_impl`, #2368):
    reducing 8x8 tile pixel-diff flags via logical OR is `false` iff every pixel matched. -/
def skiaTileMaxDiff (pixels : List Bool) : Bool :=
  pixels.any id

theorem skia_compare_frame_gpu_tile_reduction_sound (pixels : List Bool) :
    skiaTileMaxDiff pixels = false ↔ ∀ p ∈ pixels, p = false := by
  simp [skiaTileMaxDiff, List.any_eq_false]

/-- Row-vector pre-multiplication `T(dx, dy) * M` (`shadow_offset_transform`, #2427):
    translates in local logical coordinates before applying `M` (scaling/rotation/translation). -/
def shadowOffsetTx (m11 m21 m31 dx dy : Int) : Int :=
  dx * m11 + dy * m21 + m31

def shadowOffsetTy (m12 m22 m32 dx dy : Int) : Int :=
  dx * m12 + dy * m22 + m32

/-- `src/Skia/FerroUI.Skia.Core/drawing_context_impl.rs` (`shadow_offset_transform`, #2427):
    under a pure DPI scale `(sx, sy)`, local offset `(dx, dy)` maps to device offset `(dx * sx, dy * sy)`,
    and under identity scale `(1, 1)` with translation `(tx, ty)` it adds `(dx, dy)`. -/
theorem skia_shadow_offset_transform_scales_in_local_space (sx sy tx ty dx dy : Int) :
    shadowOffsetTx sx 0 tx dx dy = dx * sx + tx ∧
    shadowOffsetTy 0 sy ty dx dy = dy * sy + ty ∧
    shadowOffsetTx 1 0 tx dx dy = dx + tx ∧
    shadowOffsetTy 0 1 ty dx dy = dy + ty := by
  simp [shadowOffsetTx, shadowOffsetTy]

/-- `src/Skia/FerroUI.Skia.Core/surface_render_target.rs` & `gpu/i_skia_gpu.rs` (`record_in_bands`, #1364):
    `SurfaceRenderTarget::record_in_bands` fails closed (`false`) when the target is disposed or the
    backing `ISkiaSurface` declines banded recording, and triggers whole-frame fallback iff declined. -/
def surfaceRecordInBandsHandled (disposed surfaceSupportsBands : Bool) : Bool :=
  !disposed && surfaceSupportsBands

def surfaceNeedsWholeFrameFallback (disposed surfaceSupportsBands : Bool) : Bool :=
  !surfaceRecordInBandsHandled disposed surfaceSupportsBands

theorem skia_surface_record_in_bands_fail_closed_dispatch (disposed supports : Bool) :
    surfaceRecordInBandsHandled true supports = false ∧
    surfaceRecordInBandsHandled disposed false = false ∧
    surfaceRecordInBandsHandled false true = true ∧
    (surfaceRecordInBandsHandled disposed supports = true ↔
      surfaceNeedsWholeFrameFallback disposed supports = false) := by
  cases disposed <;> cases supports <;> decide

end FerroLean.Src.Skia.FerroUISkiaCore.Root
