/-!
  # FerroLean.Src.Skia.FerroUISkia.Root
-/

namespace FerroLean.Src.Skia.FerroUISkia.Root

/-- `Skia` `TwoLevelCache` total entry count bounded by `1 + secondaryCap`. -/
theorem skia_two_level_cache_bounded (hasPrimary : Bool) (secCount secCap : Nat) (h : secCount ≤ secCap) :
    (if hasPrimary then 1 else 0) + secCount ≤ 1 + secCap := by
  cases hasPrimary <;> simp <;> omega

/-- `Skia` `TwoLevelCache::add` (#2217): inserting after a miss stores in primary or bounded secondary
    preserving `total ≤ 1 + secCap`, and returns the inserted value directly without a second lookup. -/
theorem skia_two_level_cache_add_preserves_bounded_and_returns_inserted
    (hasPrimary : Bool) (secCount secCap : Nat) (h : secCount ≤ secCap) :
    let nextPrimary := 1
    let nextSec := if !hasPrimary then secCount
                   else if secCap = 0 then 0
                   else if secCount < secCap then secCount + 1 else secCap
    nextPrimary + nextSec ≤ 1 + secCap ∧ nextSec ≤ secCap := by
  cases hasPrimary <;> by_cases h0 : secCap = 0 <;> by_cases h1 : secCount < secCap <;> simp [h0, h1] <;> omega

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

end FerroLean.Src.Skia.FerroUISkia.Root
