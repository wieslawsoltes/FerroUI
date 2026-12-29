/-!
  # FerroLean.Bindings.DotNet.ChangeNotes

  What .NET wrote without a call and FerroUI has not looked at yet: the effects in the record of the object (`Dirty`), and
  the list of the records with any (`shared::changes`, `native/src/changes.rs`). FerroUI takes one record after the
  other; what that calls may write or release more, which are steps between two of them.

  What is owed belongs to the object, not to the record: the record goes to another object, and FerroUI may show the first
  one on. `owed` is not in the code. Writing adds to it, and only giving takes from it, no more than is given: no other
  step may touch it, so what a step loses stays there to be seen.

  Whatever is owed to an object is in its record or among what released objects left, after every step, and an object is
  given only what was written for it, also when it has the record of another one. `ChangeTakes` says what follows for a
  take and for a layout.
-/

namespace FerroLean.Bindings.DotNet.ChangeNotes

/-- Measure, arrange, render, by number. -/
abbrev Effects := List Nat

structure Notes where
  /-- The records with something to take, the next one first. -/
  list : List Nat := []
  dirty : Nat → Effects := fun _ => []
  /-- The object each record is of. -/
  holder : Nat → Option Nat := fun _ => none
  /-- Objects whose record went with effects that were not given, the last one first (`Changes.left`). -/
  left : List (Nat × Effects) := []
  /-- What was written for an object and not given yet. -/
  owed : Nat → Effects := fun _ => []
  /-- All that was ever written for it. -/
  written : Nat → Effects := fun _ => []

def put {α : Type} (f : Nat → α) (r : Nat) (e : α) : Nat → α := fun x => if x = r then e else f x

/-- An object gets effects: these are paid, and nothing else. -/
def pay (s : Notes) (o : Nat) (e : Effects) : Notes := { s with owed := put s.owed o ((s.owed o).filter (fun k => !e.contains k)) }

inductive Step where
  | attach (o r : Nat)
  /-- `Note`: the record comes into the list with its first effect, behind those that are in it. -/
  | note (r k : Nat)
  /-- One of those that were left. -/
  | takeLeft
  /-- One round of the loop over the list. -/
  | takeOne
  /-- `take_record`: the record is for another object from now on. -/
  | release (r : Nat)

/-- `leaves`: a record that goes leaves its effects to the object (`changes::leave`). -/
def step (leaves : Bool) (s : Notes) : Step → Notes
  | .attach o r => if s.holder r = none then { s with holder := put s.holder r (some o) } else s
  | .note r k => match s.holder r with
    | none => s
    | some o =>
      let s := { s with owed := put s.owed o (k :: s.owed o), written := put s.written o (k :: s.written o) }
      if k ∈ s.dirty r then s else { s with list := if s.dirty r = [] then s.list ++ [r] else s.list, dirty := put s.dirty r (k :: s.dirty r) }
  | .takeLeft => match s.left with
    | [] => s
    | (o, e) :: rest => pay { s with left := rest } o e
  | .takeOne => match s.list with
    | [] => s
    | r :: rest =>
      let after := { s with list := rest, dirty := put s.dirty r [] }
      match s.holder r with
      | none => after
      | some o => pay after o (s.dirty r)
  | .release r => match s.holder r with
    | none => s
    | some o => { s with holder := put s.holder r none, dirty := put s.dirty r []
                         left := if leaves ∧ s.dirty r ≠ [] then (o, s.dirty r) :: s.left else s.left }

def run (leaves : Bool) (steps : List Step) : Notes := steps.foldl (step leaves) {}

/-- Where an effect for an object waits. -/
def Waits (s : Notes) (o k : Nat) : Prop := (∃ r, s.holder r = some o ∧ k ∈ s.dirty r) ∨ ∃ e, (o, e) ∈ s.left ∧ k ∈ e

structure Kept (s : Notes) : Prop where
  listed : ∀ r, s.dirty r ≠ [] → r ∈ s.list
  free : ∀ r, s.holder r = none → s.dirty r = []
  waits : ∀ o k, k ∈ s.owed o → Waits s o k
  own : ∀ o k, Waits s o k → k ∈ s.written o

theorem start_is_kept : Kept {} := ⟨fun _ h => absurd rfl h, fun _ _ => rfl, fun _ _ h => by simp at h, fun _ _ h => by
  rcases h with ⟨_, h, _⟩ | ⟨_, h, _⟩
  · cases h
  · simp at h⟩

theorem not_paid (s : Notes) (o x k : Nat) (e : Effects) : k ∈ (pay s o e).owed x ↔ k ∈ s.owed x ∧ (x = o → k ∉ e) := by
  unfold pay put
  by_cases c : x = o
  · subst c; simp
  · simp [c]

