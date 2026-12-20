import FerroLean.Bindings.Avalonia.ChangeNotes

/-!
  # FerroLean.Bindings.Avalonia.ChangeTakes

  What follows from `ChangeNotes` for a take as a whole, for what is released before and while it runs, and for a layout,
  which has to look at the notes before it begins and before it ends.

  Four things lose a change: a record whose effects go with it; a take that looks at what was left only at its beginning;
  a record that is marked before the list has room for it, when making room fails; a layout that ends without a look.
-/

namespace FerroLean.Bindings.Avalonia.ChangeTakes
open FerroLean.Bindings.Avalonia.ChangeNotes

/-! ## What is owed is given -/

/-- With the list and what was left both empty, nobody is owed anything: that is the whole question. -/
theorem empty_lists_owe_nothing (steps : List Step) (list : (run true steps).list = []) (left : (run true steps).left = []) (o : Nat) :
    (run true steps).owed o = [] := by
  have h := every_record_with_effects_is_listed steps
  rw [List.eq_nil_iff_forall_not_mem]
  intro k hk
  rcases h.waits o k hk with ⟨r, _, hd⟩ | ⟨e, he, _⟩
  · have := h.listed r (by intro z; rw [z] at hd; cases hd)
    rw [list] at this; cases this
  · rw [left] at he; cases he

/-- What the next round of the loop gives: the object and its effects. -/
def givesOne (s : Notes) : Option (Nat × Effects) := s.list.head?.bind (fun r => (s.holder r).map (fun o => (o, s.dirty r)))

/-- Whatever an object is given was written for it: none of it is of another object that had the record before. -/
theorem nobody_gets_what_is_anothers (steps : List Step) (o : Nat) (e : Effects)
    (given : givesOne (run true steps) = some (o, e) ∨ (run true steps).left.head? = some (o, e)) : ∀ k, k ∈ e → k ∈ (run true steps).written o := by
  have h := every_record_with_effects_is_listed steps
  intro k hk
  rcases given with g | g
  · unfold givesOne at g
    obtain ⟨r, _, g⟩ := Option.bind_eq_some_iff.mp g
    obtain ⟨x, held, same⟩ := Option.map_eq_some_iff.mp g
    cases same
    exact h.own _ k (.inl ⟨r, held, hk⟩)
  · exact h.own _ k (.inr ⟨e, List.mem_of_mem_head? g, hk⟩)

/-- A take that nothing comes into: first what was left, then the list. -/
def takeAll (s : Notes) : Notes :=
  (List.replicate s.list.length Step.takeOne).foldl (step true) ((List.replicate s.left.length Step.takeLeft).foldl (step true) s)

theorem left_is_emptied (n : Nat) (s : Notes) (h : s.left.length = n) :
    ((List.replicate n Step.takeLeft).foldl (step true) s).left = [] ∧ ((List.replicate n Step.takeLeft).foldl (step true) s).list = s.list := by
  induction n generalizing s with
  | zero => exact ⟨List.length_eq_zero_iff.mp h, rfl⟩
  | succ n ih =>
    cases eq : s.left with
    | nil => rw [eq] at h; cases h
    | cons x rest =>
      have here : step true s .takeLeft = pay { s with left := rest } x.1 x.2 := by simp only [step, eq]
      rw [List.replicate_succ, List.foldl_cons, here]
      exact ih _ (by rw [eq] at h; simpa [pay] using h)

theorem a_round_takes_one_away (s : Notes) : (step true s .takeOne).list = s.list.tail ∧ (step true s .takeOne).left = s.left := by
  simp only [step]
  cases eq : s.list with
  | nil => exact ⟨eq, rfl⟩
  | cons r rest => cases held : s.holder r <;> simp [held, pay]

theorem list_is_emptied (n : Nat) (s : Notes) (h : s.list.length = n) :
    ((List.replicate n Step.takeOne).foldl (step true) s).list = [] ∧ ((List.replicate n Step.takeOne).foldl (step true) s).left = s.left := by
  induction n generalizing s with
  | zero => exact ⟨List.length_eq_zero_iff.mp h, rfl⟩
  | succ n ih =>
    have one := a_round_takes_one_away s
    rw [List.replicate_succ, List.foldl_cons]
    have := ih (step true s .takeOne) (by rw [one.1, List.length_tail]; omega)
    exact ⟨this.1, this.2.trans one.2⟩

theorem take_all_empties (s : Notes) : (takeAll s).list = [] ∧ (takeAll s).left = [] := by
  have one := left_is_emptied s.left.length s rfl
  have two := list_is_emptied s.list.length _ (by rw [one.2])
  exact ⟨two.1, two.2.trans one.1⟩

/-- Everything that is owed is given at the next take, whatever releases and new objects came between. -/
theorem the_next_take_gives_everything (steps : List Step) (o : Nat) : (takeAll (run true steps)).owed o = [] := by
  have all : takeAll (run true steps) = run true (steps ++ List.replicate (run true steps).left.length Step.takeLeft ++ List.replicate (run true steps).list.length Step.takeOne) := by
    simp [takeAll, run, List.foldl_append]
  have empty := take_all_empties (run true steps)
  rw [all] at empty ⊢
  exact empty_lists_owe_nothing _ empty.1 empty.2 o

