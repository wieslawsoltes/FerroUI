/-!
  # FerroLean.Src.FerroUIBase.ClockRows

  What runs on a clock is a row of its one table, in the order the rows came (`animation/clock_rows.rs`). A row has a number while it runs, another one each
  time it begins, and a tick walks over the numbers that were there when it began. Code that a row calls may end any row, begin new ones, or have one that
  runs begin again (`animation/transition_row.rs`).
-/

namespace FerroLean.Src.FerroUIBase.ClockRows

/-! ## A tick -/

/-- The numbers of the rows that run, in the order they came, and the number the next one gets. -/
structure Table where
  rows : List Nat
  next : Nat

/-- What code does with the table while it is told of a tick. A row that begins again comes and leaves its number before. -/
inductive Act where
  | leave (number : Nat)
  | come

def does (t : Table) : Act → Table
  | .leave number => { rows := t.rows.filter (fun other => decide (other ≠ number)), next := t.next }
  | .come => { rows := t.rows ++ [t.next], next := t.next + 1 }

/-- The walk over the numbers that were there when the tick began: a row has the tick where it still has the number (`RowPlace::elapsed`), and what it calls
does `acts` of it. The answer is the numbers that had the tick. -/
def walk (acts : Nat → List Act) : List Nat → Table → List Nat
  | [], _ => []
  | number :: rest, t =>
    if number ∈ t.rows then number :: walk acts rest ((acts number).foldl does t) else walk acts rest t

/-- `ClockRows::tick`. -/
def tick (acts : Nat → List Act) (t : Table) : List Nat := walk acts t.rows t

theorem a_walk_leaves_out_and_adds_nothing (acts : Nat → List Act) (numbers : List Nat) : ∀ t, (walk acts numbers t).Sublist numbers := by
  induction numbers with
  | nil => intro t; simp [walk]
  | cons number rest ih =>
    intro t
    simp only [walk]
    split
    · exact List.cons_sublist_cons.mpr (ih _)
    · exact List.Sublist.cons _ (ih t)

/-- No row has a tick twice, whatever code does in it, and they have it in the order they came. -/
theorem each_has_the_tick_once_in_the_order_they_came (acts : Nat → List Act) (t : Table) (different : t.rows.Nodup) :
    (tick acts t).Sublist t.rows ∧ (tick acts t).Nodup :=
  ⟨a_walk_leaves_out_and_adds_nothing acts t.rows t, (a_walk_leaves_out_and_adds_nothing acts t.rows t).nodup different⟩

theorem it_stays_where_nobody_ends_it (number : Nat) (acts : List Act) :
    ∀ t : Table, Act.leave number ∉ acts → number ∈ t.rows → number ∈ (acts.foldl does t).rows := by
  induction acts with
  | nil => intro t _ there; exact there
  | cons act rest ih =>
    intro t kept there
    have here : Act.leave number ≠ act := fun same => kept (List.mem_cons.mpr (Or.inl same))
    have later : Act.leave number ∉ rest := fun member => kept (List.mem_cons_of_mem _ member)
    simp only [List.foldl_cons]
    refine ih _ later ?_
    cases act with
    | leave other =>
      have different : number ≠ other := fun same => here (by rw [same])
      simp [does, there, different]
    | come => simp [does, there]

/-- A row that was there when the tick began has it, unless another one ends it first. -/
theorem one_that_no_other_ends_has_the_tick (acts : Nat → List Act) (number : Nat) (kept : ∀ other, other ≠ number → Act.leave number ∉ acts other)
    (numbers : List Nat) : ∀ t : Table, number ∈ numbers → number ∈ t.rows → number ∈ walk acts numbers t := by
  induction numbers with
  | nil => intro t known _; simp at known
  | cons first rest ih =>
    intro t known there
    by_cases same : number = first
    · rw [← same]
      simp [walk, there]
    · have later : number ∈ rest := (List.mem_cons.mp known).resolve_left same
      simp only [walk]
      split
      · exact List.mem_cons_of_mem _ (ih _ later (it_stays_where_nobody_ends_it number _ t (kept first (Ne.symm same)) there))
      · exact ih t later there

