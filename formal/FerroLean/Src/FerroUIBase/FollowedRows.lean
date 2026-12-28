/-!
  # FerroLean.Src.FerroUIBase.FollowedRows

  Properties of one object that have the values of another have one handler at the source (`src/FerroUI.Base/property_store/follow_entry.rs`),
  where bindings have one for each of them.

  When a property of the source changes, the handler looks for the next row of it from the last one on, tells it, and looks again. Whoever hears
  of a value may end all of them, which empties the list.

  They have one place among those that hear the source, as have the values of a template that follow the templated parent
  (`Hearer` in `src/FerroUI.Base/ferro_object.rs`), which stands for a subscription of each.
  `one_place_for_many`: whoever has such a place is told as often and in the same order as with a place for each subscription.

  `the_same_rows_are_told`: the rows that are told are those that would be told if each had a handler of its own, in the same order, whatever is
  done where one is told, and none after the end.
-/

namespace FerroLean.Src.FerroUIBase.FollowedRows

variable {World : Type}

structure State (World : Type) where
  /-- The property of the source each row follows. -/
  rows : List Nat
  world : World

/-- `entries.iter().enumerate().skip(at).find(..)`, over the next `count` places. -/
def first (rows : List Nat) (property : Nat) : Nat → Nat → Option Nat
  | 0, _ => none
  | count + 1, place => if rows[place]? = some property then some place else first rows property count (place + 1)

/-- `source_changed`: `tell` takes the value of a row and has it told. -/
def loop (tell : Nat → State World → State World) (property : Nat) : Nat → Nat → State World → State World
  | 0, _, s => s
  | turns + 1, next, s => match first s.rows property (s.rows.length - next) next with
    | some found => loop tell property turns (found + 1) (tell found s)
    | none => s

/-- The handler of one row. -/
def own (tell : Nat → State World → State World) (property row : Nat) (s : State World) : State World :=
  if s.rows[row]? = some property then tell row s else s

/-- The handlers of `count` rows, one after the other. -/
def each (tell : Nat → State World → State World) (property : Nat) : Nat → Nat → State World → State World
  | 0, _, s => s
  | count + 1, row, s => each tell property count (row + 1) (own tell property row s)

theorem nothing_is_behind_the_last (rows : List Nat) (property : Nat) : ∀ (count place : Nat), rows.length ≤ place → first rows property count place = none := by
  intro count
  induction count with
  | zero => intro _ _; rfl
  | succ count ih =>
    intro place past
    have nobody : rows[place]? = none := List.getElem?_eq_none past
    simp only [first, nobody, reduceCtorEq, ite_false]
    exact ih (place + 1) (Nat.le_succ_of_le past)

/-- To look further than the list goes finds the same. -/
theorem looked_far_enough (rows : List Nat) (property : Nat) : ∀ (count place : Nat), rows.length ≤ place + count →
    first rows property (rows.length - place) place = first rows property count place := by
  intro count
  induction count with
  | zero =>
    intro place far
    have all : rows.length - place = 0 := by omega
    rw [all]
  | succ count ih =>
    intro place far
    by_cases there : place < rows.length
    · have more : rows.length - place = (rows.length - (place + 1)) + 1 := by omega
      rw [more]
      by_cases here : rows[place]? = some property
      · simp only [first, here, ite_true]
      · simp only [first, here, ite_false]
        exact ih (place + 1) (by omega)
    · have past : rows.length ≤ place := by omega
      exact (nothing_is_behind_the_last rows property _ place past).trans (nothing_is_behind_the_last rows property _ place past).symm

