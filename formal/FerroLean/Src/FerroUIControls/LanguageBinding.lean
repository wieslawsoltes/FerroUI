/-!
  # FerroLean.Src.FerroUIControls.LanguageBinding

  What a binding of another language is told by the controls (`src/FerroUI.Controls/language_binding.rs`): a change of a selection by the
  indexes that joined it and those that left it, never by a list of what is selected; and by a content presenter that looks for a template
  what it has (`language_binding/content.rs`), which only the templates asked for that presenter find.
-/

namespace FerroLean.Src.FerroUIControls.LanguageBinding

/-- Which indexes are selected. -/
abbrev Selection := Nat → Bool

def joined (before after : Selection) : Selection := fun i => after i && !before i

def left (before after : Selection) : Selection := fun i => before i && !after i

/-- What a binding makes of the selection it knows and of what it is told. -/
def told (known joined left : Selection) : Selection := fun i => (known i && !left i) || joined i

/-- A binding that hears every change has the selection of FerroUI without asking for it. -/
theorem what_is_told_makes_the_new_selection (before after : Selection) : told before (joined before after) (left before after) = after := by
  funext i
  simp only [told, joined, left]
  cases before i <;> cases after i <;> rfl

/-- No index joins and leaves with the same change, so the order in which a binding takes them is all the same. -/
theorem none_joins_and_leaves (before after : Selection) (i : Nat) : (joined before after i && left before after i) = false := by
  simp only [joined, left]
  cases before i <;> cases after i <;> rfl

/-- A change that changes nothing tells nothing. -/
theorem the_same_selection_tells_nothing (s : Selection) (i : Nat) : (joined s s i || left s s i) = false := by
  simp only [joined, left]
  cases s i <;> rfl

/-- What the templates do that a presenter asks, one after the other. -/
inductive Asked where
  | nobody
  /-- One takes the search and gives it back: it does not match. -/
  | refuses (rest : Asked)
  /-- One takes the search and builds. What it builds has a presenter of its own, which asks others meanwhile. -/
  | builds (presenter : Nat) (inner rest : Asked)

/-- The presenters inside of what is built. -/
def Asked.inside : Asked → List Nat
  | .nobody => []
  | .refuses rest => rest.inside
  | .builds presenter inner rest => presenter :: (inner.inside ++ rest.inside)

/-- What each of them finds in `SEARCH`, where the presenter that asks has put `slot`. A search inside puts its own there and gives the one
    before back at its end: after a template that builds has taken it, that is none. -/
def found : Asked → Option Nat → List (Option Nat)
  | .nobody, _ => []
  | .refuses rest, slot => slot :: found rest slot
  | .builds presenter inner rest, slot => slot :: (found inner (some presenter) ++ found rest none)

/-- The template that is asked after one that refused finds the same. -/
theorem the_next_one_finds_the_same (rest : Asked) (slot : Option Nat) : found (.refuses rest) slot = slot :: found rest slot := rfl

/-- What is built for a presenter, and all that is built in it, never finds the search of that presenter or of one around it. -/
theorem nobody_else_finds_it (presenter : Nat) :
    ∀ (asked : Asked) (slot : Option Nat), presenter ∉ asked.inside → slot ≠ some presenter → some presenter ∉ found asked slot := by
  intro asked
  induction asked with
  | nobody => intro slot _ _ h; cases h
  | refuses rest ih =>
    intro slot out other h
    rcases List.mem_cons.mp h with same | later
    · exact other same.symm
    · exact ih slot out other later
  | builds inner_ inner rest ihi ihr =>
    intro slot out other h
    simp only [Asked.inside, List.mem_cons, List.mem_append, not_or] at out
    rcases List.mem_cons.mp h with same | later
    · exact other same.symm
    · rcases List.mem_append.mp later with deep | after
      · exact ihi (some inner_) out.2.1 (fun e => out.1 (Option.some.inj e).symm) deep
      · exact ihr none out.2.2 (by simp) after

end FerroLean.Src.FerroUIControls.LanguageBinding
