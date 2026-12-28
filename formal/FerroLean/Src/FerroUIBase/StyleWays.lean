/-!
  # FerroLean.Src.FerroUIBase.StyleWays

  The ways between the states of a set of rules (`StyleState::turn`, `StyleState::remember_turn`). Where the classes of the
  element and of its templated parent and what its activators say decide which rules are on, an element for which one of them
  changed notes the state it went to, by the classes the rules ask for and by what the activators say (`By`). The next element
  in the same state goes there without a look at the rules. The classes are one mask here: those of the element, those of the
  parent, and those that have no bit in the code, which are bits by their place among the ones the rules ask for.

  Whatever was noted and forgotten before, a way that is known leads to the state the classes and the activators lead to.
-/

namespace FerroLean.Src.FerroUIBase.StyleWays

/-- A set of rules: the classes it asks for, as a mask, and the state for those of them an element has and for what its
activators say, a bit for each. -/
structure Rules where
  asked : Nat
  next : Nat → Nat → Nat

/-- The state of an element with the classes `own`, of itself and of its templated parent, whose activators say `said`
(`engine::state`). -/
def Rules.state (r : Rules) (own said : Nat) : Nat := r.next (own &&& r.asked) said

/-- A way from a state: the classes the rules ask for, what the activators say, and where they lead. -/
structure Way where
  start : Nat
  classes : Nat
  said : Nat
  goal : Nat

/-- What an element in the state `start` notes whose classes became `own` and whose activators say `said`. -/
def noted (r : Rules) (start own said : Nat) : Way := ⟨start, own &&& r.asked, said, r.state own said⟩

inductive Known (r : Rules) : List Way → Prop where
  | nothing : Known r []
  | more {ways : List Way} (start own said : Nat) : Known r ways → Known r (noted r start own said :: ways)
  /-- A state that knows too many ways forgets all of them. -/
  | fewer {ways : List Way} (start : Nat) : Known r ways → Known r (ways.filter fun way => decide (way.start ≠ start))

theorem every_way_is_right (r : Rules) (ways : List Way) (known : Known r ways) : ∀ way, way ∈ ways → way.goal = r.next way.classes way.said := by
  induction known with
  | nothing => intro way h; cases h
  | more start own said _ ih =>
    intro way h
    cases List.mem_cons.mp h with
    | inl same => subst same; rfl
    | inr h => exact ih way h
  | fewer start _ ih =>
    intro way h
    exact ih way (List.mem_filter.mp h).1

/-- A way that is known for the classes of an element and what its activators say leads to the state it gets by a look at the
rules. -/
theorem a_known_way_leads_where_the_classes_do (r : Rules) (ways : List Way) (known : Known r ways) (own said : Nat) (way : Way)
    (is_there : way ∈ ways) (same : way.classes = own &&& r.asked) (says : way.said = said) : way.goal = r.state own said := by
  rw [every_way_is_right r ways known way is_there, same, says]
  rfl

end FerroLean.Src.FerroUIBase.StyleWays
