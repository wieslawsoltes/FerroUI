/-!
  # FerroLean.Src.FerroUIBase.ElementPropertyBindings

  A one-way binding to a property of an element its name scope knows already (`src/FerroUI.Base/data/core/element_property_binding_expression.rs`)
  has one source and one handler there. The store of the target starts and stops the expression, and an application may ask it to update the
  target at any time.

  For every history: an expression that runs has one handler at the source, and the target has the value the source has now; one that does not
  run has none. A source that is gone takes its handlers along, and is not in the model.
-/

namespace FerroLean.Src.FerroUIBase.ElementPropertyBindings

structure State where
  /-- The value of the source. -/
  value : Nat := 0
  /-- The handlers of the expression at the source, by their tokens. -/
  handlers : List Nat := []
  next : Nat := 1
  /-- The token the expression has. -/
  token : Option Nat := none
  runs : Bool := false
  /-- What the target has of it. -/
  target : Option Nat := none

/-- `publish_value`: one that does not run says nothing. -/
def publish (s : State) : State := if s.runs = true then { s with target := some s.value } else s

/-- `start_core`. -/
def listen (s : State) : State := publish { s with handlers := s.handlers ++ [s.next], token := some s.next, next := s.next + 1 }

/-- `stop_listening`. -/
def leave (s : State) : State := match s.token with
  | some token => { s with handlers := s.handlers.filter (· ≠ token), token := none }
  | none => s

inductive Step where
  | start
  | stop
  | update
  | change (value : Nat)

def step (s : State) : Step → State
  | .start => if s.runs = true then s else listen { s with runs := true }
  | .stop => if s.runs = true then { leave s with runs := false, target := none } else s
  | .update => if s.runs = true then listen (leave s) else s
  | .change value => s.handlers.foldl (fun s _ => publish s) { s with value := value }

/-- What holds of an expression between two steps. -/
def Sound (s : State) : Prop :=
  (s.runs = true ∧ s.target = some s.value ∧ ∃ token, s.token = some token ∧ s.handlers = [token]) ∨
    (s.runs = false ∧ s.target = none ∧ s.token = none ∧ s.handlers = [])

theorem a_step_is_sound (s : State) (ok : Sound s) (one : Step) : Sound (step s one) := by
  obtain ⟨value, handlers, next, token, runs, target⟩ := s
  simp only [Sound] at ok
  rcases ok with ⟨r, t, has, k, h⟩ | ⟨r, t, k, h⟩ <;> subst r t k h <;> cases one <;> simp [Sound, step, listen, leave, publish]

theorem every_history_is_sound (steps : List Step) : ∀ s, Sound s → Sound (steps.foldl step s) := by
  induction steps with
  | nil => intro s ok; exact ok
  | cons one rest ih => intro s ok; exact ih _ (a_step_is_sound s ok one)

theorem what_is_sound_has_one (s : State) (ok : Sound s) :
    s.handlers.length = (if s.runs = true then 1 else 0) ∧ s.target = (if s.runs = true then some s.value else none) := by
  rcases ok with ⟨r, t, _, _, h⟩ | ⟨r, t, _, h⟩
  · exact ⟨by simp [h, r], by simp [t, r]⟩
  · exact ⟨by simp [h, r], by simp [t, r]⟩

/-- Whatever happened before: an expression that runs has one handler, and its target the value of the source; one that does not has neither. -/
theorem one_handler_while_it_runs (steps : List Step) :
    let s := steps.foldl step {}
    s.handlers.length = (if s.runs = true then 1 else 0) ∧ s.target = (if s.runs = true then some s.value else none) :=
  what_is_sound_has_one _ (every_history_is_sound steps {} (Or.inr ⟨rfl, rfl, rfl, rfl⟩))

/-- Counterexample: where an expression that does not run listens again because the target is to be updated, the next start gives it a second
handler, and the one that has no token any more stays at the source. -/
theorem updated_while_it_rests_it_has_two :
    let update := fun s => listen (leave s)
    let s := step (update (step (step {} .start) .stop)) .start
    s.handlers.length = 2 ∧ (step s .stop).handlers.length = 1 := by
  decide

end FerroLean.Src.FerroUIBase.ElementPropertyBindings
