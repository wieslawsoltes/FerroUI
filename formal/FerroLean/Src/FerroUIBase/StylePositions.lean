import FerroLean.Src.FerroUIBase.StyleCompiled

/-!
  # FerroLean.Src.FerroUIBase.StylePositions

  A design before its code: the place of an element among its siblings (`:nth-child`, `:nth-last-child`) as bits of its
  shared state, one for each place its rules ask for. The parent knows which ones its children ask for, so a change of the
  children goes to those whose bit turns, which are found by arithmetic, and to nobody else. These laws say who they are.

  An item comes in at `at_` among `n`: the child that was at `j` is at `j` or at `j + 1` now, and all have one more sibling.
-/

namespace FerroLean.Src.FerroUIBase.StylePositions
open FerroLean.Src.FerroUIBase.StyleSelectors FerroLean.Src.FerroUIBase.StyleCompiled

/-- The place after `k` items came in at `at_`. -/
def moved (at_ k j : Nat) : Nat := if at_ ≤ j then j + k else j
/-- The child that was at `j` has another bit now. -/
def turns (p : Place) (at_ k n j : Nat) : Bool := p.holds j n != p.holds (moved at_ k j) (n + k)

/-- Counted from the start, only children behind the new ones can turn. -/
theorem who_is_before_does_not_turn (p : Place) (at_ k n j : Nat) (start : p.fromEnd = false) (before : j < at_) : turns p at_ k n j = false := by
  simp [turns, moved, Nat.not_le.mpr before, Place.holds, nthHolds, start]

/-- Counted from the end, only children before them can. -/
theorem who_is_behind_does_not_turn (p : Place) (at_ k n j : Nat) (last : p.fromEnd = true) (behind : at_ ≤ j) : turns p at_ k n j = false := by
  have same : ((n + k : Nat) : Int) - ((j + k : Nat) : Int) = (n : Int) - (j : Int) := by omega
  simp only [turns, moved, behind, ite_true, Place.holds, nthHolds, last, same, bne_self_eq_false]

/-- One place, as `:first-child` or the third: of all children only the one that was there and the one that is there now
    can turn. -/
theorem a_single_place_turns_two (offset : Int) (at_ n j : Nat) (t : turns ⟨0, offset, false⟩ at_ 1 n j = true) :
    (j : Int) + 1 = offset ∨ (j : Int) + 2 = offset := by
  have single : ∀ d : Int, (d == 0 || (d.sign == Int.sign 0 && d.tmod 0 == 0)) = decide (d = 0) := by
    intro d
    by_cases c : d = 0
    · simp [c]
    · simp [c, Int.sign_eq_zero_iff_zero]
  simp only [turns, moved, Place.holds, nthHolds, Bool.false_eq_true, ite_false, single] at t
  split at t
  · by_cases a : (j : Int) + 1 - offset = 0
    · left; omega
    · by_cases b : ((j + 1 : Nat) : Int) + 1 - offset = 0
      · right; omega
      · rw [decide_eq_false a, decide_eq_false b] at t; simp at t
  · simp at t

/-- The same for the last places: `:last-child` turns one of those that were there. -/
theorem the_last_place_turns_who_had_it (at_ n j : Nat) (here : j < n) (t : turns ⟨0, 1, true⟩ at_ 1 n j = true) : j + 1 = n := by
  have single : ∀ d : Int, (d == 0 || (d.sign == Int.sign 0 && d.tmod 0 == 0)) = decide (d = 0) := by
    intro d
    by_cases c : d = 0
    · simp [c]
    · simp [c, Int.sign_eq_zero_iff_zero]
  simp only [turns, moved, Place.holds, nthHolds, ite_true, single] at t
  split at t
  · have : ((n + 1 : Nat) : Int) - ((j + 1 : Nat) : Int) = (n : Int) - j := by omega
    rw [this] at t; simp at t
  · by_cases a : (n : Int) - j - 1 = 0
    · omega
    · have b : ¬ ((n + 1 : Nat) : Int) - j - 1 = 0 := by omega
      rw [decide_eq_false a, decide_eq_false b] at t; simp at t

/-! ## Every so many -/