theorem the_rows_from_here_are_told (tell : Nat → State World → State World) (property : Nat)
    (ends : ∀ row s, (tell row s).rows = s.rows ∨ (tell row s).rows = []) :
    ∀ (count next turns : Nat) (s : State World), count ≤ turns → s.rows.length ≤ next + count →
      loop tell property turns next s = each tell property count next s := by
  intro count
  induction count with
  | zero =>
    intro next turns s _ far
    cases turns with
    | zero => rfl
    | succ turns =>
      have nobody := nothing_is_behind_the_last s.rows property (s.rows.length - next) next (by omega)
      simp only [loop, each, nobody]
  | succ count ih =>
    intro next turns s enough far
    cases turns with
    | zero => omega
    | succ turns =>
      have look := looked_far_enough s.rows property (count + 1) next (by omega)
      by_cases here : s.rows[next]? = some property
      · have found : first s.rows property (s.rows.length - next) next = some next := by rw [look]; simp only [first, here, ite_true]
        have short : (tell next s).rows.length ≤ next + 1 + count := by
          rcases ends next s with same | gone
          · rw [same]; omega
          · rw [gone]; simp
        simp only [loop, found, each, own, here, ite_true]
        exact ih (next + 1) turns (tell next s) (by omega) short
      · have further : first s.rows property (s.rows.length - next) next = first s.rows property (s.rows.length - (next + 1)) (next + 1) := by
          rw [look, looked_far_enough s.rows property count (next + 1) (by omega)]
          simp only [first, here, ite_false]
        have again := ih (next + 1) (turns + 1) s (by omega) (by omega)
        simp only [loop] at again
        simp only [loop, further, each, own, here, ite_false]
        exact again

/-- One handler tells the rows that would tell with a handler of each. `tell` may do anything, but of the rows it may only end all. -/
theorem the_same_rows_are_told (tell : Nat → State World → State World) (property : Nat)
    (ends : ∀ row s, (tell row s).rows = s.rows ∨ (tell row s).rows = []) (s : State World) :
    loop tell property s.rows.length 0 s = each tell property s.rows.length 0 s :=
  the_rows_from_here_are_told tell property ends s.rows.length 0 s.rows.length s (Nat.le_refl _) (by omega)

/-- After the end nobody is told. -/
theorem nobody_is_told_after_the_end (tell : Nat → State World → State World) (property : Nat) (world : World) :
    ∀ count row, each tell property count row ⟨[], world⟩ = ⟨[], world⟩ := by
  intro count
  induction count with
  | zero => intro _; rfl
  | succ count ih => intro row; simpa [each, own] using ih (row + 1)

/-- Who is told of a property: each place has somebody and the properties of its subscriptions, and tells once for each that is the one. -/
def told (property : Nat) (places : List (Nat × List Nat)) : List Nat :=
  places.flatMap fun place => (place.2.filter (· == property)).map fun _ => place.1

/-- Who is told with a place for each subscription. -/
def told_apart (property : Nat) (places : List (Nat × List Nat)) : List Nat :=
  ((places.flatMap fun place => place.2.map fun own => (place.1, own)).filter (fun one => one.2 == property)).map (fun one => one.1)

theorem one_place (property who : Nat) : ∀ properties : List Nat,
    (properties.filter (· == property)).map (fun _ => who) =
      ((properties.map fun own => (who, own)).filter (fun one => one.2 == property)).map (fun one => one.1) := by
  intro properties
  induction properties with
  | nil => rfl
  | cons own rest more =>
    by_cases h : (own == property) = true
    · simp only [List.map_cons, List.filter_cons, h, ite_true, more]
    · simp only [List.map_cons, List.filter_cons, h, ite_false, more, Bool.false_eq_true]

/-- One place that stands for several subscriptions tells as often and in the order in which places next to each other do. -/
theorem one_place_for_many (property : Nat) : ∀ places : List (Nat × List Nat), told property places = told_apart property places := by
  intro places
  induction places with
  | nil => rfl
  | cons place rest more =>
    have split : told_apart property (place :: rest) =
        ((place.2.map fun own => (place.1, own)).filter (fun one => one.2 == property)).map (fun one => one.1) ++ told_apart property rest := by
      simp only [told_apart, List.flatMap_cons, List.filter_append, List.map_append]
    rw [split, ← more, ← one_place]
    rfl

/-- Writes down who is told. -/
def noted (row : Nat) (s : State (List Nat)) : State (List Nat) := ⟨s.rows, s.world ++ [row]⟩

/-- Writes it down and ends all. -/
def ended (row : Nat) (s : State (List Nat)) : State (List Nat) := ⟨[], s.world ++ [row]⟩

/-- Three rows, of which the first and the last follow the property that changed; and the same where the first one ends all. -/
theorem told_in_their_order :
    (loop noted 7 3 0 ⟨[7, 8, 7], []⟩).world = [0, 2] ∧ (loop ended 7 3 0 ⟨[7, 8, 7], []⟩).world = [0] := by
  decide

end FerroLean.Src.FerroUIBase.FollowedRows
