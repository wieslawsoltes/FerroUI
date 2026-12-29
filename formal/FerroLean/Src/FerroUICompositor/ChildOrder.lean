/-!
  # FerroLean.Src.FerroUICompositor.ChildOrder

  The numbers of the child visuals after their list was read again (`src/FerroUI.Compositor/server/child_order.rs`). The ones at
  the start and at the end of both lists that are the same are not looked at one by one; of those between, some are taken for moved
  (`find_moved`, whose law is in `FewestMoved`), and each other one has a pair of numbers. A child that has a number now is there, and each one
  that was there before has one or is told as moved.

  Trusted: a search by halves in pairs whose first numbers rise finds the pair with a number where there is one; that they rise is
  `FewestMoved.the_others_are_in_the_order_they_had`. No child is in a list twice.
-/

namespace FerroLean.Src.FerroUICompositor.ChildOrder

/-- How many are the same at the start of both lists. -/
def same : List Nat → List Nat → Nat
  | a :: before, b :: now => if a = b then same before now + 1 else 0
  | _, _ => 0

theorem same_is (before : List Nat) : ∀ now : List Nat, same before now ≤ before.length ∧ same before now ≤ now.length ∧
    ∀ place, place < same before now → before[place]? = now[place]? := by
  induction before with
  | nil => intro now; simp [same]
  | cons a before ih =>
    intro now
    cases now with
    | nil => simp [same]
    | cons b now =>
      unfold same
      split
      · next is =>
        obtain ⟨x, y, z⟩ := ih now
        refine ⟨Nat.succ_le_succ x, Nat.succ_le_succ y, fun place less => ?_⟩
        cases place with
        | zero => simp [is]
        | succ place => simpa using z place (Nat.lt_of_succ_lt_succ less)
      · simp

/-- `ChildOrder`. -/
structure Order where
  first : Nat
  between : List (Nat × Nat)
  /-- Where the ones that are the same at the end begin, before and now. -/
  last : Nat × Nat
  count_last : Nat
  moved : List Nat

