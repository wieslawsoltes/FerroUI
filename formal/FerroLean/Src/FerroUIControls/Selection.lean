/-!
  # FerroLean.Src.FerroUIControls.Selection
-/

namespace FerroLean.Src.FerroUIControls.Selection

/-- Fixed `SelectionModel::coerce_range` (fixes Bug B7!):
    normalizes `(start, end)` BEFORE clamping so reverse ranges like `(2, -5)` clamp to `[0, 2]`
    instead of injecting negative indices `[-5, 2]`! -/
def selectionCoerceRange (start end_ count : Int) : Option (Int × Int) :=
  if count ≤ 0 then none
  else
    let lo := min start end_
    let hi := max start end_
    let maxIdx := count - 1
    if lo > maxIdx ∨ hi < 0 then none
    else some (max 0 lo, min maxIdx hi)

theorem controls_selection_coerce_range_in_bounds (start end_ count lo hi : Int)
    (h : selectionCoerceRange start end_ count = some (lo, hi)) :
    0 ≤ lo ∧ lo ≤ hi ∧ hi < count := by
  unfold selectionCoerceRange at h
  split at h
  · contradiction
  · dsimp only at h
    split at h
    · contradiction
    · injection h with hEq
      have h1 : lo = max 0 (min start end_) := (Prod.mk.inj hEq).1.symm
      have h2 : hi = min (count - 1) (max start end_) := (Prod.mk.inj hEq).2.symm
      omega

/-- Fixed `SelectionModel::base_on_items_added` independent anchor shift (fixes Bug B8!):
    shifts `anchor` iff `anchor ≥ index` (independently of `selected_index`, and never shifts unset `-1`). -/
def shiftIndexOnInsert (cur idx count : Int) : Int :=
  if cur ≥ 0 ∧ cur ≥ idx then cur + count else cur

theorem controls_selection_shift_preserves_unset (idx count : Int) :
    shiftIndexOnInsert (-1) idx count = -1 := by
  simp [shiftIndexOnInsert]

end FerroLean.Src.FerroUIControls.Selection
