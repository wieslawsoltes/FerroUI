/-!
  # FerroLean.Src.FerroUIControls.SystemBackdropTheme

  The theme a system backdrop is drawn in (`SystemBackdrop::follow_theme`).
-/

namespace FerroLean.Src.FerroUIControls.SystemBackdropTheme

/-- The theme of each element: whether it is dark. -/
abbrev Themes := Nat → Bool

/-- The element `changed` has the theme `dark` from now on. -/
def Themes.changeTo (themes : Themes) (changed : Nat) (dark : Bool) : Themes :=
  fun element => if element = changed then dark else themes element

/-- What a backdrop knows of its theme: the element it comes from, and the theme. -/
structure Entry where
  source : Nat
  dark : Bool

/-- `follow_theme`: the theme of the element, now and after each change of it. -/
def follow (themes : Themes) (element : Nat) : Entry := ⟨element, themes element⟩

/-- A change is heard by the backdrops of the element that changed. -/
def Entry.hears (entry : Entry) (changed : Nat) (dark : Bool) : Entry :=
  if changed = entry.source then { entry with dark := dark } else entry

/-- The themes and the entry after a list of changes. -/
def after : List (Nat × Bool) → Themes × Entry → Themes × Entry
  | [], state => state
  | (changed, dark) :: rest, (themes, entry) =>
    after rest (themes.changeTo changed dark, entry.hears changed dark)

/-- A backdrop is drawn in the theme of its own element after any changes of any elements, those of
    the window included. -/
theorem a_backdrop_has_the_theme_of_its_element (changes : List (Nat × Bool)) :
    ∀ (themes : Themes) (entry : Entry), entry.dark = themes entry.source →
      (after changes (themes, entry)).2.source = entry.source ∧
      (after changes (themes, entry)).2.dark = (after changes (themes, entry)).1 entry.source := by
  induction changes with
  | nil => intro themes entry same; exact ⟨rfl, same⟩
  | cons change rest step =>
    intro themes entry same
    obtain ⟨changed, dark⟩ := change
    have source : (entry.hears changed dark).source = entry.source := by
      unfold Entry.hears; split <;> rfl
    have kept : (entry.hears changed dark).dark =
        themes.changeTo changed dark (entry.hears changed dark).source := by
      rw [source]
      unfold Entry.hears Themes.changeTo
      by_cases own : changed = entry.source
      · simp [own]
      · simp [own, Ne.symm own, same]
    have rest' := step (themes.changeTo changed dark) (entry.hears changed dark) kept
    rw [source] at rest'
    exact rest'

/-- The theme of a backdrop that begins to follow an element is that of the element. -/
theorem a_backdrop_starts_with_the_theme_of_its_element (themes : Themes) (element : Nat) :
    (follow themes element).dark = themes (follow themes element).source := rfl

end FerroLean.Src.FerroUIControls.SystemBackdropTheme
