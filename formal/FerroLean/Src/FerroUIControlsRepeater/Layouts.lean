/-!
  # FerroLean.Src.FerroUIControlsRepeater.Layouts
-/

namespace FerroLean.Src.FerroUIControlsRepeater.Layouts

def toRect (horiz : Bool) (mi ma mis mas : Int) : Int × Int × Int × Int :=
  if horiz then (ma, mi, mas, mis) else (mi, ma, mis, mas)

def fromRect (horiz : Bool) (r : Int × Int × Int × Int) : Int × Int × Int × Int :=
  if horiz then (r.2.1, r.1, r.2.2.2, r.2.2.1) else r

theorem orientation_rect_isomorphism_and_endpoints (h : Bool) (mi ma mis mas : Int) :
    fromRect h (toRect h mi ma mis mas) = (mi, ma, mis, mas) := by
  cases h <;> rfl

/-- Models layout-scoped deferred cap trimming in `RecyclePool` (`recycle_pool.rs`):
    during a measure pass (`depth > 0`), all recycled elements are retained for immediate reuse;
    when the outermost pass exits (`depth = 0`), excess idle entries are trimmed to `cap = 64`. -/
def poolSizeAfterPut (depth count cap : Nat) : Nat :=
  if depth > 0 then count + 1 else min (count + 1) cap

def poolSizeAfterMeasureExit (count cap : Nat) : Nat :=
  min count cap

/-- Models `ViewportManager::on_effective_viewport_changed` hysteresis guard (`viewport_manager.rs`):
    skips redundant measure only when viewport size is unchanged, no shift/cache-growth/anchor is
    pending, the layout supports hysteresis, and margins remain inside the realized buffer. -/
def viewportHysteresisSkipsMeasure
    (sizeUnchanged noShift cacheIdle noAnchor layoutSupports marginsOk : Bool) : Bool :=
  sizeUnchanged && noShift && cacheIdle && noAnchor && layoutSupports && marginsOk

/-- **Repeater Layout-Scoped Pool Trim & Viewport Hysteresis Law (`recycle_pool.rs`,
    `viewport_manager.rs`, `item_collection_transition_provider.rs`)**:
    1. Inside `measure_override` (`depth + 1 > 0`), `put_element` retains every recycled element
       (`count + 1`) without mid-pass destruction.
    2. Outside `measure_override` (`depth = 0`) and on exiting `measure_override`, pool size is
       strictly bounded by `cap` (`≤ cap`).
    3. Viewport hysteresis never skips measure when size changes, a shift/anchor/cache-growth is
       active, the layout opts out, or margins are exhausted. -/
theorem repeater_deferred_pool_trim_and_viewport_hysteresis_sound
    (depth count cap : Nat)
    (sizeUnchanged noShift cacheIdle noAnchor layoutSupports marginsOk : Bool) :
    poolSizeAfterPut (depth + 1) count cap = count + 1 ∧
    poolSizeAfterPut 0 count cap ≤ cap ∧
    poolSizeAfterMeasureExit count cap ≤ cap ∧
    viewportHysteresisSkipsMeasure false noShift cacheIdle noAnchor layoutSupports marginsOk = false ∧
    viewportHysteresisSkipsMeasure sizeUnchanged false cacheIdle noAnchor layoutSupports marginsOk = false ∧
    viewportHysteresisSkipsMeasure sizeUnchanged noShift false noAnchor layoutSupports marginsOk = false ∧
    viewportHysteresisSkipsMeasure sizeUnchanged noShift cacheIdle false layoutSupports marginsOk = false ∧
    viewportHysteresisSkipsMeasure sizeUnchanged noShift cacheIdle noAnchor false marginsOk = false ∧
    viewportHysteresisSkipsMeasure sizeUnchanged noShift cacheIdle noAnchor layoutSupports false = false ∧
    viewportHysteresisSkipsMeasure true true true true true true = true := by
  unfold poolSizeAfterPut poolSizeAfterMeasureExit viewportHysteresisSkipsMeasure
  refine ⟨by simp, by simp [Nat.min_le_right], Nat.min_le_right _ _,
    by simp, by simp, by simp, by simp, by simp, by simp, rfl⟩

end FerroLean.Src.FerroUIControlsRepeater.Layouts
