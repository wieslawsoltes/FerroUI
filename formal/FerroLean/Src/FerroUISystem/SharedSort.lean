/-!
  # FerroLean.Src.FerroUISystem.SharedSort

  One body that sorts items of every type (`src/FerroUI.System/collections/shared_sort.rs`).

  The places of the items are sorted, and then the items are moved: `order p` says where the item of the place `p` is now. The loop walks each
  cycle of that once. It swaps the item it finds with the one that belongs there, takes the place that is free now, and stops where the cycle began.

  `every_item_is_in_its_place`: where the loop ends, each place has the item it is given by the order, whatever the order is, as long as no item is
  asked for twice. The model gives each cycle a number of turns, and answers nothing where they are not enough.
-/

namespace FerroLean.Src.FerroUISystem.SharedSort

variable {α : Type}

structure Places (α : Type) where
  order : Nat → Nat
  items : Nat → α

/-- `std::mem::replace(&mut order[place], place)`. -/
def named (order : Nat → Nat) (place : Nat) : Nat → Nat := fun p => if p = place then place else order p

/-- `swap_nonoverlapping`. -/
def swapped (items : Nat → α) (one other : Nat) : Nat → α :=
  fun p => if p = one then items other else if p = other then items one else items p

/-- The inner loop, for a cycle that began at `start`. -/
def walk (start : Nat) : Nat → Nat → Places α → Option (Places α)
  | 0, _, _ => none
  | turns + 1, place, s =>
    if s.order place = start then some ⟨named s.order place, s.items⟩
    else walk start turns (s.order place) ⟨named s.order place, swapped s.items place (s.order place)⟩

/-- The outer loop. -/
def move (turns : Nat) : Nat → Places α → Option (Places α)
  | 0, s => some s
  | n + 1, s => (move turns n s).bind (walk n turns n)

/-- Between two cycles: the items are where the order says, and no place is named twice. -/
structure Settled (wanted : Nat → α) (s : Places α) : Prop where
  there : ∀ p, s.items (s.order p) = wanted p
  once : ∀ p q, s.order p = s.order q → p = q

/-- A place whose item is still to come. -/
def Open (s : Places α) (place p : Nat) : Prop := p = place ∨ s.order p ≠ p

/-- In a cycle: the item of `start` is at `place`, where the loop is. -/
structure Walking (wanted : Nat → α) (start place : Nat) (s : Places α) : Prop where
  done : ∀ p, p ≠ place → s.order p = p → s.items p = wanted p
  rest : ∀ p, Open s place p → s.order p ≠ start → s.items (s.order p) = wanted p
  carried : ∀ p, Open s place p → s.order p = start → s.items place = wanted p
  once : ∀ p q, Open s place p → Open s place q → s.order p = s.order q → p = q
  begun : place ≠ start → (∀ p, Open s place p → s.order p ≠ place) ∧ s.order start = start
  inside : ∀ p, Open s place p → s.order p ≠ start → Open s place (s.order p)

theorem named_here (order : Nat → Nat) (place : Nat) : named order place place = place := by simp [named]

theorem named_there (order : Nat → Nat) (place p : Nat) (other : p ≠ place) : named order place p = order p := by simp [named, other]

theorem a_cycle_begins (wanted : Nat → α) (start : Nat) (s : Places α) (ok : Settled wanted s) : Walking wanted start start s where
  done p _ stays := by have := ok.there p; rwa [stays] at this
  rest p _ _ := ok.there p
  carried p _ last := by have := ok.there p; rwa [last] at this
  once p q _ _ same := ok.once p q same
  begun other := absurd rfl other
  inside p isOpen other := by
    refine .inr fun same => ?_
    have stays : s.order p = p := ok.once _ _ same
    rcases isOpen with is | moves
    · exact other (stays.trans is)
    · exact moves stays

