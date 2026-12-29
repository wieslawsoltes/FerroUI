/-!
  # FerroLean.Src.FerroUIBase.StyleKept

  An activator that asks what a property is keeps its last answer (`PropertyEqualsActivator`, `ValueStore::open_rules`). A change of the property puts the
  value there first and then tells those who listen, one after the other. Whoever is told before the activator may change the property again, or have the
  element look at its rules. So the answer is that of the value whenever no change of the property is being told, and may be the one of before while one is.
-/

namespace FerroLean.Src.FerroUIBase.StyleKept

/-- What the property is, and the last answer of the activator. -/
structure Property where
  value : Nat
  answer : Bool

/-- From one moment at which nothing is told to another one. A change to `value` has a `first` part, in which others hear of it and change the property in
turn, then the activator hears, and asks what the property is by then, and then there is the `rest`: those who hear after it, and all that comes later. -/
inductive Told (test : Nat → Bool) : Property → Property → Prop where
  | nothing (p : Property) : Told test p p
  | change (p : Property) (value : Nat) {heard last : Property} (first : Told test ⟨value, p.answer⟩ heard)
      (rest : Told test ⟨heard.value, test heard.value⟩ last) : Told test p last

/-- An activator that hears of every change has the answer of the value while no change is told: it needs not ask again. -/
theorem the_kept_answer_is_that_of_the_value {test : Nat → Bool} {p last : Property} (told : Told test p last) (right : p.answer = test p.value) :
    last.answer = test last.value := by
  induction told with
  | nothing => exact right
  | change _ _ _ _ _ of_the_rest => exact of_the_rest rfl

/-- Counterexample: before the activator hears of a change its answer is not that of the value, so it is asked while one is told. -/
theorem it_is_not_while_a_change_is_told :
    ∃ (test : Nat → Bool) (p : Property) (value : Nat), p.answer = test p.value ∧ (⟨value, p.answer⟩ : Property).answer ≠ test value :=
  ⟨fun value => value == 1, ⟨0, false⟩, 1, rfl, by decide⟩

end FerroLean.Src.FerroUIBase.StyleKept
