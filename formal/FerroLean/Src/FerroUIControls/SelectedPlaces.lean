/-!
  # FerroLean.Src.FerroUIControls.SelectedPlaces

  Which items of a list are selected, in the order they were selected, as runs of indexes that follow each other
  (`src/FerroUI.Controls/selection/selected_places.rs`). The indexes are written here one by one: the runs are that list after a selection
  and after items came into the source. What leaves it is in `SelectedPlacesRemoved`.

  An index is a whole number from 0 on, and none passes the greatest of 32 bits.
-/

namespace FerroLean.Src.FerroUIControls.SelectedPlaces

/-- `IndexRange`: both ends are in it. -/
structure Run where
  first : Nat
  last : Nat
  ordered : first ≤ last

def Run.count (r : Run) : Nat := r.last + 1 - r.first

def Run.indexes (r : Run) : List Nat := List.range' r.first r.count

def indexes (runs : List Run) : List Nat := runs.flatMap Run.indexes

theorem indexes_append (a b : List Run) : indexes (a ++ b) = indexes a ++ indexes b := List.flatMap_append ..

theorem mem_run (r : Run) (index : Nat) : index ∈ r.indexes ↔ r.first ≤ index ∧ index ≤ r.last := by
  have := r.ordered
  rw [Run.indexes, List.mem_range'_1, Run.count]
  omega

/-- `push`. -/
def push (runs : List Run) (r : Run) : List Run :=
  match runs.getLast? with
  | some last =>
    if h : last.last + 1 = r.first then runs.dropLast ++ [⟨last.first, r.last, by have := last.ordered; have := r.ordered; omega⟩]
    else runs ++ [r]
  | none => runs ++ [r]

/-- What is selected is behind all the others, whether it becomes one run with the last or not. -/
theorem a_selection_goes_to_the_end (runs : List Run) (r : Run) : indexes (push runs r) = indexes runs ++ r.indexes := by
  unfold push
  split
  · next last is =>
    split
    · next follows =>
      obtain ⟨before, rfl⟩ := List.getLast?_eq_some_iff.mp is
      rw [List.dropLast_concat, indexes_append, indexes_append, List.append_assoc]
      congr 1
      have a := last.ordered
      have b := r.ordered
      simp only [indexes, List.flatMap_cons, List.flatMap_nil, List.append_nil, Run.indexes, Run.count]
      have both := @List.range'_append_1 last.first (last.last + 1 - last.first) (r.last + 1 - r.first)
      have next : last.first + (last.last + 1 - last.first) = r.first := by omega
      have all : last.last + 1 - last.first + (r.last + 1 - r.first) = r.last + 1 - last.first := by omega
      rw [next, all] at both
      exact both.symm
    · simp [indexes]
  · simp [indexes]

/-- `source_added`, for one run: the part before `index` and the part behind it, which goes on `count` farther. -/
def added (index count : Nat) (runs : List Run) (r : Run) : List Run :=
  let runs := if h : r.first < index then push runs ⟨r.first, min r.last (index - 1), by have := r.ordered; omega⟩ else runs
  if h : index ≤ r.last then push runs ⟨max r.first index + count, r.last + count, by have := r.ordered; omega⟩ else runs

/-- Where an index is after `count` items came into the source at `index`. -/
def after (index count one : Nat) : Nat := if one < index then one else one + count

theorem range_before (index count first length : Nat) (h : first + length ≤ index) :
    (List.range' first length).map (after index count) = List.range' first length := by
  refine (List.map_congr_left fun one there => ?_).trans (List.map_id _)
  have := List.mem_range'_1.mp there
  exact ite_eq_left (by omega)

theorem range_behind (index count first length : Nat) (h : index ≤ first) :
    (List.range' first length).map (after index count) = List.range' (first + count) length := by
  rw [Nat.add_comm, ← List.map_add_range']
  refine List.map_congr_left fun one there => ?_
  have := List.mem_range'_1.mp there
  rw [after, ite_eq_right (by omega), Nat.add_comm]

/-- The indexes from `first` to `last` are those before a place between them and those from it on. -/
theorem range_at (first index last : Nat) (h : first ≤ index) (k : index ≤ last) :
    List.range' first (last - first) = List.range' first (index - first) ++ List.range' index (last - index) := by
  have both := @List.range'_append_1 first (index - first) (last - index)
  rw [Nat.add_sub_cancel' h, show index - first + (last - index) = last - first by omega] at both
  exact both.symm

theorem indexes_added (index count : Nat) (r : Run) (runs : List Run) :
    indexes (added index count runs r) = indexes runs ++ r.indexes.map (after index count) := by
  have ordered := r.ordered
  unfold added
  by_cases starts : r.first < index <;> by_cases ends : index ≤ r.last
  · simp only [starts, ends, dite_true, a_selection_goes_to_the_end, List.append_assoc]
    congr 1
    simp only [Run.indexes, Run.count]
    rw [range_at r.first index (r.last + 1) (by omega) (by omega), List.map_append, range_before _ _ _ _ (by omega),
      range_behind _ _ _ _ (Nat.le_refl _)]
    congr 2 <;> omega
  · simp only [starts, ends, dite_true, dite_false, a_selection_goes_to_the_end]
    congr 1
    simp only [Run.indexes, Run.count]
    rw [range_before _ _ _ _ (by omega)]
    congr 1
    omega
  · simp only [starts, ends, dite_true, dite_false, a_selection_goes_to_the_end]
    congr 1
    simp only [Run.indexes, Run.count]
    rw [range_behind _ _ _ _ (by omega)]
    congr 1 <;> omega
  · omega

/-- After items came into the source each selected item has its new index, and stands where it stood among the selected ones. -/
theorem places_after_an_insertion (index count : Nat) (runs : List Run) :
    indexes (runs.foldl (added index count) []) = (indexes runs).map (after index count) := by
  suffices all : ∀ done : List Run, indexes (runs.foldl (added index count) done) = indexes done ++ (indexes runs).map (after index count) by
    simpa [indexes] using all []
  induction runs with
  | nil => intro done; simp [indexes]
  | cons r rest ih =>
    intro done
    rw [List.foldl_cons, ih, indexes_added, List.append_assoc]
    simp [indexes]

end FerroLean.Src.FerroUIControls.SelectedPlaces
