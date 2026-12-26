/-!
  # FerroLean.Src.FerroUIPlatformCore.MadeAhead

  A value one thread makes while the one that needs it does something else (`src/FerroUI.Base/utilities/made_ahead.rs`). The
  place has one of four states, and goes through them in one direction: free, promised, made, over. Each step is under one lock,
  so what several threads do is a list of steps in some order, and the laws are about every list.

  A promise can not be copied: `keep` and `broken` are the two ends of the one there is, and change nothing without it.
-/

namespace FerroLean.Src.FerroUIPlatformCore.MadeAhead

variable {α : Type}

inductive Place (α : Type) where
  | free
  | promised
  | made (value : α)
  | over

inductive Answer (α : Type) where
  | gives (value : α)
  /-- Who asks makes the value itself. -/
  | nothing
  /-- Until the place has changed. -/
  | waits

def promise : Place α → Place α
  | .free => .promised
  | other => other

/-- The end of a promise: with the value, or without it. -/
def settle (to : Place α) : Place α → Place α
  | .promised => to
  | other => other

/-- What `take_if` answers. -/
def answer (meant : α → Bool) : Place α → Answer α
  | .free => .nothing
  | .promised => .waits
  | .made value => match meant value with
    | true => .gives value
    | false => .nothing
  | .over => .nothing

/-- What `take_if` leaves. -/
def after (meant : α → Bool) : Place α → Place α
  | .free => .over
  | .promised => .promised
  | .made value => match meant value with
    | true => .over
    | false => .made value
  | .over => .over

inductive Step (α : Type) where
  | promise
  | keep (value : α)
  | broken
  | ask (meant : α → Bool)

structure World (α : Type) where
  place : Place α := .free
  /-- How often a value was given. -/
  given : Nat := 0

def count : Answer α → Nat
  | .gives _ => 1
  | .nothing => 0
  | .waits => 0

def step (w : World α) : Step α → World α
  | .promise => ⟨promise w.place, w.given⟩
  | .keep value => ⟨settle (.made value) w.place, w.given⟩
  | .broken => ⟨settle .over w.place, w.given⟩
  | .ask meant => ⟨after meant w.place, w.given + count (answer meant w.place)⟩

/-- How often the place may give a value still. -/
def left : Place α → Nat
  | .free => 1
  | .promised => 1
  | .made _ => 1
  | .over => 0

theorem asked (meant : α → Bool) (value : α) :
    (meant value = true ∧ after meant (.made value) = .over ∧ answer meant (.made value) = .gives value) ∨
    (meant value = false ∧ after meant (.made value) = .made value ∧ answer meant (.made value) = .nothing) := by
  cases m : meant value
  · exact .inr ⟨rfl, by simp only [after, m], by simp only [answer, m]⟩
  · exact .inl ⟨rfl, by simp only [after, m], by simp only [answer, m]⟩

theorem step_gives_no_second_one (w : World α) (s : Step α) (h : w.given + left w.place ≤ 1) :
    (step w s).given + left (step w s).place ≤ 1 := by
  obtain ⟨place, given⟩ := w
  cases s with
  | promise => cases place <;> exact h
  | keep value => cases place <;> exact h
  | broken => cases place with
    | promised => exact Nat.le_trans (Nat.le_succ given) h
    | free => exact h
    | made _ => exact h
    | over => exact h
  | ask meant => cases place with
    | free => exact Nat.le_trans (Nat.le_succ given) h
    | promised => exact h
    | over => exact h
    | made value =>
      have one : given + 1 ≤ 1 := h
      show given + count (answer meant (.made value)) + left (after meant (.made value)) ≤ 1
      rcases asked meant value with ⟨_, place, given⟩ | ⟨_, place, given⟩
      · rw [place, given]; exact one
      · rw [place, given]; exact one

/-- Whatever the threads do, and in whatever order, the value is given once at most. -/
theorem given_once (steps : List (Step α)) : (steps.foldl step {}).given ≤ 1 := by
  suffices all : ∀ w : World α, w.given + left w.place ≤ 1 → (steps.foldl step w).given + left (steps.foldl step w).place ≤ 1 from
    Nat.le_trans (Nat.le_add_right _ _) (all {} (Nat.le_refl 1))
  induction steps with
  | nil => exact fun _ h => h
  | cons s rest ih => exact fun w h => ih _ (step_gives_no_second_one w s h)

/-- Who waits waits for a value a thread has promised, and for nothing else. -/
theorem nobody_waits_for_what_was_not_promised (meant : α → Bool) (place : Place α) (h : answer meant place = .waits) : place = .promised := by
  cases place with
  | free => cases h
  | promised => rfl
  | over => cases h
  | made value =>
    rcases asked meant value with ⟨_, _, given⟩ | ⟨_, _, given⟩
    · rw [given] at h; cases h
    · rw [given] at h; cases h

/-- With the end of the promise, kept or broken, all who wait go on: none of them asks a place that is promised still. -/
theorem the_end_of_a_promise_ends_every_wait (meant : α → Bool) (place : Place α) (value : α) :
    answer meant (settle (.made value) place) ≠ .waits ∧ answer meant (settle .over place) ≠ .waits := by
  constructor
  · intro h
    have still := nobody_waits_for_what_was_not_promised meant _ h
    cases place <;> cases still
  · intro h
    have still := nobody_waits_for_what_was_not_promised meant _ h
    cases place <;> cases still

/-- A value is given to one it is meant for. -/
theorem given_to_whom_it_is_meant_for (meant : α → Bool) (place : Place α) (value : α) (h : answer meant place = .gives value) :
    meant value = true := by
  cases place with
  | free => cases h
  | promised => cases h
  | over => cases h
  | made there =>
    rcases asked meant there with ⟨is, _, given⟩ | ⟨_, _, given⟩
    · rw [given] at h; cases h; exact is
    · rw [given] at h; cases h

/-- One that is not meant for who asks stays for who it is meant for. -/
theorem another_one_stays (meant : α → Bool) (value : α) (h : meant value = false) :
    after meant (.made value) = .made value ∧ answer meant (.made value) = .nothing := by
  rcases asked meant value with ⟨is, _⟩ | ⟨_, same⟩
  · rw [h] at is; cases is
  · exact same

/-- Who asks before anybody promised makes the value, and nobody makes it ahead after that. -/
theorem who_asks_first_makes_it (meant : α → Bool) : promise (after meant (.free : Place α)) = .over := rfl

end FerroLean.Src.FerroUIPlatformCore.MadeAhead
