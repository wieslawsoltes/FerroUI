/-!
  # FerroLean.Bindings.Avalonia.ChangeNotes

  What .NET wrote without a call and FerroUI has not looked at yet: the effects in the record of the object (`Dirty`), and
  the list of the records with any (`FerroChanges.cs`, `native/src/changes.rs`). FerroUI takes one record after the
  other; what that calls may write more, which are steps between two of them.

  1. A record with effects is in the list, after every step. So an empty list owes nothing to anybody.
  2. What is given for a record is all that was noted for it since the last time, and is given once.
  3. Three things lose a change: a record that is marked before the list has room for it, when making room fails; an
     object that is released with a note; and a layout that ends without a look at the list.
-/

namespace FerroLean.Bindings.Avalonia.ChangeNotes

/-- Measure, arrange, render. -/
abbrev Effects := BitVec 3

structure Notes where
  /-- The records with something to take, the next one first. -/
  list : List Nat
  dirty : Nat → Effects
  /-- All that was noted for a record and not given yet (not in the code: what the other two have to amount to). -/
  owed : Nat → Effects

def start : Notes := ⟨[], fun _ => 0, fun _ => 0⟩

def put (f : Nat → Effects) (r : Nat) (e : Effects) : Nat → Effects := fun x => if x = r then e else f x

inductive Step where
  /-- `Note`: the record comes into the list with its first effect. -/
  | note (r : Nat) (e : Effects)
  /-- One round of the loop of `take`. -/
  | takeOne
  /-- The object is released; its record is for another one. -/
  | release (r : Nat)

def takeFirst (s : Notes) : List Nat → Notes
  | [] => s
  | r :: rest => ⟨rest, put s.dirty r 0, put s.owed r 0⟩

def step (s : Notes) : Step → Notes
  | .note r e =>
    let owed := put s.owed r (s.owed r ||| e)
    if s.dirty r ||| e = s.dirty r then { s with owed }
    else { list := if s.dirty r = 0 then r :: s.list else s.list, dirty := put s.dirty r (s.dirty r ||| e), owed }
  | .takeOne => takeFirst s s.list
  | .release r => { s with dirty := put s.dirty r 0, owed := put s.owed r 0 }

/-- What `takeOne` gives FerroUI: the record and its effects. -/
def given (s : Notes) : Option (Nat × Effects) := s.list.head?.map (fun r => (r, s.dirty r))

structure Kept (s : Notes) : Prop where
  listed : ∀ r, s.dirty r ≠ 0 → r ∈ s.list
  whole : ∀ r, s.dirty r = s.owed r

theorem start_is_kept : Kept start := ⟨fun _ h => absurd rfl h, fun _ => rfl⟩

theorem step_is_kept (s : Notes) (h : Kept s) (a : Step) : Kept (step s a) := by
  cases a with
  | note r e =>
    unfold step
    simp only
    split
    · rename_i same
      refine ⟨h.listed, fun x => ?_⟩
      by_cases c : x = r
      · subst c; simp only [put, ite_true]; rw [← h.whole, same]
      · simp [put, c, h.whole]
    · refine ⟨fun x hx => ?_, fun x => ?_⟩
      · by_cases c : x = r
        · subst c
          by_cases z : s.dirty x = 0
          · simp [z]
          · rw [ite_eq_right z]; exact h.listed x z
        · have := h.listed x (by simpa [put, c] using hx)
          simp only
          split
          · exact List.mem_cons_of_mem _ this
          · exact this
      · by_cases c : x = r
        · subst c; simp [put, h.whole]
        · simp [put, c, h.whole]
  | takeOne =>
    show Kept (takeFirst s s.list)
    cases eq : s.list with
    | nil => exact h
    | cons r rest =>
      refine ⟨fun x hx => ?_, fun x => ?_⟩
      · by_cases c : x = r
        · simp [takeFirst, put, c] at hx
        · have := h.listed x (by simpa [takeFirst, put, c] using hx)
          rw [eq] at this
          simpa [takeFirst, c] using this
      · by_cases c : x = r <;> simp [takeFirst, put, c, h.whole]
  | release r =>
    refine ⟨fun x hx => ?_, fun x => ?_⟩
    · by_cases c : x = r
      · simp [step, put, c] at hx
      · exact h.listed x (by simpa [step, put, c] using hx)
    · by_cases c : x = r <;> simp [step, put, c, h.whole]

def run (steps : List Step) : Notes := steps.foldl step start

theorem every_record_with_effects_is_listed (steps : List Step) : Kept (run steps) := by
  suffices ∀ s, Kept s → Kept (steps.foldl step s) from this start start_is_kept
  induction steps with
  | nil => exact fun _ h => h
  | cons a rest ih => exact fun s h => ih _ (step_is_kept s h a)

