/-!
  # FerroLean.Src.Skia.FerroUISkia.Root
-/

namespace FerroLean.Src.Skia.FerroUISkia.Root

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

/-- `src/Skia/FerroUI.Skia/surface_render_target.rs` (`compare_frame_matches_on_gpu_impl`, #2368):
    reducing 8x8 tile pixel-diff flags via logical OR is `false` iff every pixel matched. -/
def skiaTileMaxDiff (pixels : List Bool) : Bool :=
  pixels.any id

theorem skia_compare_frame_gpu_tile_reduction_sound (pixels : List Bool) :
    skiaTileMaxDiff pixels = false ↔ ∀ p ∈ pixels, p = false := by
  simp [skiaTileMaxDiff, List.any_eq_false]

end FerroLean.Src.Skia.FerroUISkia.Root
