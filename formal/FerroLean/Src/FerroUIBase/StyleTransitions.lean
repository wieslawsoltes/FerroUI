/-!
  # FerroLean.Src.FerroUIBase.StyleTransitions

  The entries of the transitions of an element stay in its store and give their property a value only while they run (`property_store/transitions.rs`). The
  laws say that a run which begins or ends needs no look at what else gives the property a value: the value is the one that the look would find.
-/

namespace FerroLean.Src.FerroUIBase.StyleTransitions

/-- What a look at a property finds: the value of the first animation that has one, from the strongest on, and without one the base value. An animation that
rests, or whose binding gave nothing yet, has none. -/
def look (animations : List (Option Int)) (base : Int) : Int := (animations.findSome? id).getD base

theorem all_at_rest (animations : List (Option Int)) (rest : ∀ a ∈ animations, a = none) : animations.findSome? id = none := by
  rw [List.findSome?_eq_none_iff]
  intro a member
  exact rest a member

/-- A transition at rest is as if it were not in the store (`ValueFrameBase::is_idle`, `ValueFrame::has_say_in`). -/
theorem one_at_rest_counts_as_absent (stronger weaker : List (Option Int)) (base : Int) :
    look (stronger ++ none :: weaker) base = look (stronger ++ weaker) base := by
  simp [look, List.findSome?_append]

/-- A transition begins where no stronger animation of the property runs: its value is the value, whatever is under it. -/
theorem it_begins_with_its_value (stronger weaker : List (Option Int)) (value base : Int) (rest : ∀ a ∈ stronger, a = none) :
    look (stronger ++ some value :: weaker) base = value := by
  simp [look, List.findSome?_append, all_at_rest stronger rest]

/-- It ends where no other animation of the property runs: the base value is the value. -/
theorem it_ends_with_the_base_value (stronger weaker : List (Option Int)) (base : Int) (rest : ∀ a ∈ stronger ++ weaker, a = none) :
    look (stronger ++ none :: weaker) base = base := by
  rw [one_at_rest_counts_as_absent]
  simp [look, all_at_rest (stronger ++ weaker) rest]

/-- Under another animation that runs nobody hears of what it does. -/
theorem under_another_it_is_silent (stronger weaker : List (Option Int)) (before after : Option Int) (base : Int)
    (other : ∃ a ∈ stronger, a ≠ none) : look (stronger ++ before :: weaker) base = look (stronger ++ after :: weaker) base := by
  obtain ⟨a, member, runs⟩ := other
  have found : ∃ value, stronger.findSome? id = some value := by
    cases result : stronger.findSome? id with
    | some value => exact ⟨value, rfl⟩
    | none => exact absurd (List.findSome?_eq_none_iff.mp result a member) runs
  obtain ⟨value, found⟩ := found
  simp [look, List.findSome?_append, found]

/-- What comes under an animation that runs changes the base value alone: the animation is not asked for its value again (`EffectiveValueDyn::begin_base`). -/
theorem what_comes_under_it_is_the_base_value_alone (animations : List (Option Int)) (before after : Int) (runs : ∃ a ∈ animations, a ≠ none) :
    look animations before = look animations after := by
  obtain ⟨a, member, runs⟩ := runs
  cases result : animations.findSome? id with
  | some value => simp [look, result]
  | none => exact absurd (List.findSome?_eq_none_iff.mp result a member) runs

/-- So a stronger one that begins again under the same place gives another answer than a look: it takes the place of the strongest first. -/
theorem one_that_begins_under_another_has_to_move :
    ∃ (stronger : List (Option Int)) (value base : Int), look (stronger ++ [some value]) base ≠ value :=
  ⟨[some 1], 2, 0, by decide⟩

end FerroLean.Src.FerroUIBase.StyleTransitions
