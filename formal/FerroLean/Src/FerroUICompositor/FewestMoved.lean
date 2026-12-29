/-!
  # FerroLean.Src.FerroUICompositor.FewestMoved

  Which parts of a list that was read again are taken for moved in the order (`find_moved` in
  `src/FerroUI.Compositor/server/child_order.rs`, for the child visuals and for the runs of drawing items): the others are in
  the order they had, and no choice leaves more entries in it.

  The search keeps rows of parts that rise. A row is written here with its parts, from the last to the first; the function has the last one, and
  for each part the one before it, which does not change once it is written.
-/

namespace FerroLean.Src.FerroUICompositor.FewestMoved

/-- A part that was there before: where its entries began, and how many they are. -/
structure Part where
  index : Nat
  start : Nat
  entries : Nat

structure Row where
  last : Nat
  entries : Nat
  parts : List Part

def weight (parts : List Part) : Nat := (parts.map Part.entries).sum

/-- From the last part to the first, where each one began before. -/
def Falls (parts : List Part) : Prop := parts.Pairwise fun later earlier => earlier.start < later.start

/-- One part more. -/
def step (rows : List Row) (p : Part) : List Row :=
  let low := rows.takeWhile (·.last < p.start)
  let entries := p.entries + low.getLast?.elim 0 Row.entries
  low ++ ⟨p.start, entries, p :: low.getLast?.elim [] Row.parts⟩ :: (rows.dropWhile (·.last < p.start)).dropWhile (·.entries ≤ entries)

/-- The parts that stay, from the last to the first: all where all are in order, else the last row. -/
def stay (parts : List Part) : List Part :=
  if parts.Pairwise (·.start < ·.start) then parts.reverse else (parts.foldl step []).getLast?.elim [] Row.parts

def Before (a b : Row) : Prop := a.last ≤ b.last ∧ a.entries ≤ b.entries

theorem none_behind {α : Type} {R : α → α → Prop} {p : α → Bool} (up : ∀ a b, R a b → p a = false → p b = false) (list : List α)
    (sorted : list.Pairwise R) : ∀ x ∈ list.dropWhile p, p x = false := by
  induction list with
  | nil => intro x h; cases h
  | cons a rest ih =>
    obtain ⟨first, sorted⟩ := List.pairwise_cons.mp sorted
    intro x there
    rw [List.dropWhile_cons] at there
    split at there
    · exact ih sorted x there
    · next h =>
      have h : p a = false := by simpa using h
      rcases List.mem_cons.mp there with rfl | there
      · exact h
      · exact up a x (first x there) h

theorem all_before_last (rows : List Row) (sorted : rows.Pairwise Before) (last : Row) (is : rows.getLast? = some last) :
    ∀ row ∈ rows, row.entries ≤ last.entries := by
  obtain ⟨before, rfl⟩ := List.getLast?_eq_some_iff.mp is
  intro row there
  rcases List.mem_append.mp there with there | there
  · exact ((List.pairwise_append.mp sorted).2.2 row there last (List.mem_singleton.mpr rfl)).2
  · rw [List.mem_singleton.mp there]
    exact Nat.le_refl _

/-- What the rows are after the parts `done`, which are from the last to the first. -/
structure Rows (done : List Part) (rows : List Row) : Prop where
  own : ∀ row ∈ rows, (∃ p rest, row.parts = p :: rest ∧ p.start = row.last) ∧ Falls row.parts ∧ row.parts.Sublist done ∧ row.entries = weight row.parts
  sorted : rows.Pairwise Before
  best : ∀ p rest, (p :: rest).Sublist done → Falls (p :: rest) → ∃ row ∈ rows, row.last ≤ p.start ∧ weight (p :: rest) ≤ row.entries

