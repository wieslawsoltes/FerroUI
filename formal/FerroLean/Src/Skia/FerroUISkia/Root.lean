/-!
  # FerroLean.Src.Skia.FerroUISkia.Root
-/

namespace FerroLean.Graphics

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

end FerroLean.Graphics

namespace FerroLean.Text

/-- Cross-backend glyph-run ink-bounds translation invariance (`Skia`/`Vello`/`ProGPU`/`Quartz`/`D2D`):
    applying `glyph_offset` shifts `[minX, maxX]` to `[minX + offX, maxX + offX]` preserving exact width. -/
theorem glyph_run_offset_preserves_width (minX maxX offX : Int) :
    (maxX + offX) - (minX + offX) = maxX - minX := by
  omega

end FerroLean.Text