theorem a_turn_goes_on (wanted : Nat → α) (start place : Nat) (s : Places α) (ok : Walking wanted start place s) (further : s.order place ≠ start) :
    Walking wanted start (s.order place) ⟨named s.order place, swapped s.items place (s.order place)⟩ := by
  have here : Open s place place := .inl rfl
  have differs : s.order place ≠ place := by
    intro same
    exact (ok.begun (fun is => further (same.trans is))).1 place here same
  have still : ∀ p, Open ⟨named s.order place, swapped s.items place (s.order place)⟩ (s.order place) p →
      p ≠ place ∧ Open s place p ∧ named s.order place p = s.order p := by
    intro p isOpen
    have other : p ≠ place := by
      intro is
      rcases isOpen with next | moves
      · exact differs (next.symm.trans is)
      · exact moves (by rw [is]; exact named_here s.order place)
    refine ⟨other, ?_, named_there s.order place p other⟩
    rcases isOpen with next | moves
    · rw [next]; exact ok.inside place here further
    · exact .inr fun same => moves ((named_there s.order place p other).trans same)
  have elsewhere : ∀ p, p ≠ place → Open s place p → s.order p ≠ s.order place := fun p other isOpen same => other (ok.once p place isOpen here same)
  have free : ∀ p, Open s place p → s.order p ≠ start → s.order p ≠ place := by
    intro p isOpen other same
    by_cases first : place = start
    · exact other (same.trans first)
    · exact (ok.begun first).1 p isOpen same
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro p other stays
    by_cases is : p = place
    · rw [is]
      have found := ok.rest place here further
      simpa [swapped] using found
    · have before : s.order p = p := (named_there s.order place p is).symm.trans stays
      have found := ok.done p is before
      simpa [swapped, is, other] using found
  · intro p isOpen other
    obtain ⟨notHere, was, same⟩ := still p isOpen
    have to : s.order p ≠ start := fun e => other (same.trans e)
    have found := ok.rest p was to
    show swapped s.items place (s.order place) (named s.order place p) = wanted p
    rw [same]
    simpa [swapped, free p was to, elsewhere p notHere was] using found
  · intro p isOpen last
    obtain ⟨_, was, same⟩ := still p isOpen
    have found := ok.carried p was (same.symm.trans last)
    simpa [swapped, differs] using found
  · intro p q openP openQ e
    obtain ⟨_, wasP, sameP⟩ := still p openP
    obtain ⟨_, wasQ, sameQ⟩ := still q openQ
    exact ok.once p q wasP wasQ (sameP.symm.trans (e.trans sameQ))
  · intro _
    refine ⟨fun p isOpen e => ?_, ?_⟩
    · obtain ⟨notHere, was, same⟩ := still p isOpen
      exact elsewhere p notHere was (same.symm.trans e)
    · by_cases first : place = start
      · show named s.order place start = start
        rw [← first]; exact named_here s.order place
      · exact (named_there s.order place start (Ne.symm first)).trans (ok.begun first).2
  · intro p isOpen other
    obtain ⟨_, was, same⟩ := still p isOpen
    have to : s.order p ≠ start := fun e => other (same.trans e)
    show Open _ _ (named s.order place p)
    rw [same]
    rcases ok.inside p was to with is | moves
    · exact absurd is (free p was to)
    · exact .inr fun e => moves ((named_there s.order place (s.order p) (free p was to)).symm.trans e)

theorem a_cycle_ends (wanted : Nat → α) (start place : Nat) (s : Places α) (ok : Walking wanted start place s) (last : s.order place = start) :
    Settled wanted ⟨named s.order place, s.items⟩ ∧ named s.order place start = start := by
  have here : Open s place place := .inl rfl
  have goesOn : ∀ p, p ≠ place → s.order p ≠ p → s.order p ≠ start := fun p other moves e =>
    other (ok.once p place (.inr moves) here (e.trans last.symm))
  have notHere : ∀ p, p ≠ place → s.order p ≠ place := by
    intro p other e
    by_cases stays : s.order p = p
    · exact other (stays.symm.trans e)
    · by_cases first : place = start
      · exact goesOn p other stays (e.trans first)
      · exact (ok.begun first).1 p (.inr stays) e
  have apart : ∀ p q, p ≠ place → q ≠ place → s.order p = p → s.order q ≠ q → s.order p ≠ s.order q := by
    intro p q otherP otherQ stays moves e
    rcases ok.inside q (.inr moves) (goesOn q otherQ moves) with is | further
    · exact notHere q otherQ is
    · rw [← e, stays] at further
      exact further stays
  refine ⟨⟨fun p => ?_, fun p q e => ?_⟩, ?_⟩
  · show s.items (named s.order place p) = wanted p
    by_cases is : p = place
    · rw [is, named_here]; exact ok.carried place here last
    · rw [named_there s.order place p is]
      by_cases stays : s.order p = p
      · rw [stays]; exact ok.done p is stays
      · exact ok.rest p (.inr stays) (goesOn p is stays)
  · have e : named s.order place p = named s.order place q := e
    by_cases isP : p = place
    · by_cases isQ : q = place
      · exact isP.trans isQ.symm
      · rw [isP, named_here, named_there s.order place q isQ] at e
        exact absurd e.symm (notHere q isQ)
    · by_cases isQ : q = place
      · rw [isQ, named_here, named_there s.order place p isP] at e
        exact absurd e (notHere p isP)
      · rw [named_there s.order place p isP, named_there s.order place q isQ] at e
        by_cases staysP : s.order p = p
        · by_cases staysQ : s.order q = q
          · exact staysP.symm.trans (e.trans staysQ)
          · exact absurd e (apart p q isP isQ staysP staysQ)
        · by_cases staysQ : s.order q = q
          · exact absurd e.symm (apart q p isQ isP staysQ staysP)
          · exact ok.once p q (.inr staysP) (.inr staysQ) e
  · by_cases first : place = start
    · rw [← first]; exact named_here s.order place
    · exact (named_there s.order place start (Ne.symm first)).trans (ok.begun first).2