theorem step_is_right (done : List Part) (rows : List Row) (h : Rows done rows) (p : Part) : Rows (p :: done) (step rows p) := by
  have whole := List.takeWhile_append_dropWhile (p := fun row : Row => decide (row.last < p.start)) (l := rows)
  have lower : ∀ row ∈ rows.takeWhile (·.last < p.start), row.last < p.start := fun row there =>
    of_decide_eq_true (List.all_eq_true.mp (List.all_takeWhile (p := fun row : Row => decide (row.last < p.start))) row there)
  have higher : ∀ row ∈ rows.dropWhile (·.last < p.start), p.start ≤ row.last := fun row there =>
    Nat.le_of_not_lt (of_decide_eq_false (none_behind (R := Before)
      (fun a b ab a_not => decide_eq_false (Nat.not_lt.mpr (Nat.le_trans (Nat.le_of_not_lt (of_decide_eq_false a_not)) ab.1))) rows h.sorted row there))
  unfold step
  generalize rows.takeWhile (·.last < p.start) = low at *
  generalize rows.dropWhile (·.last < p.start) = high at *
  subst whole
  obtain ⟨low_sorted, high_sorted, between⟩ := List.pairwise_append.mp h.sorted
  dsimp only
  generalize entries_are : p.entries + low.getLast?.elim 0 Row.entries = entries
  have low_entries : ∀ row ∈ low, p.entries + row.entries ≤ entries := by
    intro row there
    cases is : low.getLast? with
    | none => rw [List.getLast?_eq_none_iff.mp is] at there; cases there
    | some last =>
      have := all_before_last low low_sorted last is row there
      rw [is] at entries_are
      simp only [Option.elim_some] at entries_are
      omega
  have rest_entries : ∀ row ∈ high.dropWhile (·.entries ≤ entries), entries < row.entries := fun row there =>
    Nat.lt_of_not_le (of_decide_eq_false (none_behind (R := Before)
      (fun a b ab a_not => decide_eq_false (Nat.not_le.mpr (Nat.lt_of_lt_of_le (Nat.lt_of_not_le (of_decide_eq_false a_not)) ab.2))) high high_sorted row there))
  have in_high : ∀ row ∈ high.dropWhile (·.entries ≤ entries), row ∈ high := fun row there => (List.dropWhile_sublist _).subset there
  constructor
  · intro row there
    have old : ∀ row ∈ low ++ high, (∃ q rest, row.parts = q :: rest ∧ q.start = row.last) ∧ Falls row.parts ∧ row.parts.Sublist (p :: done) ∧
        row.entries = weight row.parts := fun row there =>
      let ⟨first, falls, part, sum⟩ := h.own row there
      ⟨first, falls, part.cons _, sum⟩
    rcases List.mem_append.mp there with there | there
    · exact old row (List.mem_append.mpr (.inl there))
    · rcases List.mem_cons.mp there with rfl | there
      · refine ⟨⟨p, _, rfl, rfl⟩, ?_⟩
        cases is : low.getLast? with
        | none =>
          rw [is] at entries_are
          exact ⟨List.pairwise_singleton .., List.Sublist.cons_cons _ (List.nil_sublist _), by simpa [weight] using entries_are.symm⟩
        | some last =>
          have last_there : last ∈ low := List.mem_of_getLast? is
          obtain ⟨⟨q, rest, parts, start⟩, falls, part, sum⟩ := h.own last (List.mem_append.mpr (.inl last_there))
          have less := lower last last_there
          rw [is] at entries_are
          simp only [Option.elim_some] at entries_are ⊢
          refine ⟨List.pairwise_cons.mpr ⟨fun other there => ?_, falls⟩, List.Sublist.cons_cons _ part, ?_⟩
          · rw [parts] at there falls
            rcases List.mem_cons.mp there with rfl | there
            · omega
            · have := (List.pairwise_cons.mp falls).1 other there
              omega
          · rw [← entries_are, sum]; simp [weight]
      · exact old row (List.mem_append.mpr (.inr (in_high row there)))
  · refine List.pairwise_append.mpr ⟨low_sorted, List.pairwise_cons.mpr ⟨fun row there => ?_, high_sorted.sublist (List.dropWhile_sublist _)⟩, ?_⟩
    · exact ⟨higher row (in_high row there), Nat.le_of_lt (rest_entries row there)⟩
    · intro a a_there b b_there
      rcases List.mem_cons.mp b_there with rfl | b_there
      · exact ⟨Nat.le_of_lt (lower a a_there), by have := low_entries a a_there; simp only; omega⟩
      · exact between a a_there b (in_high b b_there)
  · intro q rest part falls
    have new : (⟨p.start, entries, p :: low.getLast?.elim [] Row.parts⟩ : Row) ∈
        low ++ ⟨p.start, entries, p :: low.getLast?.elim [] Row.parts⟩ :: high.dropWhile (·.entries ≤ entries) :=
      List.mem_append.mpr (.inr (List.mem_cons_self ..))
    rcases List.sublist_cons_iff.mp part with part | ⟨others, same, part⟩
    · obtain ⟨row, there, begins, more⟩ := h.best q rest part falls
      rcases List.mem_append.mp there with there | there
      · exact ⟨row, List.mem_append.mpr (.inl there), begins, more⟩
      · rw [← List.takeWhile_append_dropWhile (p := fun row : Row => decide (row.entries ≤ entries)) (l := high)] at there
        rcases List.mem_append.mp there with there | there
        · have beaten := of_decide_eq_true (List.all_eq_true.mp List.all_takeWhile row there)
          have := higher row ((List.takeWhile_sublist _).subset there)
          exact ⟨_, new, Nat.le_trans this begins, Nat.le_trans more beaten⟩
        · exact ⟨row, List.mem_append.mpr (.inr (List.mem_cons_of_mem _ there)), begins, more⟩
    · obtain ⟨rfl, rfl⟩ := List.cons.inj same
      refine ⟨_, new, Nat.le_refl _, ?_⟩
      cases rest with
      | nil =>
        show q.entries + 0 ≤ entries
        omega
      | cons r rest =>
        obtain ⟨first, falls⟩ := List.pairwise_cons.mp falls
        obtain ⟨row, there, begins, more⟩ := h.best r rest part falls
        have less := first r (List.mem_cons_self ..)
        rcases List.mem_append.mp there with there | there
        · have := low_entries row there
          show q.entries + weight (r :: rest) ≤ entries
          omega
        · have := higher row there
          omega