/-- From the place a rule begins at, it holds for each `step`-th child. -/
theorem every_so_many (step offset j n : Nat) (pos : 0 < step) (begun : offset ≤ j + 1) :
    (Place.mk step offset false).holds j n = decide ((j + 1 - offset) % step = 0) := by
  have diff : (j : Int) + 1 - (offset : Int) = ((j + 1 - offset : Nat) : Int) := by omega
  simp only [Place.holds, nthHolds, Bool.false_eq_true, ite_false, diff]
  generalize j + 1 - offset = d
  have e : (d : Int).tmod (step : Int) = ((d % step : Nat) : Int) := (Int.ofNat_tmod d step).symm
  rw [e, Bool.eq_iff_iff]
  simp only [Bool.or_eq_true, Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq]
  constructor
  · rintro (h | ⟨_, h⟩)
    · have : d = 0 := by omega
      simp [this]
    · omega
  · intro h
    by_cases z : d = 0
    · left; omega
    · right
      refine ⟨?_, ?_⟩
      · rw [Int.sign_eq_one_of_pos (by omega : (0 : Int) < d), Int.sign_eq_one_of_pos (by omega : (0 : Int) < step)]
      · omega

/-- Rows of two colours: an item turns every row behind it, so no engine can tell fewer. -/
theorem an_item_turns_every_row_of_two_colours (offset at_ n j : Nat) (begun : offset ≤ j + 1) (behind : at_ ≤ j) :
    turns ⟨2, offset, false⟩ at_ 1 n j = true := by
  have a := every_so_many 2 offset j n (by omega) begun
  have b := every_so_many 2 offset (j + 1) (n + 1) (by omega) (by omega)
  simp only [turns, moved, behind, ite_true]
  rw [show (Place.mk 2 (offset : Int) false) = Place.mk ((2 : Nat) : Int) (offset : Int) false from rfl, a, b]
  by_cases e : (j + 1 - offset) % 2 = 0
  · have : ¬ (j + 1 + 1 - offset) % 2 = 0 := by omega
    simp [e, this]
  · have : (j + 1 + 1 - offset) % 2 = 0 := by omega
    simp [e, this]

/-- But as many items as a whole number of steps turn nobody behind them: a batch that comes in at once is told to nobody. -/
theorem a_whole_number_of_steps_turns_nobody (step offset at_ times n j : Nat) (pos : 0 < step) (begun : offset ≤ j + 1) :
    turns ⟨step, offset, false⟩ at_ (times * step) n j = false := by
  unfold turns moved
  split
  · rw [every_so_many step offset j n pos begun, every_so_many step offset (j + times * step) (n + times * step) pos (by omega)]
    have : j + times * step + 1 - offset = (j + 1 - offset) + times * step := by omega
    simp [this, Nat.add_mul_mod_self_right]
  · simp [Place.holds, nthHolds]

/-- Who turns behind `k` new items, `k` no whole number of steps: the children where the rule held, and those where it holds
    now. Both are one child in each `step`, so they are found by counting and not by asking every child. -/
theorem who_turns_is_counted (step offset at_ k n j : Nat) (pos : 0 < step) (begun : offset ≤ j + 1) (behind : at_ ≤ j) (some_ : k % step ≠ 0) :
    turns ⟨step, offset, false⟩ at_ k n j = (decide ((j + 1 - offset) % step = 0) || decide ((j + k + 1 - offset) % step = 0)) := by
  simp only [turns, moved, behind, ite_true]
  rw [every_so_many step offset j n pos begun, every_so_many step offset (j + k) (n + k) pos (by omega)]
  have apart : ¬ ((j + 1 - offset) % step = 0 ∧ (j + k + 1 - offset) % step = 0) := by
    rintro ⟨x, y⟩
    have e : j + k + 1 - offset = (j + 1 - offset) + k := by omega
    rw [e, Nat.add_mod, x, Nat.zero_add, Nat.mod_mod] at y
    exact some_ y
  by_cases x : (j + 1 - offset) % step = 0 <;> by_cases y : (j + k + 1 - offset) % step = 0 <;> simp_all