theorem step_is_kept (s : Notes) (h : Kept s) (a : Step) : Kept (step true s a) := by
  cases a with
  | attach o r =>
    simp only [step]; split
    · rename_i free
      have clean := h.free r free
      refine ⟨h.listed, fun q hq => h.free q ?_, fun x k hk => ?_, fun x k hk => h.own x k ?_⟩
      · by_cases c : q = r
        · subst c; simp [put] at hq
        · simpa [put, c] using hq
      · rcases h.waits x k hk with ⟨q, hq, hd⟩ | l
        · have c : q ≠ r := by rintro rfl; rw [free] at hq; cases hq
          exact .inl ⟨q, by simpa [put, c] using hq, hd⟩
        · exact .inr l
      · rcases hk with ⟨q, hq, hd⟩ | l
        · have c : q ≠ r := by rintro rfl; simp only at hd; rw [clean] at hd; cases hd
          exact .inl ⟨q, by simpa [put, c] using hq, hd⟩
        · exact .inr l
    · exact h
  | note r k =>
    simp only [step]
    cases held : s.holder r with
    | none => exact h
    | some o =>
      simp only
      have more : ∀ x j, j ∈ s.written x → j ∈ put s.written o (k :: s.written o) x := by
        intro x j hj; by_cases c : x = o
        · subst c; simp [put, hj]
        · simpa [put, c] using hj
      split
      · rename_i here
        refine ⟨h.listed, h.free, fun x j hj => ?_, fun x j hj => more x j (h.own x j hj)⟩
        by_cases c : x = o
        · subst c
          simp only [put, ite_true, List.mem_cons] at hj
          rcases hj with rfl | hj
          · exact .inl ⟨r, held, here⟩
          · exact h.waits x j hj
        · exact h.waits x j (by simpa [put, c] using hj)
      · have grows : ∀ q j, j ∈ s.dirty q → j ∈ put s.dirty r (k :: s.dirty r) q := by
          intro q j hj; by_cases c : q = r
          · subst c; simp [put, hj]
          · simpa [put, c] using hj
        refine ⟨fun q hq => ?_, fun q hq => ?_, fun x j hj => ?_, fun x j hj => ?_⟩
        · by_cases c : q = r
          · subst c
            by_cases z : s.dirty q = []
            · simp [z]
            · simp only [z, ite_false]; exact h.listed q z
          · have := h.listed q (by simpa [put, c] using hq)
            simp only; split
            · exact List.mem_append_left _ this
            · exact this
        · have c : q ≠ r := by rintro rfl; simp only at hq; rw [held] at hq; cases hq
          simpa [put, c] using h.free q hq
        · have old : j ∈ s.owed x → Waits { s with dirty := put s.dirty r (k :: s.dirty r) } x j := by
            intro hj
            rcases h.waits x j hj with ⟨q, hq, hd⟩ | l
            · exact .inl ⟨q, hq, grows q j hd⟩
            · exact .inr l
          by_cases c : x = o
          · subst c
            simp only [put, ite_true, List.mem_cons] at hj
            rcases hj with rfl | hj
            · exact .inl ⟨r, held, by simp [put]⟩
            · exact old hj
          · exact old (by simpa [put, c] using hj)
        · rcases hj with ⟨q, hq, hd⟩ | l
          · by_cases c : q = r
            · subst c
              simp only at hq; rw [held] at hq; cases hq
              simp only [put, ite_true, List.mem_cons] at hd
              rcases hd with rfl | hd
              · simp [put]
              · exact more _ j (h.own _ j (.inl ⟨q, held, hd⟩))
            · exact more x j (h.own x j (.inl ⟨q, hq, by simpa [put, c] using hd⟩))
          · exact more x j (h.own x j (.inr l))
  | takeLeft =>
    simp only [step]
    cases eq : s.left with
    | nil => exact h
    | cons first rest =>
      obtain ⟨o, e⟩ := first
      refine ⟨h.listed, h.free, fun x k hk => ?_, fun x k hk => h.own x k ?_⟩
      · obtain ⟨hk, other⟩ := (not_paid _ o x k e).mp hk
        rcases h.waits x k hk with w | ⟨e', he, hke⟩
        · exact .inl w
        · rw [eq] at he
          rcases List.mem_cons.mp he with same | he
          · cases same; exact absurd hke (other rfl)
          · exact .inr ⟨e', he, hke⟩
      · rcases hk with w | ⟨e', he, hke⟩
        · exact .inl w
        · exact .inr ⟨e', by rw [eq]; exact List.mem_cons_of_mem _ he, hke⟩
  | takeOne =>
    simp only [step]
    cases eq : s.list with
    | nil => exact h
    | cons r rest =>
      have shrinks : ∀ q j, j ∈ put s.dirty r [] q → q ≠ r ∧ j ∈ s.dirty q := by
        intro q j hj; by_cases c : q = r
        · subst c; simp [put] at hj
        · exact ⟨c, by simpa [put, c] using hj⟩
      have listed : ∀ q, put s.dirty r [] q ≠ [] → q ∈ rest := by
        intro q hq
        have c : q ≠ r := by rintro rfl; simp [put] at hq
        have := h.listed q (by simpa [put, c] using hq)
        rw [eq] at this
        exact (List.mem_cons.mp this).resolve_left c
      have clean : ∀ q, s.holder q = none → put s.dirty r [] q = [] := by
        intro q hq; by_cases c : q = r
        · simp [put, c]
        · simpa [put, c] using h.free q hq
      have own : ∀ x j, Waits { s with list := rest, dirty := put s.dirty r [] } x j → j ∈ s.written x := by
        intro x j hj
        rcases hj with ⟨q, hq, hd⟩ | l
        · exact h.own x j (.inl ⟨q, hq, (shrinks q j hd).2⟩)
        · exact h.own x j (.inr l)
      cases held : s.holder r with
      | none =>
        simp only [held]
        refine ⟨listed, clean, fun x j hj => ?_, own⟩
        rcases h.waits x j hj with ⟨q, hq, hd⟩ | l
        · have c : q ≠ r := by rintro rfl; rw [held] at hq; cases hq
          exact .inl ⟨q, hq, by simpa [put, c] using hd⟩
        · exact .inr l
      | some o =>
        simp only [held]
        refine ⟨listed, clean, fun x j hj => ?_, own⟩
        obtain ⟨hj, other⟩ := (not_paid _ o x j (s.dirty r)).mp hj
        rcases h.waits x j hj with ⟨q, hq, hd⟩ | l
        · by_cases c : q = r
          · subst c; rw [held] at hq; cases hq; exact absurd hd (other rfl)
          · exact .inl ⟨q, hq, by simpa [pay, put, c] using hd⟩
        · exact .inr l
  | release r =>
    simp only [step]
    cases held : s.holder r with
    | none => exact h
    | some o =>
      refine ⟨fun q hq => ?_, fun q hq => ?_, fun x j hj => ?_, fun x j hj => h.own x j ?_⟩
      · have c : q ≠ r := by rintro rfl; simp [put] at hq
        exact h.listed q (by simpa [put, c] using hq)
      · by_cases c : q = r
        · simp [put, c]
        · simpa [put, c] using h.free q (by simpa [put, c] using hq)
      · rcases h.waits x j hj with ⟨q, hq, hd⟩ | ⟨e, he, hke⟩
        · by_cases c : q = r
          · subst c; rw [held] at hq; cases hq
            have some_ : s.dirty q ≠ [] := by intro z; rw [z] at hd; cases hd
            exact .inr ⟨s.dirty q, by simp [some_], hd⟩
          · exact .inl ⟨q, by simpa [put, c] using hq, by simpa [put, c] using hd⟩
        · refine .inr ⟨e, ?_, hke⟩
          simp only; split
          · exact List.mem_cons_of_mem _ he
          · exact he
      · rcases hj with ⟨q, hq, hd⟩ | ⟨e, he, hke⟩
        · have c : q ≠ r := by rintro rfl; simp [put] at hq
          exact .inl ⟨q, by simpa [put, c] using hq, by simpa [put, c] using hd⟩
        · simp only at he; split at he
          · rcases List.mem_cons.mp he with he | he
            · simp only [Prod.mk.injEq] at he
              obtain ⟨rfl, rfl⟩ := he
              exact .inl ⟨r, held, hke⟩
            · exact .inr ⟨e, he, hke⟩
          · exact .inr ⟨e, he, hke⟩

theorem every_record_with_effects_is_listed (steps : List Step) : Kept (run true steps) := by
  suffices ∀ s, Kept s → Kept (steps.foldl (step true) s) from this {} start_is_kept
  induction steps with
  | nil => exact fun _ h => h
  | cons a rest ih => exact fun s h => ih _ (step_is_kept s h a)

/-- What is written later is given later: a write changes nothing before the end of the list, so what waits is given in the order in which it was written first.
    The layout measures in that order what is not valid any more, as the original does. -/
theorem what_was_written_first_is_given_first (s : Notes) (r k : Nat) : s.list <+: (step true s (.note r k)).list := by
  simp only [step]
  cases s.holder r with
  | none => exact List.prefix_rfl
  | some o =>
    simp only
    split
    · exact List.prefix_rfl
    · split
      · exact List.prefix_append _ _
      · exact List.prefix_rfl

end FerroLean.Bindings.DotNet.ChangeNotes
