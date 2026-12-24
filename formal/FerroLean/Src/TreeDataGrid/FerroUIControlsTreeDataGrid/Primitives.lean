/-!
  # FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Primitives
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Primitives

/-- `RealizedStackElements::items_replaced` fixed start clamp (fixes `TreeDataGrid` Bug B4!):
    clamping `startIdx = max(0, index - firstIdx)` ensures partial-overlap replacements
    starting BEFORE `firstIdx` still recycle all overlapping realized elements! -/
def tdgItemsReplacedRange (firstIdx count idx repCount : Int) : Int × Int :=
  let startIdx := max 0 (idx - firstIdx)
  let endIdx   := min count (idx + repCount - firstIdx)
  (startIdx, endIdx)

theorem tdg_items_replaced_overlap_captured (firstIdx count idx repCount : Int)
    (hPre : idx < firstIdx) (hOverlap : firstIdx < idx + repCount) (hPos : 0 < count) :
    let (s, e) := tdgItemsReplacedRange firstIdx count idx repCount
    s = 0 ∧ 0 < e ∧ e ≤ count := by
  unfold tdgItemsReplacedRange
  omega

/-- `RealizedStackElements::map_moved_index` is a bijection on `0..N` (exact roundtrip moving back). -/
def mapMovedIndex (idx oldIdx newIdx count : Nat) : Nat :=
  if oldIdx ≤ idx ∧ idx < oldIdx + count then
    newIdx + (idx - oldIdx)
  else if oldIdx < newIdx then
    if oldIdx + count ≤ idx ∧ idx < newIdx + count then idx - count else idx
  else
    if newIdx ≤ idx ∧ idx < oldIdx then idx + count else idx

theorem tdg_map_moved_index_forward_roundtrip (idx oldIdx newIdx count : Nat)
    (hLt : oldIdx < newIdx) :
    mapMovedIndex (mapMovedIndex idx oldIdx newIdx count) newIdx oldIdx count = idx := by
  unfold mapMovedIndex
  repeat (first | omega | split)

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Primitives
