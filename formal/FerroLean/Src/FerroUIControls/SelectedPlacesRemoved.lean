import FerroLean.Src.FerroUIControls.SelectedPlaces

/-!
  # FerroLean.Src.FerroUIControls.SelectedPlacesRemoved

  Items that are not selected any more, and items that left the source (`src/FerroUI.Controls/selection/selected_places.rs`): the runs are the
  list of the indexes without them, and what `remove` tells its caller are the places they had in that list.
-/

namespace FerroLean.Src.FerroUIControls.SelectedPlacesRemoved

open FerroLean.Src.FerroUIControls.SelectedPlaces

/-- What `remove` has done: the runs that are left, how many indexes they have, and what its caller was told, each time a place and a count. -/
structure Done where
  runs : List Run
  place : Nat
  told : List (Nat × Nat)

def Done.keep (d : Done) (r : Run) : Done := ⟨push d.runs r, d.place + r.count, d.told⟩

/-- The loop over the ranges, with what is left of a run. -/
def cut : List Run → Option Run → Done → Done
  | _, none, d => d
  | [], some part, d => d.keep part
  | range :: ranges, some part, d =>
    if part.first ≤ range.last ∧ range.first ≤ part.last then
      let d := if h : part.first < range.first then d.keep ⟨part.first, range.first - 1, by omega⟩ else d
      cut ranges (if h : range.last < part.last then some ⟨range.last + 1, part.last, h⟩ else none)
        ⟨d.runs, d.place, d.told ++ [(d.place, min part.last range.last + 1 - max part.first range.first)]⟩
    else d.keep part

/-- `remove`: of each run the ranges from the first that does not end before it. -/
def remove (ranges runs : List Run) : Done :=
  runs.foldl (fun d run => cut (ranges.dropWhile (·.last < run.first)) (some run) d) ⟨[], 0, []⟩

/-- An index none of the ranges has. -/
def stays (ranges : List Run) (index : Nat) : Bool := ranges.all fun range => decide (index < range.first ∨ range.last < index)

/-- What the caller has of its own list of the selected items, when it leaves out each of the places it is told. -/
def followed {α : Type} (told : List (Nat × Nat)) (list : List α) : List α :=
  told.foldl (fun list places => list.take places.1 ++ list.drop (places.1 + places.2)) list

/-- The caller has the indexes that are done, and those that are not behind them. -/
def Follows (whole : List Nat) (d : Done) (rest : List Nat) : Prop :=
  d.place = (indexes d.runs).length ∧ followed d.told whole = indexes d.runs ++ rest