/-! ## What loses a change -/

/-- A record whose effects go with it: the object is owed a layout for ever. -/
theorem a_record_that_leaves_nothing_loses_the_change :
    let s := fun leaves => [Step.attach 1 7, .note 7 0, .release 7, .attach 2 7, .takeLeft, .takeOne].foldl (step leaves) {}
    ((s false).owed 1, (s true).owed 1, (s true).written 2) = ([0], [], []) := by decide

/-- A take that looks at what was left once, and then goes through the list, in whose rounds objects may be released. One that
    goes then leaves its effects behind the place that was looked at: the list is empty, and it is still owed. .NET asks only
    whether the list is empty (`TakeIfPending`), so it does not see that either. -/
theorem a_take_that_looks_once_at_what_was_left_misses_some :
    let s := run true [.attach 1 7, .attach 2 8, .note 8 0, .note 7 0, .takeLeft, .takeOne, .release 8, .takeOne]
    (s.list, s.left, s.owed 2) = ([], [(2, [0])], [0]) := by decide

/-- A take that ends only when both are empty gives that too, as `empty_lists_owe_nothing` says of every one. -/
theorem a_take_that_looks_again_gives_it : let s := takeAll (run true [.attach 1 7, .attach 2 8, .note 8 0, .note 7 0, .takeLeft, .takeOne, .release 8, .takeOne])
    (s.left, s.owed 2) = ([], []) := by decide

/-- `Note` when the list is full and making room fails after some rounds: marked first, the record has effects and is in no
    list, and the next note does not list it. Room first, and it is as if it was never noted. -/
theorem marking_before_there_is_room_loses_the_object :
    let full := run true [.attach 1 1, .attach 2 2, .note 1 0]
    let marked := step true (step true { full with dirty := put full.dirty 2 [1], owed := put full.owed 2 [1] } .takeOne) (.note 2 1)
    (marked.list, marked.owed 2 = []) = ([], False) := by simp [run, step, put, pay]

theorem making_room_first_keeps_it (steps : List Step) (rounds : Nat) : Kept ((List.replicate rounds Step.takeOne).foldl (step true) (run true steps)) := by
  have h := every_record_with_effects_is_listed (steps ++ List.replicate rounds .takeOne)
  simpa [run, List.foldl_append] using h

/-! ## Layout -/

/-- A call of .NET in a layout pass: what it does, and whether FerroUI takes the notes when it returns. -/
structure Callback where
  does : List Step
  takes : Bool

def called (s : Notes) (c : Callback) : Notes := let s := c.does.foldl (step true) s; if c.takes then takeAll s else s

/-- A pass whose last call was not one that takes (a size that changed, a viewport) ends with a note: the layout is called
    done, and the frame is drawn without it. -/
theorem a_pass_without_a_last_look_ends_too_early :
    (([⟨[.attach 1 1, .note 1 0], true⟩, ⟨[.attach 2 2, .note 2 0], false⟩] : List Callback).foldl called {}).list = [2] := by decide

/-- With a look before the question whether anything is left, nothing is. -/
theorem a_last_look_misses_nothing (calls : List Callback) : (takeAll (calls.foldl called {})).list = [] ∧ (takeAll (calls.foldl called {})).left = [] :=
  take_all_empties _

/-- A round of `inner_layout_pass`: what waits to be measured and arranged before it, what its handlers wrote, and whether
    the pass asks both lists before it ends. While a pass runs nobody asks for another one. -/
structure Waiting where
  measure : Nat
  arrange : Nat
  deriving DecidableEq, Repr

/-- The rounds of a pass, one for each entry of what handlers wrote: what waits when it ends. -/
def pass (asksBoth : Bool) : Waiting → List Waiting → Waiting
  | before, [] => before
  | _, wrote :: rest =>
    if wrote.measure = 0 ∧ (asksBoth = false ∨ wrote.arrange = 0) then wrote else pass asksBoth wrote rest

/-- A handler that writes a value with an effect on the arrangement alone leaves it to nobody: the pass ends, and no other
    one is asked for. -/
theorem a_pass_that_asks_for_measure_alone_forgets_an_arrange :
    pass false ⟨1, 0⟩ [⟨0, 1⟩, ⟨0, 0⟩] = ⟨0, 1⟩ ∧ pass true ⟨1, 0⟩ [⟨0, 1⟩, ⟨0, 0⟩] = ⟨0, 0⟩ := by decide

/-- A pass that asks both lists ends with nothing, once its handlers write no more. -/
theorem a_pass_that_asks_both_ends_with_nothing (wrote : List Waiting) (before : Waiting) :
    pass true before (wrote ++ [⟨0, 0⟩]) = ⟨0, 0⟩ := by
  induction wrote generalizing before with
  | nil => simp [pass]
  | cons one rest ih =>
    simp only [List.cons_append, pass]
    split
    · rename_i ends
      obtain ⟨m, a⟩ := one
      simp only [Bool.true_eq_false, false_or] at ends
      simp [ends]
    · exact ih one

end FerroLean.Bindings.Avalonia.ChangeTakes
