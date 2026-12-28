/-!
  # FerroLean.Src.FerroUIPlatformCore.WaitingWords

  The two words of the priorities that wait (`src/FerroUI.Base/threading/dispatcher_priority_queue.rs`), for who reads them without the lock of the queue.
-/

namespace FerroLean.Src.FerroUIPlatformCore.WaitingWords

/-- What FerroUI does with the two words others read without its lock, one after the other: the priorities of turns that have no item yet, and those of the
items. The items come after that, that of the highest priority first. -/
def words (arrived waiting : Nat → Bool) (items : List (Nat → Bool)) : List ((Nat → Bool) × (Nat → Bool)) :=
  (arrived, waiting) :: (arrived, fun p => waiting p || arrived p) :: ((fun _ => false), fun p => waiting p || arrived p) ::
    items.map fun waiting => ((fun _ => false), waiting)

/-- The first two times the turns are in the first word, and after the first one the highest priority is in the second. -/
theorem each_time (arrived waiting : Nat → Bool) (items : List (Nat → Bool)) (highest : Nat)
    (waits : arrived highest = true ∨ waiting highest = true) (kept : ∀ item ∈ items, item highest = true) (now : (Nat → Bool) × (Nat → Bool)) :
    ∀ k : Nat, (words arrived waiting items)[k]? = some now → (k < 2 → now.1 = arrived) ∧ (now.2 highest = true ∨ k = 0 ∧ now.2 = waiting) := by
  have both : (waiting highest || arrived highest) = true := by rcases waits with w | w <;> simp [w]
  intro k isThere
  match k, isThere with
  | 0, isThere => cases isThere; exact ⟨fun _ => rfl, .inr ⟨rfl, rfl⟩⟩
  | 1, isThere => cases isThere; exact ⟨fun _ => rfl, .inl both⟩
  | 2, isThere => cases isThere; exact ⟨fun early => absurd early (by decide), .inl both⟩
  | k + 3, isThere =>
    have later : (items.map fun waiting => ((fun _ => false : Nat → Bool), waiting))[k]? = some now := isThere
    rw [List.getElem?_map] at later
    cases item : items[k]? with
    | none => rw [item] at later; cases later
    | some one => rw [item] at later; cases later; exact ⟨fun early => absurd early (by omega), .inl (kept one (List.mem_of_getElem? item))⟩

/-- Who reads the first word and then the second one finds the highest priority that waits, whatever FerroUI does between the two. -/
theorem found_in_one_of_two_words (arrived waiting : Nat → Bool) (items : List (Nat → Bool)) (highest : Nat)
    (waits : arrived highest = true ∨ waiting highest = true) (kept : ∀ item ∈ items, item highest = true)
    (i j : Nat) (inOrder : i ≤ j) (first second : (Nat → Bool) × (Nat → Bool))
    (read : (words arrived waiting items)[i]? = some first) (readThen : (words arrived waiting items)[j]? = some second) :
    first.1 highest = true ∨ second.2 highest = true := by
  have atFirst := each_time arrived waiting items highest waits kept first i read
  have atSecond := each_time arrived waiting items highest waits kept second j readThen
  rcases atSecond.2 with isThere | ⟨begin_, isWaiting⟩
  · exact .inr isThere
  · rw [atFirst.1 (by omega), isWaiting]; exact waits

/-- Counterexample: where the first word is emptied before the second one has its priorities, a reader between the two misses them. -/
theorem emptied_first_it_is_missed :
    let steps : List ((Nat → Bool) × (Nat → Bool)) := [((· == 5), fun _ => false), ((fun _ => false), fun _ => false), ((fun _ => false), (· == 5))]
    ∃ step ∈ steps, step.1 5 = false ∧ step.2 5 = false :=
  ⟨((fun _ => false), fun _ => false), by simp, rfl, rfl⟩

end FerroLean.Src.FerroUIPlatformCore.WaitingWords
