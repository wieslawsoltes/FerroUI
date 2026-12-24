/-!
  # FerroLean.Src.FerroUIBase.KeptLines

  Why a paragraph keeps the lines before and after an edit (`src/FerroUI.Base/media/text_formatting/kept_lines.rs`).

  A line is made from the text from its start on, looks at so much of it, and says where the next one starts. Nothing
  else is asked of how lines are made, so the laws hold for every rule of line breaks that looks at a part of the text.

  1. `lines_before_a_change_are_the_lines_again`: `lines_before`. Lines that look at nothing from the change on are the
     lines of the new text.
  2. `lines_after_a_change_are_the_lines_again`: `Part::line_at`. From the first line on that starts where an old one
     started, with the same text from there on, all lines are the old ones, moved by as much as the text.
-/

namespace FerroLean.Src.FerroUIBase.KeptLines

/-- How the lines of a paragraph are made. -/
structure Formatter (Char Line : Type) where
  /-- The line at the start of a text. -/
  line : (Nat → Char) → Line
  length : Line → Nat
  /-- How many characters the line follows from. -/
  reach : Line → Nat
  follows : ∀ text other, (∀ i, i < reach (line text) → text i = other i) → line text = line other

variable {Char Line : Type}

/-- `count` lines of a text, the first of them at `start`. -/
def Formatter.lines (f : Formatter Char Line) (text : Nat → Char) : Nat → Nat → List Line
  | _, 0 => []
  | start, count + 1 =>
    let line := f.line fun i => text (start + i)
    line :: f.lines text (start + f.length line) count

/-- Whether each of these lines looks at characters before `change` only. -/
def Formatter.areBefore (f : Formatter Char Line) (text : Nat → Char) (change : Nat) : Nat → Nat → Prop
  | _, 0 => True
  | start, count + 1 =>
    let line := f.line fun i => text (start + i)
    start + f.reach line ≤ change ∧ f.areBefore text change (start + f.length line) count

theorem lines_before_a_change_are_the_lines_again (f : Formatter Char Line) (text new : Nat → Char) (change : Nat)
    (same : ∀ i, i < change → text i = new i) (count start : Nat) (h : f.areBefore text change start count) :
    f.lines new start count = f.lines text start count := by
  induction count generalizing start with
  | zero => rfl
  | succ count ih =>
    obtain ⟨looks, rest⟩ := h
    have line : f.line (fun i => text (start + i)) = f.line fun i => new (start + i) :=
      f.follows _ _ fun i inside => same _ (by omega)
    simp only [Formatter.lines, ← line, ih _ rest]

theorem lines_after_a_change_are_the_lines_again (f : Formatter Char Line) (text new : Nat → Char) (count : Nat)
    (start moved : Nat) (same : ∀ i, text (start + i) = new (moved + i)) :
    f.lines new moved count = f.lines text start count := by
  induction count generalizing start moved with
  | zero => rfl
  | succ count ih =>
    have line : (fun i => new (moved + i)) = fun i => text (start + i) := funext fun i => (same i).symm
    simp only [Formatter.lines, line]
    rw [ih (start + f.length (f.line fun i => text (start + i))) (moved + f.length (f.line fun i => text (start + i)))]
    intro i
    rw [Nat.add_assoc, Nat.add_assoc]
    exact same _

end FerroLean.Src.FerroUIBase.KeptLines
