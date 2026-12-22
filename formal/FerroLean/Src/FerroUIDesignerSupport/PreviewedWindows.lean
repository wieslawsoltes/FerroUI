/-!
  # FerroLean.Src.FerroUIDesignerSupport.PreviewedWindows

  The window of a previewed document. A document that loads has a new window, and the one before it is closed (`remote_designer_entry_point.rs`);
  one that does not leaves the last one as it is. A window goes by the size of its content where the document gives it none, unless the document says
  how it is sized (`previewed_window.rs`).
-/

namespace FerroLean.Src.FerroUIDesignerSupport.PreviewedWindows

structure Previewer where
  window : Option Nat := none
  closed : List Nat := []

/-- A document: the window it has, none where it does not load. -/
def shown (s : Previewer) : Option Nat → Previewer
  | none => s
  | some window => { window := some window, closed := s.window.toList ++ s.closed }

def run (documents : List (Option Nat)) : Previewer := documents.foldl shown {}

/-- A document with an error leaves the last preview there is. -/
theorem one_that_fails_keeps_the_last (s : Previewer) : shown s none = s := rfl

/-- All windows there were are closed but the last one, each once and in order. -/
theorem all_but_the_last_are_closed (documents : List (Option Nat)) :
    (run documents).closed.reverse ++ (run documents).window.toList = documents.filterMap id := by
  suffices all : ∀ s : Previewer, (documents.foldl shown s).closed.reverse ++ (documents.foldl shown s).window.toList
      = s.closed.reverse ++ s.window.toList ++ documents.filterMap id by
    have is := all {}
    simpa [run] using is
  induction documents with
  | nil => intro s; simp
  | cons document rest ih =>
    intro s
    rw [List.foldl_cons, ih]
    cases document with
    | none => simp [shown]
    | some window => cases h : s.window <;> simp [shown, h]

/-- Whether a window goes by its content in width and in height: `was` before, and the size the document gives. -/
def sized (isSaid : Bool) (was : Bool × Bool) (width height : Option Nat) : Bool × Bool :=
  if isSaid then was else (was.1 || width.isNone, was.2 || height.isNone)

theorem what_the_document_says_stays (was : Bool × Bool) (width height : Option Nat) : sized true was width height = was := rfl

/-- In each direction a window has a size: that of the document, or that of its content. -/
theorem each_direction_has_a_size (was : Bool × Bool) (width height : Option Nat) :
    (width = none → (sized false was width height).1 = true) ∧ (height = none → (sized false was width height).2 = true) := by
  cases width <;> cases height <;> simp [sized]

/-- A size of the document is not that of the content. -/
theorem a_given_size_stays (width : Nat) (height : Option Nat) : (sized false (false, false) (some width) height).1 = false := rfl

end FerroLean.Src.FerroUIDesignerSupport.PreviewedWindows