theorem a_place_stays_named (order : Nat → Nat) (place p : Nat) (stays : order p = p) : named order place p = p := by
  by_cases is : p = place
  · rw [is]; exact named_here order place
  · rw [named_there order place p is]; exact stays

theorem a_cycle_is_walked (wanted : Nat → α) (start : Nat) : ∀ (turns place : Nat) (s r : Places α), Walking wanted start place s →
    walk start turns place s = some r → Settled wanted r ∧ r.order start = start ∧ ∀ p, s.order p = p → r.order p = p := by
  intro turns
  induction turns with
  | zero => intro place s r _ ends; simp [walk] at ends
  | succ turns ih =>
    intro place s r ok ends
    by_cases last : s.order place = start
    · have found := a_cycle_ends wanted start place s ok last
      simp only [walk, last, ite_true, Option.some.injEq] at ends
      subst ends
      exact ⟨found.1, found.2, fun p stays => a_place_stays_named s.order place p stays⟩
    · simp only [walk, last, ite_false] at ends
      have ⟨settled, first, stay⟩ := ih _ _ r (a_turn_goes_on wanted start place s ok last) ends
      exact ⟨settled, first, fun p stays => stay p (a_place_stays_named s.order place p stays)⟩

theorem places_are_named_one_after_the_other (wanted : Nat → α) (turns : Nat) (s : Places α) (ok : Settled wanted s) :
    ∀ (n : Nat) (r : Places α), move turns n s = some r → Settled wanted r ∧ ∀ p, p < n → r.order p = p := by
  intro n
  induction n with
  | zero =>
    intro r ends
    simp only [move, Option.some.injEq] at ends
    subst ends
    exact ⟨ok, fun p below => absurd below (Nat.not_lt_zero p)⟩
  | succ n ih =>
    intro r ends
    simp only [move, Option.bind_eq_some_iff] at ends
    obtain ⟨before, moved, walked⟩ := ends
    have ⟨settled, named⟩ := ih before moved
    have ⟨after, first, stay⟩ := a_cycle_is_walked wanted n turns n before r (a_cycle_begins wanted n before settled) walked
    refine ⟨after, fun p below => ?_⟩
    by_cases is : p = n
    · rw [is]; exact first
    · exact stay p (named p (by omega))

/-- Where the loop ends, each place has the item the order gives it, and none is lost: whatever comparison the places were sorted with. -/
theorem every_item_is_in_its_place (turns n : Nat) (order : Nat → Nat) (items : Nat → α) (once : ∀ p q, order p = order q → p = q) (r : Places α)
    (ends : move turns n ⟨order, items⟩ = some r) (p : Nat) (below : p < n) : r.items p = items (order p) := by
  have ⟨settled, named⟩ := places_are_named_one_after_the_other (fun p => items (order p)) turns ⟨order, items⟩ ⟨fun _ => rfl, once⟩ n r ends
  have found := settled.there p
  rwa [named p below] at found

/-- One cycle through four places, and one of a place that stays. -/
theorem a_cycle_of_four_ends :
    (move 4 5 ⟨fun p => [2, 0, 3, 1].getD p p, fun p => 10 * p⟩).map (fun r => (List.range 5).map r.items) = some [20, 0, 30, 10, 40] := by
  decide

end FerroLean.Src.FerroUISystem.SharedSort