theorem follows_kept {whole : List Nat} {d : Done} {r : Run} {rest : List Nat} (h : Follows whole d (r.indexes ++ rest)) :
    Follows whole (d.keep r) rest := by
  refine ⟨?_, ?_⟩
  · show d.place + r.count = _
    rw [Done.keep, a_selection_goes_to_the_end, List.length_append, h.1, Run.indexes, List.length_range']
  · show followed d.told whole = _
    rw [h.2, Done.keep, a_selection_goes_to_the_end, List.append_assoc]

theorem follows_told {whole : List Nat} {d : Done} {left rest : List Nat} (h : Follows whole d (left ++ rest)) :
    Follows whole ⟨d.runs, d.place, d.told ++ [(d.place, left.length)]⟩ rest := by
  refine ⟨h.1, ?_⟩
  have before := h.2
  unfold followed at before ⊢
  rw [List.foldl_append, before, h.1]
  simp [← List.drop_drop]

theorem all_stay (ranges : List Run) (list : List Nat) (h : ∀ one ∈ list, ∀ range ∈ ranges, one < range.first ∨ range.last < one) :
    list.filter (stays ranges) = list :=
  List.filter_eq_self.mpr fun one there => List.all_eq_true.mpr fun range is => decide_eq_true (h one there range is)

/-- What is left of a run is cut as its indexes are, and the caller follows. -/
theorem cut_is_right (whole tail : List Nat) (ranges : List Run) : ranges.Pairwise (·.last < ·.first) → ∀ (part : Option Run) (d : Done),
    (∀ p ∈ part, ∀ range ∈ ranges, p.first ≤ range.last) → Follows whole d (part.elim [] Run.indexes ++ tail) →
    indexes (cut ranges part d).runs = indexes d.runs ++ (part.elim [] Run.indexes).filter (stays ranges) ∧
    Follows whole (cut ranges part d) tail := by
  induction ranges with
  | nil =>
    intro _ part d _ follows
    cases part with
    | none => exact ⟨(List.append_nil _).symm, follows⟩
    | some p => exact ⟨by rw [all_stay _ _ (by simp)]; exact a_selection_goes_to_the_end .., follows_kept follows⟩
  | cons range ranges ih =>
    intro ordered part d reach follows
    obtain ⟨apart, ordered⟩ := List.pairwise_cons.mp ordered
    have good := range.ordered
    cases part with
    | none => exact ⟨(List.append_nil _).symm, follows⟩
    | some p =>
      have own := p.ordered
      have to := reach p rfl range (List.mem_cons_self ..)
      unfold cut
      split
      · next meets =>
        have pieces : p.indexes = List.range' p.first (range.first - p.first) ++
            (List.range' (max p.first range.first) (min p.last range.last + 1 - max p.first range.first) ++
              List.range' (range.last + 1) (p.last - range.last)) := by
          rw [Run.indexes, Run.count, range_at p.first (max p.first range.first) (p.last + 1) (by omega) (by omega),
            range_at (max p.first range.first) (min p.last range.last + 1) (p.last + 1) (by omega) (by omega)]
          congr 1
          · congr 1; omega
          · congr 1
            rcases Nat.lt_or_ge range.last p.last with more | none
            · congr 1 <;> omega
            · rw [show p.last + 1 - (min p.last range.last + 1) = 0 by omega, show p.last - range.last = 0 by omega]; rfl
        generalize is : (if h : p.first < range.first then d.keep ⟨p.first, range.first - 1, by omega⟩ else d) = before
        have kept : indexes before.runs = indexes d.runs ++ List.range' p.first (range.first - p.first) ∧
            Follows whole before (List.range' (max p.first range.first) (min p.last range.last + 1 - max p.first range.first) ++
              (List.range' (range.last + 1) (p.last - range.last) ++ tail)) := by
          show _ ∧ _
          rw [show (some p).elim [] Run.indexes = p.indexes from rfl, pieces] at follows
          simp only [List.append_assoc] at follows
          split at is
          · next first =>
            have run : Run.indexes ⟨p.first, range.first - 1, by omega⟩ = List.range' p.first (range.first - p.first) := by
              rw [Run.indexes, Run.count, show range.first - 1 + 1 - p.first = range.first - p.first by omega]
            subst is
            exact ⟨run ▸ a_selection_goes_to_the_end .., follows_kept (run ▸ follows)⟩
          · next none =>
            subst is
            rw [show range.first - p.first = 0 by omega] at follows ⊢
            exact ⟨(List.append_nil _).symm, follows⟩
        have told := follows_told kept.2
        rw [List.length_range'] at told
        have rest_is : (if h : range.last < p.last then some (⟨range.last + 1, p.last, h⟩ : Run) else none).elim [] Run.indexes =
            List.range' (range.last + 1) (p.last - range.last) := by
          split
          · show List.range' _ (p.last + 1 - (range.last + 1)) = _
            rw [Nat.add_sub_add_right]
          · rw [show p.last - range.last = 0 by omega]; rfl
        have behind : ∀ q ∈ (if h : range.last < p.last then some (⟨range.last + 1, p.last, h⟩ : Run) else none), ∀ other ∈ ranges, q.first ≤ other.last := by
          intro q is other there
          have first := apart other there
          have := other.ordered
          split at is
          · cases is; exact Nat.le_trans first this
          · cases is
        obtain ⟨now, follows⟩ := ih ordered _ _ behind (rest_is ▸ told)
        refine ⟨?_, follows⟩
        rw [now, rest_is, kept.1, List.append_assoc]
        congr 1
        show _ = p.indexes.filter _
        rw [pieces, List.filter_append, List.filter_append, all_stay (range :: ranges) (List.range' p.first _)]
        · congr 1
          rw [(List.filter_eq_nil_iff (l := List.range' (max p.first range.first) _)).mpr, List.nil_append]
          · refine List.filter_congr fun one there => ?_
            have := List.mem_range'_1.mp there
            simp only [stays, List.all_cons]
            rw [decide_eq_true (show one < range.first ∨ range.last < one by omega), Bool.true_and]
          · intro one there stays_
            have := List.mem_range'_1.mp there
            have := of_decide_eq_true (List.all_eq_true.mp stays_ range (List.mem_cons_self ..))
            omega
        · intro one there other is
          have := List.mem_range'_1.mp there
          rcases List.mem_cons.mp is with rfl | is
          · omega
          · have := apart other is
            omega
      · next apart_ =>
        refine ⟨?_, follows_kept follows⟩
        show _ = _ ++ p.indexes.filter _
        rw [all_stay]
        · exact a_selection_goes_to_the_end ..
        · intro one there other is
          have := (mem_run p one).mp there
          rcases List.mem_cons.mp is with rfl | is
          · omega
          · have := apart other is
            omega

/-- The indexes that are left are those that are in none of the ranges, in the order they had; and a caller that leaves out the places it is told
in its own list of the selected items has the items of these indexes. -/
theorem what_is_removed_is_told_by_its_places (ranges runs : List Run) (ordered : ranges.Pairwise (·.last < ·.first)) :
    indexes (remove ranges runs).runs = (indexes runs).filter (stays ranges) ∧
    followed (remove ranges runs).told (indexes runs) = indexes (remove ranges runs).runs := by
  suffices all : ∀ (whole : List Nat) (d : Done), Follows whole d (indexes runs) →
      indexes (runs.foldl (fun d run => cut (ranges.dropWhile (·.last < run.first)) (some run) d) d).runs =
        indexes d.runs ++ (indexes runs).filter (stays ranges) ∧
      Follows whole (runs.foldl (fun d run => cut (ranges.dropWhile (·.last < run.first)) (some run) d) d) [] by
    obtain ⟨left, follows⟩ := all (indexes runs) ⟨[], 0, []⟩ ⟨rfl, rfl⟩
    exact ⟨left, follows.2.trans (List.append_nil _)⟩
  induction runs with
  | nil => exact fun whole d follows => ⟨(List.append_nil _).symm, follows⟩
  | cons run rest ih =>
    intro whole d follows
    have before := List.takeWhile_append_dropWhile (p := fun range : Run => decide (range.last < run.first)) (l := ranges)
    have later : (ranges.dropWhile (·.last < run.first)).Pairwise (·.last < ·.first) := ordered.sublist (List.dropWhile_sublist _)
    have reach : ∀ p ∈ some run, ∀ range ∈ ranges.dropWhile (·.last < run.first), p.first ≤ range.last := by
      intro p is range there
      cases is
      have first := List.head?_dropWhile_not (fun range : Run => decide (range.last < run.first)) ranges
      cases all : ranges.dropWhile (·.last < run.first) with
      | nil => rw [all] at there; cases there
      | cons head others =>
        rw [all] at there first later
        have := of_decide_eq_false first
        rcases List.mem_cons.mp there with rfl | there
        · omega
        · have := (List.pairwise_cons.mp later).1 range there
          have := range.ordered
          omega
    obtain ⟨now, then_⟩ := cut_is_right whole (indexes rest) _ later (some run) d reach follows
    obtain ⟨left, follows⟩ := ih whole _ then_
    refine ⟨left.trans ?_, follows⟩
    rw [now, List.append_assoc]
    congr 1
    show run.indexes.filter _ ++ _ = (run.indexes ++ indexes rest).filter _
    rw [List.filter_append]
    congr 1
    refine List.filter_congr fun one there => ?_
    have at_ := (mem_run run one).mp there
    conv => rhs; rw [stays, ← before, List.all_append]
    have passed : (ranges.takeWhile (·.last < run.first)).all (fun range => decide (one < range.first ∨ range.last < one)) = true := by
      refine List.all_eq_true.mpr fun range is => decide_eq_true (.inr ?_)
      have := of_decide_eq_true (List.all_eq_true.mp (List.all_takeWhile (p := fun range : Run => decide (range.last < run.first))) range is)
      omega
    rw [passed, Bool.true_and]
    rfl

/-- Where an index is after `count` items at `index` left the source. -/
def before (index count one : Nat) : Nat := if one < index then one else one - count

/-- `source_removed`, for one run that is left: it is before the items that left, or behind them. -/
def moved (index count : Nat) (runs : List Run) (r : Run) : List Run :=
  push runs ⟨r.first - (if r.first < index then 0 else count), r.last - (if r.first < index then 0 else count), by have := r.ordered; omega⟩

theorem indexes_moved (index count : Nat) (runs : List Run) (apart : ∀ r ∈ runs, r.last < index ∨ index + count ≤ r.first) : ∀ done : List Run,
    indexes (runs.foldl (moved index count) done) = indexes done ++ (indexes runs).map (before index count) := by
  induction runs with
  | nil => intro done; simp [indexes]
  | cons r rest ih =>
    intro done
    have own := r.ordered
    rw [List.foldl_cons, ih fun other there => apart other (List.mem_cons_of_mem _ there)]
    show indexes (moved ..) ++ _ = _ ++ (r.indexes ++ indexes rest).map _
    rw [moved, a_selection_goes_to_the_end, List.map_append, List.append_assoc]
    congr 2
    simp only [Run.indexes, Run.count]
    rcases apart r (List.mem_cons_self ..) with less | more
    · rw [ite_eq_left (show r.first < index by omega)]
      refine ((List.map_congr_left fun one there => ?_).trans (List.map_id _)).symm
      have := List.mem_range'_1.mp there
      exact ite_eq_left (by omega)
    · rw [ite_eq_right (show ¬r.first < index by omega), show r.last - count + 1 - (r.first - count) = r.last + 1 - r.first by omega,
        ← List.map_sub_range' (by omega)]
      refine List.map_congr_left fun one there => ?_
      have := List.mem_range'_1.mp there
      exact (ite_eq_right (by omega)).symm

/-- After items left the source none of them is selected, and each other one has its new index and stands where it stood. -/
theorem places_after_items_left (index count : Nat) (some_ : 0 < count) (runs : List Run) :
    let gone : Run := ⟨index, index + count - 1, by omega⟩
    indexes ((remove [gone] runs).runs.foldl (moved index count) []) = ((indexes runs).filter (stays [gone])).map (before index count) := by
  intro gone
  have left := (what_is_removed_is_told_by_its_places [gone] runs (List.pairwise_singleton ..)).1
  rw [← left]
  refine (indexes_moved index count _ (fun r there => ?_) []).trans (List.nil_append _)
  have own := r.ordered
  have out : ∀ one, r.first ≤ one → one ≤ r.last → one < index ∨ index + count - 1 < one := by
    intro one from_ to
    have is : one ∈ indexes (remove [gone] runs).runs := List.mem_flatMap.mpr ⟨r, there, (mem_run r one).mpr ⟨from_, to⟩⟩
    rw [left] at is
    exact of_decide_eq_true (List.all_eq_true.mp (List.mem_filter.mp is).2 gone (List.mem_singleton.mpr rfl))
  have a := out r.first (Nat.le_refl _) own
  by_cases inside : r.first < index ∧ index ≤ r.last
  · have := out index (by omega) inside.2
    omega
  · omega

end FerroLean.Src.FerroUIControls.SelectedPlacesRemoved
