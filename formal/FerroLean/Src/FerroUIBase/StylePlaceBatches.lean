import FerroLean.Src.FerroUIBase.StylePositions

/-!
  # FerroLean.Src.FerroUIBase.StylePlaceBatches

  Several items that come and go as one change. Places are those before the change: `added` has the place before which each
  new item comes in (one entry for each item), `gone` the places of those that leave. A child that stays has moved by the
  items that came before it, less those that went. It is told once, and only if its bit is another one at the end.
-/

namespace FerroLean.Src.FerroUIBase.StylePlaceBatches
open FerroLean.Src.FerroUIBase.StyleCompiled FerroLean.Src.FerroUIBase.StylePositions

structure Batch where
  added : List Nat := []
  gone : List Nat := []

def before (l : List Nat) (j : Nat) : Nat := (l.filter (· < j)).length
def upTo (l : List Nat) (j : Nat) : Nat := (l.filter (· ≤ j)).length

/-- Where the child that was at `j` is now, and how many there are. -/
def Batch.place (b : Batch) (j : Nat) : Nat := j + upTo b.added j - before b.gone j
def Batch.count (b : Batch) (n : Nat) : Nat := n + b.added.length - b.gone.length
def Batch.turns (b : Batch) (p : Place) (n j : Nat) : Bool := p.holds j n != p.holds (b.place j) (b.count n)

/-- Children with nothing that comes or goes between them move together: the panel looks once at each run of them. -/
theorem a_run_moves_together (b : Batch) (i j : Nat) (h : i ≤ j) (added : ∀ x, x ∈ b.added → ¬ (i < x ∧ x ≤ j))
    (gone : ∀ x, x ∈ b.gone → ¬ (i ≤ x ∧ x < j)) : upTo b.added j = upTo b.added i ∧ before b.gone j = before b.gone i := by
  constructor
  · unfold upTo
    congr 1
    refine List.filter_congr (fun x hx => ?_)
    have := added x hx
    simp only [decide_eq_decide]; omega
  · unfold before
    congr 1
    refine List.filter_congr (fun x hx => ?_)
    have := gone x hx
    simp only [decide_eq_decide]; omega

/-- A child that moved by a whole number of steps is not told: as many come as go before it, or a step more. -/
theorem a_whole_number_of_steps_is_not_told (b : Batch) (step offset n j more : Nat) (pos : 0 < step) (begun : offset ≤ j + 1)
    (moved : b.place j = j + more * step) : b.turns ⟨step, offset, false⟩ n j = false := by
  unfold Batch.turns
  rw [every_so_many step offset j n pos begun, moved, every_so_many step offset (j + more * step) (b.count n) pos (by omega)]
  have : j + more * step + 1 - offset = (j + 1 - offset) + more * step := by omega
  simp [this, Nat.add_mul_mod_self_right]

/-- Items that are replaced by as many others turn nobody, for any rule: what a list that scrolls does with its rows. -/
theorem who_stays_at_its_place_is_not_told (b : Batch) (p : Place) (n j : Nat) (here : b.place j = j) (many : b.count n = n) : b.turns p n j = false := by
  simp [Batch.turns, here, many]

/-- Counted from the end, only who has a change behind it can turn. -/
theorem nothing_behind_turns_nobody_from_the_end (b : Batch) (p : Place) (n j : Nat) (last : p.fromEnd = true) (here : j < n)
    (added : ∀ x, x ∈ b.added → x ≤ j) (gone : ∀ x, x ∈ b.gone → x < j) (few : b.gone.length ≤ j + b.added.length) : b.turns p n j = false := by
  have a : upTo b.added j = b.added.length := by
    unfold upTo; rw [List.filter_eq_self.mpr (fun x hx => by simpa using added x hx)]
  have g : before b.gone j = b.gone.length := by
    unfold before; rw [List.filter_eq_self.mpr (fun x hx => by simpa using gone x hx)]
  have same : ((b.count n : Nat) : Int) - ((b.place j : Nat) : Int) = (n : Int) - (j : Int) := by
    simp only [Batch.count, Batch.place, a, g]; omega
  simp only [Batch.turns, Place.holds, StyleSelectors.nthHolds, last, ite_true, same, bne_self_eq_false]

/-- Items that come in are the same as one batch and one after the other, the last place first. -/
theorem a_batch_is_its_items (added : List Nat) (sorted : added.Pairwise (· ≤ ·)) (j : Nat) :
    (Batch.place { added }) j = added.foldr (fun at_ place => moved at_ 1 place) j := by
  have all : j + upTo added j = added.foldr (fun at_ place => moved at_ 1 place) j := by
    induction added with
    | nil => rfl
    | cons x rest ih =>
      obtain ⟨first, more⟩ := List.pairwise_cons.mp sorted
      rw [List.foldr_cons, ← ih more]
      by_cases c : x ≤ j
      · have more_ : upTo (x :: rest) j = upTo rest j + 1 := by simp [upTo, c]
        rw [more_, moved, ite_eq_left (Nat.le_trans c (Nat.le_add_right ..))]; omega
      · have none_ : ∀ l : List Nat, (∀ y, y ∈ l → x ≤ y) → upTo l j = 0 := by
          intro l h
          simp only [upTo, List.length_eq_zero_iff, List.filter_eq_nil_iff, decide_eq_true_eq]
          intro y hy; have := h y hy; omega
        rw [none_ rest first, none_ (x :: rest) (fun y hy => by rcases List.mem_cons.mp hy with rfl | h; exact Nat.le_refl _; exact first y h), moved, ite_eq_right (by omega)]
  simp only [Batch.place, before, List.filter_nil, List.length_nil, Nat.sub_zero]; exact all

/-- A child that goes back to the bit it had is not told: two rows that come in one after the other turn each row behind them
    twice, and as one change not at all. -/
theorem two_rows_at_once_turn_nobody (at_ n j : Nat) (behind : at_ ≤ j) :
    turns ⟨2, 1, false⟩ at_ 1 n j = true ∧ (Batch.turns { added := [at_, at_] }) ⟨2, 1, false⟩ n j = false := by
  refine ⟨an_item_turns_every_row_of_two_colours 1 at_ n j (by omega) behind, ?_⟩
  exact a_whole_number_of_steps_is_not_told { added := [at_, at_] } 2 1 n j 1 (by omega) (by omega)
    (by simp [Batch.place, upTo, before, behind])

end FerroLean.Src.FerroUIBase.StylePlaceBatches
