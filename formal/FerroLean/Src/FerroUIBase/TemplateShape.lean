/-!
  # FerroLean.Src.FerroUIBase.TemplateShape

  The lists of properties that the elements of a template have together (`src/FerroUI.Base/property_store/template_shape.rs`).

  An element has a list and says how many of its first items are its own. When it gets another item it goes on in the list if that says the same at
  this place, adds the item if the list ends there, goes over to a list that began the same way and says the same here, or has such a one made.

  `nobody_else_is_touched`: whatever others get, the own items of an element stay the first ones of its list, in their order.
  `the_item_comes_behind`: an element that gets an item has its own items and this one behind them, in the list it has then.
  `lists_stay_in_order`: what the lists say of each other stays true, so that both hold after every history.
-/

namespace FerroLean.Src.FerroUIBase.TemplateShape

/-- `a` is how `b` begins. -/
def Begins (a b : List Nat) : Prop := ∃ rest, b = a ++ rest

theorem begins_itself (a : List Nat) : Begins a a := ⟨[], (List.append_nil a).symm⟩

theorem begins_further {a b c : List Nat} (first : Begins a b) (second : Begins b c) : Begins a c := by
  obtain ⟨r, hr⟩ := first
  obtain ⟨s, hs⟩ := second
  exact ⟨r ++ s, by rw [hs, hr, List.append_assoc]⟩

/-- A list that begins with `own` and has `item` at the place behind them begins with both. -/
theorem one_more {own list : List Nat} {item : Nat} (b : Begins own list) (h : list[own.length]? = some item) : Begins (own ++ [item]) list := by
  obtain ⟨rest, hr⟩ := b
  subst hr
  rw [List.getElem?_append_right (Nat.le_refl _), Nat.sub_self] at h
  cases rest with
  | nil => cases h
  | cons x more =>
    have same : x = item := by simpa using h
    exact ⟨more, by rw [same, List.append_assoc]; rfl⟩

theorem begins_with_its_first {own list : List Nat} (h : list.take own.length = own) : Begins own list :=
  ⟨list.drop own.length, by
    have both := List.take_append_drop own.length list
    rw [h] at both
    exact both.symm⟩

theorem its_first {own list : List Nat} (b : Begins own list) : list.take own.length = own := by
  obtain ⟨rest, hr⟩ := b
  rw [hr, List.take_append_of_le_length (Nat.le_refl _), List.take_length]

/-- A list that goes on with another: from which one, after how many items, and which. -/
structure Branch where
  list : Nat
  common : Nat
  other : Nat

/-- The items of each list, by its number, and how many lists there are. -/
structure World where
  items : Nat → List Nat
  branches : List Branch
  made : Nat

/-- `TemplateShape::after`, for an element with a list, that has so many items of its own and gets another. -/
def after (w : World) (list count item : Nat) : World × Nat :=
  if (w.items list)[count]? = some item then (w, list)
  else if (w.items list).length ≤ count then
    ({ w with items := fun n => if n = list then w.items list ++ [item] else w.items n }, list)
  else match w.branches.find? (fun b => b.list == list && b.common == count && (w.items b.other)[count]? == some item) with
    | some b => (w, b.other)
    | none =>
      ({ items := fun n => if n = w.made then (w.items list).take count ++ [item] else w.items n
         branches := w.branches ++ [⟨list, count, w.made⟩]
         made := w.made + 1 }, w.made)

/-- What the lists say of each other. -/
structure Fits (w : World) : Prop where
  nothing_yet : ∀ n, w.made ≤ n → w.items n = []
  common : ∀ b ∈ w.branches, b.common ≤ (w.items b.list).length ∧ b.common ≤ (w.items b.other).length ∧
    (w.items b.other).take b.common = (w.items b.list).take b.common

/-- Items only come at the end of a list. -/
theorem lists_only_grow (w : World) (f : Fits w) (list count item n : Nat) : Begins (w.items n) ((after w list count item).1.items n) := by
  unfold after
  split
  · exact begins_itself _
  · split
    · by_cases h : n = list
      · subst h
        exact ⟨[item], by simp only [ite_true]⟩
      · exact ⟨[], by simp only [h, ite_false, List.append_nil]⟩
    · split
      · exact begins_itself _
      · by_cases h : n = w.made
        · refine ⟨(w.items list).take count ++ [item], ?_⟩
          rw [h, f.nothing_yet w.made (Nat.le_refl _)]
          simp only [ite_true, List.nil_append]
        · exact ⟨[], by simp only [h, ite_false, List.append_nil]⟩