theorem rows_are_right (parts : List Part) : ∀ (done : List Part) (rows : List Row), Rows done rows →
    Rows (parts.reverse ++ done) (parts.foldl step rows) := by
  induction parts with
  | nil => exact fun _ _ h => h
  | cons p rest ih =>
    intro done rows h
    rw [List.reverse_cons, List.append_assoc]
    exact ih _ _ (step_is_right done rows h p)

theorem last_row (parts : List Part) : Rows parts.reverse (parts.foldl step []) :=
  List.append_nil parts.reverse ▸ rows_are_right parts [] [] ⟨by simp, List.Pairwise.nil, by simp⟩

/-- The parts that are not taken for moved are parts of the list, in its order, and each begins behind the one before it in the list there was. -/
theorem the_others_are_in_the_order_they_had (parts : List Part) :
    (stay parts).reverse.Sublist parts ∧ (stay parts).reverse.Pairwise (·.start < ·.start) := by
  unfold stay
  split
  · next rises => rw [List.reverse_reverse]; exact ⟨List.Sublist.refl _, rises⟩
  · cases is : (parts.foldl step []).getLast? with
    | none => simp
    | some last =>
      obtain ⟨_, falls, part, _⟩ := (last_row parts).own last (List.mem_of_getLast? is)
      exact ⟨List.reverse_reverse parts ▸ part.reverse, List.pairwise_reverse.mpr falls⟩

theorem weight_of_some {some_ parts : List Part} (part : some_.Sublist parts) : weight some_ ≤ weight parts := by
  induction part with
  | slnil => exact Nat.le_refl _
  | cons a _ ih => exact Nat.le_trans ih (by simp [weight])
  | cons_cons a _ ih => simpa [weight] using ih

/-- No other choice of parts that are in the order they had has more entries: those that are moved are the fewest there can be. -/
theorem no_choice_moves_fewer (parts others : List Part) (part : others.Sublist parts) (rises : others.Pairwise (·.start < ·.start)) :
    weight others ≤ weight (stay parts) := by
  have turned : ∀ list : List Part, weight list.reverse = weight list := fun list => by simp [weight, List.sum_reverse]
  unfold stay
  split
  · rw [turned]
    exact weight_of_some part
  · cases all : others.reverse with
    | nil => rw [← turned, all]; exact Nat.zero_le _
    | cons p rest =>
      have rows := last_row parts
      obtain ⟨row, there, _, more⟩ := rows.best p rest (all ▸ part.reverse) (all ▸ List.pairwise_reverse.mpr rises)
      cases is : (parts.foldl step []).getLast? with
      | none => rw [List.getLast?_eq_none_iff.mp is] at there; cases there
      | some last =>
        have own := (rows.own last (List.mem_of_getLast? is)).2.2.2
        have := all_before_last _ rows.sorted last is row there
        rw [← turned, all, Option.elim_some, ← own]
        omega

end FerroLean.Src.FerroUICompositor.FewestMoved
