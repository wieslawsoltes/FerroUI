/-!
  # FerroLean.Bindings.Avalonia.WayInBlocks

  A way through a tree of FerroUI crosses in blocks (`ferro_avalonia_tree_walk`): a call gives as many elements as it has room for, of one class if one
  is asked for, and the next call goes on after the last of them. An element is on a way once. The blocks are the whole way in its order, and a call with
  room for one finds the first of a class.
-/

namespace FerroLean.Bindings.Avalonia.WayInBlocks

/-- What is behind an element on a way. -/
def behind (x : Nat) : List Nat → List Nat
  | [] => []
  | y :: rest => if y = x then rest else behind x rest

/-- What a call looks at. -/
def left (way : List Nat) : (after : Option Nat) → List Nat
  | none => way
  | some x => behind x way

/-- One call. -/
def block (way : List Nat) (wanted : Nat → Bool) (room : Nat) (after : Option Nat) : List Nat := ((left way after).filter wanted).take room

/-- Calls until one gives nothing. -/
def blocks (way : List Nat) (wanted : Nat → Bool) (room : Nat) : (calls : Nat) → (after : Option Nat) → List Nat
  | 0, _ => []
  | calls + 1, after =>
    match (block way wanted room after).getLast? with
    | none => []
    | some last => block way wanted room after ++ blocks way wanted room calls (some last)

theorem behind_is_an_end (x : Nat) : ∀ way : List Nat, ∃ before, way = before ++ behind x way := by
  intro way
  induction way with
  | nil => exact ⟨[], rfl⟩
  | cons y rest ih =>
    simp only [behind]
    split
    · exact ⟨[y], rfl⟩
    · obtain ⟨before, is⟩ := ih
      exact ⟨y :: before, by rw [List.cons_append, ← is]⟩

theorem behind_skips (x : Nat) (rest : List Nat) : ∀ before : List Nat, x ∉ before → behind x (before ++ rest) = behind x rest := by
  intro before
  induction before with
  | nil => intro _; rfl
  | cons y more ih =>
    intro isNot
    simp only [List.mem_cons, not_or] at isNot
    simp only [List.cons_append, behind, ite_eq_right (Ne.symm isNot.1)]
    exact ih isNot.2

/-- Behind the last of some that are wanted are the others that are wanted. -/
theorem wanted_behind_the_last (wanted : Nat → Bool) (x : Nat) (others : List Nat) :
    ∀ (way given : List Nat), way.Nodup → way.filter wanted = given ++ others → given.getLast? = some x → (behind x way).filter wanted = others := by
  intro way
  induction way with
  | nil =>
    intro given _ is last
    simp only [List.filter_nil] at is
    have : given = [] := (List.append_eq_nil_iff.mp is.symm).1
    simp [this] at last
  | cons y rest ih =>
    intro given distinct is last
    have distinct := List.nodup_cons.mp distinct
    have isIn : x ∈ given := List.mem_of_getLast? last
    cases isWanted : wanted y with
    | false =>
      rw [List.filter_cons_of_neg (by simp [isWanted])] at is
      have there : x ∈ rest := (List.mem_filter.mp (is ▸ List.mem_append_left others isIn)).1
      have other : y ≠ x := fun same => distinct.1 (same ▸ there)
      simp only [behind, ite_eq_right other]
      exact ih given distinct.2 is last
    | true =>
      rw [List.filter_cons_of_pos isWanted] at is
      cases given with
      | nil => simp at last
      | cons first more =>
        simp only [List.cons_append, List.cons.injEq] at is
        cases more with
        | nil =>
          simp only [List.getLast?_singleton, Option.some.injEq] at last
          simp only [behind, ite_eq_left (is.1.trans last)]
          simpa using is.2
        | cons second more =>
          have last : (second :: more).getLast? = some x := by simpa [List.getLast?_cons_cons] using last
          have there : x ∈ rest := (List.mem_filter.mp (is.2 ▸ List.mem_append_left others (List.mem_of_getLast? last))).1
          have other : y ≠ x := fun same => distinct.1 (same ▸ there)
          simp only [behind, ite_eq_right other]
          exact ih (second :: more) distinct.2 is.2 last

theorem blocks_go_on (way : List Nat) (wanted : Nat → Bool) (room : Nat) (distinct : way.Nodup) :
    ∀ (calls : Nat) (after : Option Nat) (before : List Nat), way = before ++ left way after →
      ((left way after).filter wanted).length < calls → blocks way wanted (room + 1) calls after = (left way after).filter wanted := by
  intro calls
  induction calls with
  | zero => intro _ _ _ none; exact absurd none (Nat.not_lt_zero _)
  | succ calls ih =>
    intro after before is enough
    simp only [blocks]
    split
    · next none =>
      have none := List.getLast?_eq_none_iff.mp none
      simp only [block, List.take_eq_nil_iff, Nat.add_one_ne_zero, false_or] at none
      exact none.symm
    · next last isLast =>
      have parts : (left way after).filter wanted = block way wanted (room + 1) after ++ ((left way after).filter wanted).drop (room + 1) :=
        (List.take_append_drop _ _).symm
      have distinctBoth := List.nodup_append.mp (is ▸ distinct)
      have isIn : last ∈ left way after := (List.mem_filter.mp (List.mem_of_mem_take (List.mem_of_getLast? isLast))).1
      have isNot : last ∉ before := fun isThere => distinctBoth.2.2 last isThere last isIn rfl
      have same : left way (some last) = behind last (left way after) := by
        show behind last way = _
        conv => lhs; rw [is]
        exact behind_skips last _ before isNot
      have others : (left way (some last)).filter wanted = ((left way after).filter wanted).drop (room + 1) := by
        rw [same]
        exact wanted_behind_the_last wanted last _ _ _ distinctBoth.2.1 parts isLast
      obtain ⟨more, isEnd⟩ := behind_is_an_end last way
      have some := List.length_pos_of_mem (List.mem_of_mem_take (List.mem_of_getLast? isLast))
      rw [ih (.some last) more isEnd (by rw [others, List.length_drop]; omega), others]
      exact parts.symm

/-- The blocks of a way are the wanted elements of the whole way, in its order, whatever room a call has. -/
theorem blocks_are_the_way (way : List Nat) (wanted : Nat → Bool) (room : Nat) (distinct : way.Nodup) :
    blocks way wanted (room + 1) (way.length + 1) none = way.filter wanted :=
  blocks_go_on way wanted room distinct _ none [] rfl (Nat.lt_succ_of_le (List.length_filter_le _ _))

/-- With room for one, the first call finds the first element of a class (`Find`). -/
theorem room_for_one_finds_the_first (way : List Nat) (wanted : Nat → Bool) : (block way wanted 1 none).head? = way.find? wanted := by
  simp only [block, left, List.head?_take, Nat.one_ne_zero, ite_false, List.head?_filter]

/-- Counterexample: where an element is on a way twice, a call does not know after which of the two it goes on, and elements are given again. -/
theorem an_element_that_comes_twice_turns_back : blocks [1, 2, 1, 3] (fun _ => true) 3 3 none = [1, 2, 1, 2, 1, 3] := by decide

end FerroLean.Bindings.Avalonia.WayInBlocks
