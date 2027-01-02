/-!
  # FerroUI.DrawingML: ranges of the cells of a table

  The model of `CellRange`, `share` and `cut` in `table/edit.rs`, in one direction: rows and columns
  are calculated alike.
-/

namespace FerroLean.Src.OpenXml.FerroUIDrawingML.TableCells

/-- `share`: where a part of a length begins that is divided into `count` parts. -/
def share (length count index : Nat) : Nat := index * length / count

/-- `table/edit.rs`: the parts of a split cell have its whole length, and none of them ends before
    it begins. -/
theorem table_shares_have_the_whole_length (length count : Nat) (h : 0 < count) :
    share length count 0 = 0 ∧ share length count count = length ∧
    ∀ index, share length count index ≤ share length count (index + 1) := by
  refine ⟨by simp [share], by simp [share, Nat.mul_div_cancel_left _ h], ?_⟩
  intro index
  exact Nat.div_le_div_right (Nat.mul_le_mul_right _ (Nat.le_succ _))

/-- A range of rows or of columns: the first one and how many there are. -/
structure Span where
  first : Nat
  count : Nat

def Span.contains (span : Span) (index : Nat) : Prop := span.first ≤ index ∧ index < span.first + span.count

/-- `CellRange::between`. -/
def between (a b : Nat) : Span := ⟨min a b, max a b - min a b + 1⟩

/-- `CellRange::union`. -/
def Span.union (a b : Span) : Span :=
  between (min a.first b.first) (max (a.first + a.count - 1) (b.first + b.count - 1))

/-- `table/edit.rs`: the range between two cells is the smallest one that has both. -/
theorem table_between_is_the_smallest_range (a b : Nat) :
    (between a b).contains a ∧ (between a b).contains b ∧
    ∀ span : Span, span.contains a → span.contains b → ∀ index, (between a b).contains index → span.contains index := by
  simp only [between, Span.contains]
  refine ⟨by omega, by omega, ?_⟩
  intro span ha hb index h
  omega

/-- `table/edit.rs`: a range that grows by another one has both of them, so `expand` only grows. -/
theorem table_union_has_both (a b : Span) (index : Nat) :
    (a.contains index → (a.union b).contains index) ∧ (b.contains index → (a.union b).contains index) := by
  simp only [Span.union, between, Span.contains]
  omega

/-- What `cut` does with an index when the rows from `first` to `last` are taken out. -/
def cutIndex (first last index : Nat) : Nat := min index first + (index - last)

/-- `table/edit.rs`: of a range is left what was not taken out. -/
theorem table_cut_leaves_the_others (first last start stop : Nat) (h_out : first ≤ last) (h : start ≤ stop) :
    cutIndex first last start ≤ cutIndex first last stop ∧
    cutIndex first last stop - cutIndex first last start + (min stop last - max start first) = stop - start := by
  simp only [cutIndex]
  omega

/-- `table/edit.rs`: what is before the deleted rows stays, and what is after them moves up by their
    number. -/
theorem table_cut_moves_up (first last index : Nat) (h : first ≤ last) :
    (index ≤ first → cutIndex first last index = index) ∧
    (last ≤ index → cutIndex first last index = index - (last - first)) := by
  simp only [cutIndex]
  omega

end FerroLean.Src.OpenXml.FerroUIDrawingML.TableCells
