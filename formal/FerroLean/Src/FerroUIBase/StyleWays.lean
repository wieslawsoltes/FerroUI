/-!
  # FerroLean.Src.FerroUIBase.StyleWays

  The ways between the states of a set of rules (`StyleState::turn`, `StyleState::remember_turn`). Where the classes of the
  element alone decide which rules are on, an element that got other classes notes the state it went to, by the classes the
  rules ask for. The next element in the same state goes there without a look at the rules.

  Whatever was noted and forgotten before, a way that is known leads to the state the classes lead to.
-/

namespace FerroLean.Src.FerroUIBase.StyleWays

/-- A set of rules: the classes it asks for, as a mask, and the state for those of them an element has. -/
structure Rules where
  asked : Nat
  next : Nat → Nat

/-- The state of an element with the classes `own` (`engine::state`). -/
def Rules.state (r : Rules) (own : Nat) : Nat := r.next (own &&& r.asked)

/-- A way from a state: the classes the rules ask for, and where they lead. -/
structure Way where
  start : Nat
  classes : Nat
  goal : Nat

/-- What an element in the state `start` whose classes became `own` notes. -/
def noted (r : Rules) (start own : Nat) : Way := ⟨start, own &&& r.asked, r.state own⟩

inductive Known (r : Rules) : List Way → Prop where
  | nothing : Known r []
  | more {ways : List Way} (start own : Nat) : Known r ways → Known r (noted r start own :: ways)
  /-- A state that knows too many ways forgets all of them. -/
  | fewer {ways : List Way} (start : Nat) : Known r ways → Known r (ways.filter fun way => decide (way.start ≠ start))

theorem every_way_is_right (r : Rules) (ways : List Way) (known : Known r ways) : ∀ way, way ∈ ways → way.goal = r.next way.classes := by
  induction known with
  | nothing => intro way h; cases h
  | more start own _ ih =>
    intro way h
    cases List.mem_cons.mp h with
    | inl same => subst same; rfl
    | inr h => exact ih way h
  | fewer start _ ih =>
    intro way h
    exact ih way (List.mem_filter.mp h).1

/-- A way that is known for the classes of an element leads to the state it gets by a look at the rules. -/
theorem a_known_way_leads_where_the_classes_do (r : Rules) (ways : List Way) (known : Known r ways) (own : Nat) (way : Way)
    (is_there : way ∈ ways) (same : way.classes = own &&& r.asked) : way.goal = r.state own := by
  rw [every_way_is_right r ways known way is_there, same]
  rfl

end FerroLean.Src.FerroUIBase.StyleWays