/-- A rule that counts down, as `-n+3`, holds at the beginning only: nobody behind its offset has to be looked at. -/
theorem counting_down_holds_at_the_beginning (step offset : Int) (j n : Nat) (down : step < 0) (h : (Place.mk step offset false).holds j n = true) :
    (j : Int) + 1 ≤ offset := by
  simp only [Place.holds, nthHolds, Bool.false_eq_true, ite_false, Bool.or_eq_true, Bool.and_eq_true, beq_iff_eq] at h
  rcases h with h | ⟨h, _⟩
  · omega
  · rw [Int.sign_eq_neg_one_of_neg down] at h
    have := Int.neg_of_sign_eq_neg_one h
    omega

/-! ## How many -/

/-- Numbers below `high`, from `low` on, each a step behind the one before. -/
theorem few_fit (step low high : Nat) (l : List Nat) (apart : l.Pairwise (fun a b => a + step ≤ b)) (range : ∀ x, x ∈ l → low ≤ x ∧ x < high) :
    l.length * step < high - low + step ∨ l = [] := by
  induction l generalizing low with
  | nil => exact .inr rfl
  | cons a rest ih =>
    obtain ⟨first, more⟩ := List.pairwise_cons.mp apart
    have r := range a (List.mem_cons_self ..)
    left
    rcases ih (a + step) more (fun x hx => ⟨first x hx, (range x (List.mem_cons_of_mem _ hx)).2⟩) with h | h
    · cases rest with
      | nil => simp only [List.length_cons, List.length_nil]; omega
      | cons b l =>
        have := first b (List.mem_cons_self ..)
        have := (range b (by simp)).2
        simp only [List.length_cons, Nat.add_mul, Nat.one_mul] at h ⊢; omega
    · subst h; simp only [List.length_cons, List.length_nil]; omega

/-- The children from `low` to `high` for which a rule holds. -/
def those (p : Place) (n low high : Nat) : List Nat := (List.range high).filter (fun j => decide (low ≤ j) && p.holds j n)

/-- One child in so many: among `m` children there are fewer than `m / step + 1`. With the bit of a child turning only where
    the rule held or holds now, an item turns at most twice as many, whatever stands between them. -/
theorem one_in_so_many (step offset n low high : Nat) (pos : 0 < step) (begun : offset ≤ low + 1) :
    (those ⟨step, offset, false⟩ n low high).length * step < high - low + step ∨ those ⟨step, offset, false⟩ n low high = [] := by
  refine few_fit step low high _ ?_ (fun x hx => ?_)
  · refine (List.Pairwise.filter _ List.pairwise_lt_range).imp_of_mem (fun {a b} ha hb lt => ?_)
    simp only [those, List.mem_filter, List.mem_range, Bool.and_eq_true, decide_eq_true_eq] at ha hb
    have x := ha.2.2; have y := hb.2.2
    rw [every_so_many step offset a n pos (by omega), decide_eq_true_eq] at x
    rw [every_so_many step offset b n pos (by omega), decide_eq_true_eq] at y
    have : (b - a) % step = 0 := by
      have e : b + 1 - offset = (a + 1 - offset) + (b - a) := by omega
      rw [e, Nat.add_mod, x, Nat.zero_add, Nat.mod_mod] at y; exact y
    have := Nat.le_of_dvd (by omega) (Nat.dvd_of_mod_eq_zero this)
    omega
  · simp only [those, List.mem_filter, List.mem_range, Bool.and_eq_true, decide_eq_true_eq] at hx
    exact ⟨hx.2.1, hx.1⟩

theorem who_turns_held_or_holds (p : Place) (at_ k n j : Nat) (t : turns p at_ k n j = true) : p.holds j n = true ∨ p.holds (moved at_ k j) (n + k) = true := by
  unfold turns at t
  cases a : p.holds j n <;> cases b : p.holds (moved at_ k j) (n + k) <;> simp_all

/-- A child goes from one place to another: who is not between the two has its place and its count. -/
theorem a_move_changes_who_is_between (p : Place) (from_ to n j : Nat) (outside : (j < from_ ∧ j < to) ∨ (from_ < j ∧ to < j)) :
    p.holds (if from_ < j then (if to ≤ j - 1 then j else j - 1) else if to ≤ j then j + 1 else j) n = p.holds j n := by
  rcases outside with ⟨a, b⟩ | ⟨a, b⟩
  · rw [ite_eq_right (by omega), ite_eq_right (by omega)]
  · rw [ite_eq_left a, ite_eq_left (by omega)]

end FerroLean.Src.FerroUIBase.StylePositions
