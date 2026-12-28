/-!
  # FerroLean.Src.FerroUIBase.StyleBatches

  Several changes of an element that go with one call (a batch), against the same changes one after the other. The state
  of an element is a function of what it has at the end, so the values are the same. What is told is less: values in
  between are not, and what is told is the last that the single steps tell.
-/

namespace FerroLean.Src.FerroUIBase.StyleBatches

variable {State Change : Type} (change : State → Change → State) (value : State → Nat → Int)

/-- What a step tells of a property. -/
def edge (before after : State) (p : Nat) : Option Int := if value before p = value after p then none else some (value after p)

/-- The last that single steps tell of a property, `known` if none of them does. -/
def lastTold (p : Nat) (known : Option Int) : State → List Change → Option Int
  | _, [] => known
  | s, c :: rest => lastTold p ((edge value s (change s c) p).or known) (change s c) rest

/-- What single steps tell last is the value at the end, and what they never tell did not change. -/
theorem single_steps_end_with_the_value (p : Nat) (changes : List Change) (s : State) (known : Option Int) (first : Int)
    (right : match known with | some v => v = value s p | none => first = value s p) :
    match lastTold change value p known s changes with
    | some v => v = value (changes.foldl change s) p
    | none => first = value (changes.foldl change s) p := by
  induction changes generalizing s known with
  | nil => exact right
  | cons c rest ih =>
    refine ih (change s c) _ ?_
    unfold edge
    by_cases same : value s p = value (change s c) p
    · simp only [same, ite_true, Option.none_or]
      rw [← same]; exact right
    · simp [same]

/-- Whatever a batch tells is what the single steps tell last. -/
theorem a_batch_tells_the_end (p : Nat) (changes : List Change) (s : State) (v : Int)
    (told : edge value s (changes.foldl change s) p = some v) : lastTold change value p none s changes = some v := by
  have h := single_steps_end_with_the_value change value p changes s none (value s p) rfl
  unfold edge at told
  split at told
  · cases told
  · rename_i other
    cases last : lastTold change value p none s changes with
    | none => rw [last] at h; exact absurd h other
    | some w => rw [last] at h; simp only [Option.some.injEq] at told; rw [← told]; exact congrArg some h

/-- Batches for different elements may be cut anywhere: an element sees its own changes only. -/
theorem elements_do_not_see_each_other (changes : List (Nat × Change)) (all : Nat → State) (e : Nat) :
    (changes.foldl (fun (all : Nat → State) c => fun x => if x = c.1 then change (all x) c.2 else all x) all) e =
      ((changes.filter (·.1 = e)).map (·.2)).foldl change (all e) := by
  induction changes generalizing all with
  | nil => rfl
  | cons c rest ih =>
    rw [List.foldl_cons, ih]
    by_cases mine : c.1 = e
    · simp [mine]
    · simp [mine, Ne.symm mine]

end FerroLean.Src.FerroUIBase.StyleBatches