theorem it_stays_away (number : Nat) (acts : List Act) :
    ∀ t : Table, number ∉ t.rows → number < t.next → number ∉ (acts.foldl does t).rows ∧ number < (acts.foldl does t).next := by
  induction acts with
  | nil => intro t gone old; exact ⟨gone, old⟩
  | cons act rest ih =>
    intro t gone old
    simp only [List.foldl_cons]
    cases act with
    | leave other =>
      refine ih _ ?_ old
      simp [does, gone]
    | come =>
      refine ih _ ?_ (Nat.lt_succ_of_lt old)
      have different : number ≠ t.next := Nat.ne_of_lt old
      simp [does, gone, different]

/-- One that left has no tick any more, also not where it left in this tick and before its turn: no other row gets its number. -/
theorem one_that_left_has_no_tick (acts : Nat → List Act) (number : Nat) (numbers : List Nat) :
    ∀ t : Table, number ∉ t.rows → number < t.next → number ∉ walk acts numbers t := by
  induction numbers with
  | nil => intro t _ _; simp [walk]
  | cons first rest ih =>
    intro t gone old
    simp only [walk]
    split
    · rename_i there
      have after := it_stays_away number (acts first) t gone old
      have different : number ≠ first := fun same => gone (by rw [same]; exact there)
      intro member
      rcases List.mem_cons.mp member with same | later
      · exact different same
      · exact ih _ after.1 after.2 later
    · exact ih t gone old

theorem numbers_are_below_the_next (t : Table) (known : ∀ number ∈ t.rows, number < t.next) (act : Act) :
    ∀ number ∈ (does t act).rows, number < (does t act).next := by
  intro number there
  cases act with
  | leave other =>
    simp [does] at there
    exact known number there.1
  | come =>
    simp [does] at there
    show number < t.next + 1
    rcases there with old | new
    · exact Nat.lt_succ_of_lt (known number old)
    · omega

/-- One that begins in a tick, or begins again, is new: it has a number from `next` on, and its first tick is another one. -/
theorem one_that_begins_again_is_new (acts : Nat → List Act) (t : Table) (known : ∀ number ∈ t.rows, number < t.next) (number : Nat)
    (new : t.next ≤ number) : number ∉ tick acts t := by
  intro has
  have old := known number ((a_walk_leaves_out_and_adds_nothing acts t.rows t).subset has)
  omega

/-- The time of a row at a tick, from the time of its first one on. `again`: the clock had this time before, and says it for the new ones. -/
def elapsed (first : Option Int) (time : Int) (again : Bool) : Option Int :=
  match first with
  | none => some 0
  | some start => if again then none else some (time - start)

theorem a_new_one_starts_at_zero (time : Int) (again : Bool) : elapsed none time again = some 0 := rfl

theorem a_time_said_again_is_not_for_the_others (start time : Int) : elapsed (some start) time true = none := rfl

/-! ## Rows that rest -/

/-- `ClockRows::count_rest`: the clock is asked for no ticks where some rows rest, and as many as there are. -/
def isAtRest (rests : List Bool) : Bool := decide (0 < rests.count true) && decide (rests.count true = rests.length)

/-- The clock rests exactly when there are rows and all of them rest. -/
theorem the_clock_rests_when_all_rows_do (rests : List Bool) : isAtRest rests = true ↔ rests ≠ [] ∧ ∀ row ∈ rests, row = true := by
  unfold isAtRest
  rw [Bool.and_eq_true, decide_eq_true_eq, decide_eq_true_eq]
  constructor
  · intro both
    refine ⟨fun empty => ?_, fun row member => (List.count_eq_length.mp both.2 row member).symm⟩
    have some_rest := both.1
    rw [empty] at some_rest
    simp at some_rest
  · intro both
    have all : rests.count true = rests.length := List.count_eq_length.mpr fun row member => (both.2 row member).symm
    exact ⟨by rw [all]; exact List.length_pos_iff.mpr both.1, all⟩

/-- The table counts the rows that rest, and does not look at them: one that rests or goes on changes the count by itself. -/
theorem the_count_follows_one_row (before after : List Bool) (was will : Bool) :
    (before ++ will :: after).count true + was.toNat = (before ++ was :: after).count true + will.toNat := by
  cases was <;> cases will <;> simp [List.count_append] <;> omega

theorem the_count_follows_one_that_leaves (before after : List Bool) (was : Bool) :
    (before ++ after).count true + was.toNat = (before ++ was :: after).count true := by
  cases was <;> simp [List.count_append] <;> omega

end FerroLean.Src.FerroUIBase.ClockRows
