/-!
  # FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.RowNumbers

  How the place of a row is found by its number (`src/TreeDataGrid/FerroUI.TreeDataGrid.Core/models/hierarchical_rows.rs`).

  1. `rows_between_two_others_keep_the_order`: `HierarchicalRows::numbers_at`. New rows get numbers in even steps between
     those of the row before them and of the row after them. Where a step is left, the numbers rise from the one to the other.
  2. `numbers_behind_the_last_row_fit`: the same. Behind the last row they stay in what 64 bits hold.
  3. `a_row_is_where_its_number_says`: `HierarchicalRows::index_of_row`. Where the numbers rise, as many rows have a
     smaller number as are before the row, so that halving the list finds its place.
  4. `a_number_says_on_which_side_its_row_is`: the same, where some rows in the middle have no number yet. The number of a row is not greater than
     the last one before them where the row is before them, and greater than all of those, and not less than the first one behind them, where it is
     behind them. So one of the two sides is searched, and the place found there is the place in the list.
-/

namespace FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.RowNumbers

/-- The number of the new row `i`, counted from none. -/
def number (first step i : Nat) : Nat := first + (i + 1) * step

theorem number_rises (first step i : Nat) (some : 0 < step) : number first step i < number first step (i + 1) := by
  unfold number
  rw [Nat.succ_mul (i + 1) step]
  omega

/-- `count` steps of `room / (count + 1)` are less than `room`. -/
theorem steps_are_less_than_the_room (room count i : Nat) (inside : i < count) (some : 0 < room / (count + 1)) :
    (i + 1) * (room / (count + 1)) < room := by
  have most : (count + 1) * (room / (count + 1)) ≤ room := Nat.mul_div_le room (count + 1)
  have fewer : (i + 1) * (room / (count + 1)) ≤ count * (room / (count + 1)) := Nat.mul_le_mul_right _ inside
  rw [Nat.succ_mul] at most
  omega

theorem rows_between_two_others_keep_the_order (before after count i : Nat) (inside : i < count)
    (some : 0 < (after - before) / (count + 1)) :
    before < number before ((after - before) / (count + 1)) i ∧ number before ((after - before) / (count + 1)) i < after := by
  have less := steps_are_less_than_the_room (after - before) count i inside some
  have more : 0 < (i + 1) * ((after - before) / (count + 1)) := Nat.mul_pos (Nat.succ_pos i) some
  unfold number
  omega

/-- Before the first row the numbers begin `min after room` below its number. -/
theorem numbers_before_the_first_row_are_less (after room count i : Nat) (inside : i < count)
    (some : 0 < min after room / (count + 1)) :
    number (after - min after room) (min after room / (count + 1)) i < after := by
  have less := steps_are_less_than_the_room (min after room) count i inside some
  have most : min after room ≤ after := Nat.min_le_left after room
  unfold number
  omega

theorem numbers_behind_the_last_row_fit (before largest room count i : Nat) (fits : before ≤ largest) (inside : i < count) :
    number before (min (largest - before) room / (count + 1)) i ≤ largest := by
  have most : (count + 1) * (min (largest - before) room / (count + 1)) ≤ min (largest - before) room := Nat.mul_div_le _ _
  have fewer : (i + 1) * (min (largest - before) room / (count + 1)) ≤ (count + 1) * (min (largest - before) room / (count + 1)) :=
    Nat.mul_le_mul_right _ (by omega)
  have room_left : min (largest - before) room ≤ largest - before := Nat.min_le_left _ _
  unfold number
  omega

theorem a_row_is_where_its_number_says (numbers : List Nat) (rise : numbers.Pairwise (· < ·)) (i : Nat) (inside : i < numbers.length) :
    (numbers.takeWhile fun other => decide (other < numbers[i])).length = i := by
  induction numbers generalizing i with
  | nil => exact absurd inside (Nat.not_lt_zero i)
  | cons first rest more =>
    rw [List.pairwise_cons] at rise
    cases i with
    | zero => simp
    | succ i =>
      have inside : i < rest.length := by simpa using inside
      have less : first < rest[i] := rise.1 _ (List.getElem_mem inside)
      simp [less, more rise.2 i inside]

theorem a_number_says_on_which_side_its_row_is (head tail : List Nat) (rise : (head ++ tail).Pairwise (· < ·)) :
    (∀ i (inside : i < head.length), head[i] ≤ head[head.length - 1]'(by omega)) ∧
    (∀ i (inside : i < tail.length), (∀ last ∈ head, last < tail[i]) ∧ tail[0]'(by omega) ≤ tail[i]) := by
  rw [List.pairwise_append] at rise
  obtain ⟨of_head, of_tail, across⟩ := rise
  constructor
  · intro i inside
    rcases Nat.lt_or_ge i (head.length - 1) with less | most
    · exact Nat.le_of_lt (List.pairwise_iff_getElem.mp of_head i (head.length - 1) inside (by omega) less)
    · have same : i = head.length - 1 := by omega
      subst same
      exact Nat.le_refl _
  · intro i inside
    refine ⟨fun last there => across last there _ (List.getElem_mem inside), ?_⟩
    cases i with
    | zero => exact Nat.le_refl _
    | succ i => exact Nat.le_of_lt (List.pairwise_iff_getElem.mp of_tail 0 (i + 1) (by omega) inside (by omega))

end FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.RowNumbers