/-- An element that goes on takes nothing from the others. -/
theorem nobody_else_is_touched (w : World) (f : Fits w) (list count item : Nat) (other : Nat) (own : List Nat) (has : Begins own (w.items other)) :
    Begins own ((after w list count item).1.items other) :=
  begins_further has (lists_only_grow w f list count item other)

/-- An element that gets an item has it behind its own. -/
theorem the_item_comes_behind (w : World) (f : Fits w) (list item : Nat) (own : List Nat) (has : Begins own (w.items list)) :
    Begins (own ++ [item]) ((after w list own.length item).1.items (after w list own.length item).2) := by
  unfold after
  split
  · next h => exact one_more has h
  · split
    · next short =>
      obtain ⟨rest, hr⟩ := has
      have none_left : rest = [] := by
        rw [hr, List.length_append] at short
        exact List.eq_nil_of_length_eq_zero (by omega)
      refine ⟨[], ?_⟩
      simp only [ite_true]
      rw [hr, none_left, List.append_nil, List.append_nil]
    · split
      · next b found =>
        have there := List.mem_of_find?_eq_some found
        have is := List.find?_some found
        simp only [Bool.and_eq_true, beq_iff_eq] at is
        obtain ⟨⟨of_list, at_count⟩, says⟩ := is
        have same := (f.common b there).2.2
        rw [of_list, at_count, its_first has] at same
        exact one_more (begins_with_its_first same) says
      · refine ⟨[], ?_⟩
        simp only [ite_true, List.append_nil]
        rw [its_first has]

/-- The first items that two lists have in common stay so when both only grow. -/
theorem common_stays {a b a' b' : List Nat} {count : Nat} (ga : Begins a a') (gb : Begins b b') (ha : count ≤ a.length) (hb : count ≤ b.length)
    (same : b.take count = a.take count) : count ≤ a'.length ∧ count ≤ b'.length ∧ b'.take count = a'.take count := by
  obtain ⟨r, hr⟩ := ga
  obtain ⟨s, hs⟩ := gb
  subst hr
  subst hs
  refine ⟨?_, ?_, ?_⟩
  · rw [List.length_append]; omega
  · rw [List.length_append]; omega
  · rw [List.take_append_of_le_length hb, List.take_append_of_le_length ha, same]

theorem lists_stay_in_order (w : World) (f : Fits w) (list count item : Nat) (is_made : list < w.made) : Fits (after w list count item).1 := by
  have grown := lists_only_grow w f list count item
  have old : ∀ b ∈ w.branches, b.common ≤ ((after w list count item).1.items b.list).length ∧ b.common ≤ ((after w list count item).1.items b.other).length ∧
      ((after w list count item).1.items b.other).take b.common = ((after w list count item).1.items b.list).take b.common :=
    fun b h => common_stays (grown b.list) (grown b.other) (f.common b h).1 (f.common b h).2.1 (f.common b h).2.2
  revert old
  unfold after
  split
  · exact fun _ => f
  · split
    · intro old
      refine ⟨fun n past => ?_, old⟩
      have another : n ≠ list := by
        intro h
        rw [h] at past
        exact absurd is_made (Nat.not_lt.mpr past)
      simp only [another, ite_false]
      exact f.nothing_yet n past
    · next long =>
      split
      · exact fun _ => f
      · intro old
        refine ⟨fun n past => ?_, fun b h => ?_⟩
        · have another : n ≠ w.made := by
            intro h
            rw [h] at past
            exact absurd past (Nat.not_succ_le_self _)
          simp only [another, ite_false]
          exact f.nothing_yet n (Nat.le_of_succ_le past)
        · rcases List.mem_append.mp h with known | new
          · exact old b known
          · have is : b = ⟨list, count, w.made⟩ := by simpa using new
            subst is
            have another : list ≠ w.made := Nat.ne_of_lt is_made
            have length : ((w.items list).take count).length = count := by
              rw [List.length_take]
              omega
            simp only [another, ite_false, ite_true]
            refine ⟨by omega, ?_, ?_⟩
            · rw [List.length_append, length]
              omega
            · rw [List.take_append_of_le_length (Nat.le_of_eq length.symm), List.take_take, Nat.min_self]

/-- Two elements with the same three items have one list; one with another second item has its own, and the first two see nothing of it. -/
theorem an_example :
    let start : World := ⟨fun _ => [], [], 1⟩
    let a := after (after (after start 0 0 5).1 0 1 6).1 0 2 7
    let b := after (after (after a.1 0 0 5).1 0 1 6).1 0 2 7
    let c := after (after b.1 0 0 5).1 0 1 8
    (a.2, b.2, c.2) = (0, 0, 1) ∧ c.1.items 0 = [5, 6, 7] ∧ c.1.items 1 = [5, 8] := by
  decide

end FerroLean.Src.FerroUIBase.TemplateShape