/-- The question of `TakeIfPending`, whether the list is empty, is the whole question: nobody is owed anything then. -/
theorem an_empty_list_owes_nothing (steps : List Step) (empty : (run steps).list = []) (r : Nat) :
    (run steps).owed r = 0 := by
  have h := every_record_with_effects_is_listed steps
  rw [← h.whole]
  by_cases c : (run steps).dirty r = 0
  · exact c
  · have := h.listed r c
    rw [empty] at this
    simp at this

/-- What is given is all that was noted, whatever was written in between, and the next round gives none of it again. -/
theorem a_round_gives_all_and_once (steps : List Step) (r : Nat) (e : Effects) (g : given (run steps) = some (r, e)) :
    e = (run steps).owed r ∧ (step (run steps) .takeOne).dirty r = 0 := by
  have h := every_record_with_effects_is_listed steps
  unfold given at g
  cases eq : (run steps).list with
  | nil => simp [eq] at g
  | cons a rest =>
    rw [eq] at g
    simp only [List.head?_cons, Option.map_some, Option.some.injEq, Prod.mk.injEq] at g
    obtain ⟨same, value⟩ := g
    subst same
    exact ⟨by rw [← value]; exact h.whole a, by simp [step, takeFirst, eq, put]⟩

/-- Each round takes one record away, so a take without writes in between ends after as many rounds as there are records. -/
theorem a_round_takes_one_away (s : Notes) (some_ : s.list ≠ []) :
    (step s .takeOne).list.length + 1 = s.list.length := by
  cases eq : s.list with
  | nil => exact absurd eq some_
  | cons a rest => simp [step, takeFirst, eq]

/-- `Note` when the list is full and making room fails: `TakeAll` throws, after `failed` rounds. Marked first, as the code
    is, the record has effects and is in no list. -/
def failedNote (s : Notes) (failed : Nat) (markFirst : Bool) (r : Nat) (e : Effects) : Notes :=
  let s := if markFirst then { s with dirty := put s.dirty r e, owed := put s.owed r e } else s
  (List.replicate failed Step.takeOne).foldl step s

/-- The next note finds a record with effects and does not list it: what the object changes is not seen until it is
    released. -/
theorem marking_before_there_is_room_loses_the_object :
    let s := step (failedNote (run [.note 1 1]) 1 true 2 1) (.note 2 4)
    (s.owed 2 ≠ 0, s.list) = (True, []) := by simp [failedNote, run, start, step, takeFirst, put]

theorem making_room_first_keeps_it (steps : List Step) (failed r : Nat) (e : Effects) :
    Kept (failedNote (run steps) failed false r e) := by
  have h := every_record_with_effects_is_listed (steps ++ List.replicate failed .takeOne)
  simpa [failedNote, run, List.foldl_append] using h

/-- An object that is released with a note loses it, though it may be shown by FerroUI still: `DrainPendingReleases` takes
    the list before it releases anything. -/
theorem a_release_comes_after_a_take :
    (given (run [.note 1 2, .release 1]), given (run [.note 1 2, .takeOne, .release 1]), given (run [.note 1 2]))
      = (some (1, 0), none, some (1, 2)) := by decide

/-- A call of .NET in a layout pass: what it writes, and whether FerroUI takes the list when it returns. -/
structure Callback where
  writes : List (Nat × Effects)
  takes : Bool

def takeAll (s : Notes) : Notes := (List.replicate s.list.length Step.takeOne).foldl step s

def called (s : Notes) (c : Callback) : Notes :=
  let s := c.writes.foldl (fun s w => step s (.note w.1 w.2)) s
  if c.takes then takeAll s else s

theorem take_all_empties (s : Notes) : (takeAll s).list = [] := by
  suffices ∀ n s, s.list.length = n → ((List.replicate n Step.takeOne).foldl step s).list = [] from this _ s rfl
  intro n
  induction n with
  | zero => exact fun s h => List.length_eq_zero_iff.mp h
  | succ n ih =>
    intro s h
    refine ih _ ?_
    have := a_round_takes_one_away s (by intro c; simp [c] at h)
    omega

/-- A pass whose last call was not one that takes (a size that changed, a viewport) ends with a note: the layout is called
    done, and the frame is drawn without it. -/
theorem a_pass_without_a_last_look_ends_too_early :
    (([⟨[(1, 1)], true⟩, ⟨[(2, 1)], false⟩] : List Callback).foldl called start).list = [2] := by decide

/-- With a look at the list before the question whether anything is left, nothing is. -/
theorem a_last_look_misses_nothing (calls : List Callback) : (takeAll (calls.foldl called start)).list = [] :=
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

end FerroLean.Bindings.Avalonia.ChangeNotes
