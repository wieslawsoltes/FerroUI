import FerroLean.Core.Models.UnicodeBidiAndBreaking

/-!
  # FerroLean.Src.FerroUIDynamicData.List
-/

namespace FerroLean.Src.FerroUIDynamicData.List
open FerroLean.Core.Models.UnicodeBidiAndBreaking

/-- Fixed `ChangeAwareList::insert_item` `AddRange` batching guard (fixes BUG-1!):
    an indexed `AddRange(Some rangeIdx, count)` can ONLY absorb an insertion at `pos`
    when `rangeIdx ≤ pos ∧ pos ≤ rangeIdx + count` (NOT `rangeIdx - 1`!), and an unindexed
    `AddRange(None, count)` MUST NOT absorb arbitrary positional inserts! -/
def ddCanBatchInsert (rangeIdx : Option Nat) (rangeCount pos : Nat) : Bool :=
  match rangeIdx with
  | none => false
  | some ri => ri ≤ pos && pos ≤ ri + rangeCount

theorem dd_batch_insert_sound_position (ri rangeCount pos : Nat)
    (h : ddCanBatchInsert (some ri) rangeCount pos = true) :
    ri ≤ pos ∧ pos - ri ≤ rangeCount := by
  unfold ddCanBatchInsert at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  omega

theorem dd_batch_insert_rejects_unindexed_and_pre_index (ri rangeCount : Nat) (hPos : ri > 0) :
    ddCanBatchInsert none rangeCount 0 = false ∧
    ddCanBatchInsert (some ri) rangeCount (ri - 1) = false := by
  unfold ddCanBatchInsert
  constructor
  · rfl
  · simp only [Bool.and_eq_false_iff, decide_eq_false_iff_not]
    left; omega

/-- Fixed `Pager`/`Virtualiser` `moved_within_range` (fixes BUG-2!):
    requires BOTH `prev` and `curr` strictly inside `[start, start + size)` (`&&` and `<`, NOT `||` and `<=`!). -/
def ddMoveWithinWindow (start size prev curr : Nat) : Bool :=
  start ≤ prev && prev < start + size && start ≤ curr && curr < start + size

theorem dd_move_within_window_safe_rel_indices (start size prev curr : Nat)
    (h : ddMoveWithinWindow start size prev curr = true) :
    prev - start < size ∧ curr - start < size ∧ start ≤ prev ∧ start ≤ curr := by
  unfold ddMoveWithinWindow at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  omega

/-- `DynamicData` `PageRequest` math: `pages ≥ 1`, clamped page `≤ pages`, window size `≤ size`. -/
def ddCalculatePages (total size : Nat) : Nat :=
  if size = 0 ∨ size ≥ total then 1 else (total + size - 1) / size

def ddPageWindow (total reqPage reqSize : Nat) : Nat × Nat × Nat × Nat :=
  let pages := ddCalculatePages total reqSize
  let page  := min reqPage pages
  let skip  := reqSize * (page - 1)
  let len   := min reqSize (total - skip)
  (pages, page, skip, len)

theorem dd_paging_invariants (total reqPage reqSize : Nat) :
    let (pages, page, skip, len) := ddPageWindow total reqPage reqSize
    1 ≤ pages ∧ page ≤ pages ∧ len ≤ reqSize ∧ skip + len ≤ max total skip := by
  unfold ddPageWindow ddCalculatePages
  dsimp only
  split
  · omega
  · rename_i hNot
    have hPos : reqSize > 0 := by omega
    have hGe1 : 1 ≤ (total + reqSize - 1) / reqSize :=
      (Nat.le_div_iff_mul_le hPos).mpr (by omega)
    omega

end FerroLean.Src.FerroUIDynamicData.List
