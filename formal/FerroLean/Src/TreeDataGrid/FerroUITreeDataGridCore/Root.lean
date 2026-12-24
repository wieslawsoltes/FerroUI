/-!
  # FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.Root
-/

namespace FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.Root

/-- `IndexPath` inline 1-element encoding (`index + 1` in `Nat`) matches slice `[index]` bijectively. -/
def indexPathInlineEncode (idx : Nat) : Nat := idx + 1

def indexPathInlineDecode (enc : Nat) : Option Nat := if enc = 0 then none else some (enc - 1)

theorem tdg_index_path_inline_roundtrip (idx : Nat) :
    indexPathInlineDecode (indexPathInlineEncode idx) = some idx := by
  simp [indexPathInlineEncode, indexPathInlineDecode]

/-- `HierarchicalRows::get_descendent_row_count` over flattened `indents`:
    counts consecutive entries with `indent > depth`. -/
def countDescendants (depth : Nat) : List Nat → Nat
  | [] => 0
  | d :: rest => if d > depth then 1 + countDescendants depth rest else 0

theorem tdg_descendants_bounded (depth : Nat) (rest : List Nat) :
    countDescendants depth rest ≤ rest.length := by
  induction rest with
  | nil => simp [countDescendants]
  | cons d ds ih =>
      unfold countDescendants
      split
      · simp only [List.length_cons]; omega
      · omega

/-- Canonical `IndexRange` normalization: swaps `(b, e)` when `b > e` so `begin ≤ end` always holds. -/
def normalizeRange (b e : Int) : Int × Int := if b ≤ e then (b, e) else (e, b)

theorem tdg_index_range_canonical_ordered (b e : Int) :
    let (lo, hi) := normalizeRange b e
    lo ≤ hi ∧ (lo = b ∨ lo = e) ∧ (hi = b ∨ hi = e) := by
  unfold normalizeRange
  dsimp only
  split <;> omega

/-- `TreeDataGridCellSelectionModel::end` clamping: always yields `[0, max(0, size - 1)]`. -/
def tdgCellRangeEnd (start count size : Int) : Int :=
  let sgn : Int := if count > 0 then 1 else if count < 0 then -1 else 0
  let raw := start + count - sgn
  let hi := max 0 (size - 1)
  max 0 (min raw hi)

theorem tdg_cell_range_end_in_bounds (start count size : Int) :
    let e := tdgCellRangeEnd start count size
    0 ≤ e ∧ e ≤ max 0 (size - 1) := by
  unfold tdgCellRangeEnd
  dsimp only
  split <;> omega

end FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.Root