/-- The number the child at `number` now had before, among those from `first` on and before `past`: `None` for one that came. -/
def found (before now : List Nat) (first past number : Nat) : Option Nat :=
  (List.range' first (past - first)).find? fun place => before[place]? == now[number]?

/-- `ChildOrder::between`, with what `find_moved` says of each number between. -/
def between (before now : List Nat) (is_moved : Nat → Bool) : Order :=
  let first := same before now
  let left := min before.length now.length - first
  let last := min (same before.reverse now.reverse) left
  let numbers := List.range' first (now.length - last - first)
  let was := found before now first (before.length - last)
  { first, last := (before.length - last, now.length - last), count_last := last
    between := numbers.filterMap fun number => if is_moved number then none else (was number).map (·, number)
    moved := numbers.filter fun number => is_moved number && (was number).isSome }

/-- `ChildOrder::number_now`. -/
def number_now (order : Order) (was : Nat) : Option Nat :=
  if was < order.first then some was
  else if order.last.1 ≤ was then if was - order.last.1 < order.count_last then some (order.last.2 + was - order.last.1) else none
  else (order.between.find? (·.1 == was)).map (·.2)

/-- The children at the end of both lists are the same ones. -/
theorem same_at_the_end (before now : List Nat) (count place : Nat) (le : count ≤ same before.reverse now.reverse) (less : place < count) :
    before[before.length - count + place]? = now[now.length - count + place]? := by
  obtain ⟨x, y, z⟩ := same_is before.reverse now.reverse
  rw [List.length_reverse] at x y
  have both := z (count - 1 - place) (by omega)
  rw [List.getElem?_reverse (by omega), List.getElem?_reverse (by omega)] at both
  rw [show before.length - count + place = before.length - 1 - (count - 1 - place) by omega,
    show now.length - count + place = now.length - 1 - (count - 1 - place) by omega]
  exact both

/-- The child visual that had a number has the one it is given: it is the same one, whatever came, left or moved. -/
theorem the_child_at_its_number_is_the_same_one (before now : List Nat) (is_moved : Nat → Bool) (was number : Nat)
    (h : number_now (between before now is_moved) was = some number) : was < before.length ∧ before[was]? = now[number]? := by
  obtain ⟨x, y, z⟩ := same_is before now
  unfold number_now between at h
  dsimp only at h
  obtain ⟨last, last_is⟩ : ∃ last, last = min (same before.reverse now.reverse) (min before.length now.length - same before now) := ⟨_, rfl⟩
  simp only [← last_is] at h
  split at h
  · next less => cases h; exact ⟨by omega, z was less⟩
  · split at h
    · split at h
      · next less =>
        cases h
        have ends := same_at_the_end before now last (was - (before.length - last)) (by omega) less
        rw [show before.length - last + (was - (before.length - last)) = was by omega,
          show now.length - last + (was - (before.length - last)) = now.length - last + was - (before.length - last) by omega] at ends
        exact ⟨by omega, ends⟩
      · cases h
    · obtain ⟨⟨a, b⟩, pair, rfl⟩ := Option.map_eq_some_iff.mp h
      have key : a = was := by simpa using List.find?_some pair
      obtain ⟨n, _, is⟩ := List.mem_filterMap.mp (List.mem_of_find?_eq_some pair)
      split at is
      · cases is
      · obtain ⟨p, there, both⟩ := Option.map_eq_some_iff.mp is
        cases both
        have there : found before now _ _ b = some a := there
        have equal : before[a]? = now[b]? := by simpa using List.find?_some there
        have place := List.mem_range'_1.mp (List.mem_of_find?_eq_some there)
        subst key
        exact ⟨by omega, equal⟩

/-- A child that is in both lists has its number, or is told as moved: none is lost. -/
theorem each_child_that_stays_has_its_number_or_is_moved (before now : List Nat) (is_moved : Nat → Bool)
    (once_before : before.Nodup) (once_now : now.Nodup) (was number child : Nat) (a : before[was]? = some child) (b : now[number]? = some child) :
    number_now (between before now is_moved) was = some number ∨ number ∈ (between before now is_moved).moved := by
  obtain ⟨x, y, z⟩ := same_is before now
  obtain ⟨was_in, _⟩ := List.getElem?_eq_some_iff.mp a
  obtain ⟨number_in, _⟩ := List.getElem?_eq_some_iff.mp b
  -- A child is at one place of each list.
  have at_before : ∀ other, before[other]? = some child → was = other := fun other h => (List.Nodup.getElem?_inj was_in once_before).mp (a.trans h.symm)
  have at_now : ∀ other, now[other]? = some child → number = other := fun other h => (List.Nodup.getElem?_inj number_in once_now).mp (b.trans h.symm)
  unfold number_now between
  dsimp only
  obtain ⟨last, last_is⟩ : ∃ last, last = min (same before.reverse now.reverse) (min before.length now.length - same before now) := ⟨_, rfl⟩
  simp only [← last_is]
  have end_ := fun place => same_at_the_end before now last place (by omega)
  split
  · next less => exact .inl (congrArg some (at_now was (z was less ▸ a)).symm)
  · next behind =>
    split
    · next ends =>
      have equal := end_ (was - (before.length - last)) (by omega)
      rw [show before.length - last + (was - (before.length - last)) = was by omega, a] at equal
      have := at_now _ equal.symm
      exact .inl (by rw [ite_eq_left (by omega)]; exact congrArg some (by omega))
    · next middle =>
      have number_there : number ∈ List.range' (same before now) (now.length - last - same before now) := by
        refine List.mem_range'_1.mpr ⟨Nat.le_of_not_lt fun less => ?_, Nat.lt_of_not_le fun more => ?_⟩
        · have := at_before number (z number less ▸ b)
          omega
        · have equal := end_ (number - (now.length - last)) (by omega)
          rw [show now.length - last + (number - (now.length - last)) = number by omega, b] at equal
          have := at_before _ equal
          omega
      have was_found : found before now (same before now) (before.length - last) number = some was := by
        unfold found
        cases is : (List.range' (same before now) (before.length - last - same before now)).find? fun place => before[place]? == now[number]? with
        | none =>
          have := List.find?_eq_none.mp is was (List.mem_range'_1.mpr (by omega))
          simp [a, b] at this
        | some other =>
          have equal : before[other]? = now[number]? := by simpa using List.find?_some is
          rw [at_before other (equal.trans b)]
      cases moves : is_moved number with
      | true => exact .inr (List.mem_filter.mpr ⟨number_there, by simp [moves, was_found]⟩)
      | false =>
        refine .inl ?_
        cases is : (List.filterMap (fun number => if is_moved number then none else
            (found before now (same before now) (before.length - last) number).map (·, number))
            (List.range' (same before now) (now.length - last - same before now))).find? (·.1 == was) with
        | none =>
          have := List.find?_eq_none.mp is (was, number) (List.mem_filterMap.mpr ⟨number, number_there, by simp [moves, was_found]⟩)
          simp at this
        | some pair =>
          obtain ⟨other, place⟩ := pair
          have key : other = was := by simpa using List.find?_some is
          obtain ⟨n, _, made⟩ := List.mem_filterMap.mp (List.mem_of_find?_eq_some is)
          split at made
          · cases made
          · obtain ⟨p, there, both⟩ := Option.map_eq_some_iff.mp made
            cases both
            have equal : before[other]? = now[place]? := by
              have there : (List.range' _ _).find? _ = some other := there
              simpa using List.find?_some there
            rw [key, a] at equal
            exact congrArg some (at_now place equal.symm).symm

end FerroLean.Src.FerroUICompositor.ChildOrder
