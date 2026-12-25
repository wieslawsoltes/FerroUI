/-!
  # FerroLean.Src.FerroUIBase.StyleTables

  Control themes that stay data (`styling/style_table.rs`, `styling/engine/table.rs`).

  The selector of a nested style is a list of steps: questions about one element, and combinators that go to another one. The
  engine walks the steps from their end: the questions after the last combinator, from the left to the right, then where the
  combinator leads to, with the steps before it. The selector that is built of the steps has each step with the one before it
  and asks the last one first. Both say the same.

  A nested style gets an object when somebody needs it, and has that one from then on.
-/

namespace FerroLean.Src.FerroUIBase.StyleTables

/-- A step of a selector: a question about an element, or a combinator. -/
inductive Step where
  | ask (question : Nat)
  | go (combinator : Nat)

/-- A selector: its last step, and the selector before it. -/
inductive Chain where
  | start
  | ask (before : Chain) (question : Nat)
  | go (before : Chain) (combinator : Nat)

def Chain.then (chain : Chain) : Step → Chain
  | .ask q => .ask chain q
  | .go c => .go chain c

/-- `theme_styles::build_selector`. -/
def build (steps : List Step) : Chain := steps.foldl Chain.then .start

/-- `Selector::match_`: what the last step says, then what is before it, at the element the combinator leads to. -/
def Chain.holds (asks : Nat → Nat → Bool) (goes : Nat → Nat → Option Nat) : Chain → Nat → Bool
  | .start, _ => true
  | .ask before q, e => asks q e && before.holds asks goes e
  | .go before c, e =>
    match goes c e with
    | some other => before.holds asks goes other
    | none => false

/-- `engine::table::evaluate`, over the steps from the last to the first. `compound` are the questions after the last
combinator, from the left to the right. -/
def walk (asks : Nat → Nat → Bool) (goes : Nat → Nat → Option Nat) : List Step → List Nat → Nat → Bool
  | [], compound, e => compound.all (fun q => asks q e)
  | .ask q :: rest, compound, e => walk asks goes rest (q :: compound) e
  | .go c :: rest, compound, e =>
    compound.all (fun q => asks q e) &&
      match goes c e with
      | some other => walk asks goes rest [] other
      | none => false

theorem walk_with_a_compound (asks : Nat → Nat → Bool) (goes : Nat → Nat → Option Nat) (steps : List Step) :
    ∀ compound e, walk asks goes steps compound e =
      (compound.all (fun q => asks q e) && (build steps.reverse).holds asks goes e) := by
  induction steps with
  | nil => intro compound e; simp [walk, build, Chain.holds]
  | cons step rest ih =>
    intro compound e
    have last : build (step :: rest).reverse = (build rest.reverse).then step := by
      simp [build, List.foldl_append]
    rw [last]
    cases step with
    | ask q =>
      simp only [walk, Chain.then, Chain.holds, ih, List.all_cons]
      cases asks q e <;> cases compound.all (fun q => asks q e) <;> simp
    | go c =>
      simp only [walk, Chain.then, Chain.holds]
      cases goes c e with
      | none => rfl
      | some other => simp [ih]

/-- The steps say of every element what the selector says that is built of them. -/
theorem steps_say_what_their_selector_says (asks : Nat → Nat → Bool) (goes : Nat → Nat → Option Nat) (steps : List Step)
    (e : Nat) : walk asks goes steps.reverse [] e = (build steps).holds asks goes e := by
  rw [walk_with_a_compound]
  simp

/-- `TableStyle::object`: the object of a nested style by its number, made where there is none (`fresh`), and the objects
there are then. -/
def object (made : List (Nat × Nat)) (fresh row : Nat) : Nat × List (Nat × Nat) :=
  match made.lookup row with
  | some known => (known, made)
  | none => (fresh, (row, fresh) :: made)

/-- Whoever asks for a nested style again gets the object that was made first. -/
theorem a_nested_style_has_one_object (made : List (Nat × Nat)) (fresh later row : Nat) :
    (object (object made fresh row).2 later row).1 = (object made fresh row).1 := by
  cases known : made.lookup row with
  | some one => simp [object, known]
  | none => simp [object, known]

end FerroLean.Src.FerroUIBase.StyleTables
