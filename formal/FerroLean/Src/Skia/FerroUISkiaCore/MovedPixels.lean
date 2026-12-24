/-!
  # FerroLean.Src.Skia.FerroUISkiaCore.MovedPixels

  The pixels a layer of Skia moves by a copy (`move_pixels_by_copy`,
  `src/Skia/FerroUI.Skia.Core/surface_render_target.rs`): all rectangles are copied before the first copy is
  drawn, and each copy is drawn at its new place inside of the part that is kept.

  1. `the_clip_is_what_is_kept`: the clip of a copy (`MovedPixels::kept`) has the pixels of the rectangle whose
     place before was in it, too, and no others: the copy has every pixel that is drawn of it.
  2. `a_kept_pixel_is_the_one_that_was_there`: rectangles that do not overlap do not see each other's copies, in
     any order.
  3. `other_pixels_stay`: what is in no kept part is not drawn on.
-/

namespace FerroLean.Src.Skia.FerroUISkiaCore.MovedPixels

/-- A pixel of the layer. -/
abbrev Pixel := Int × Int

/-- A rectangle of whole pixels. -/
structure Rect where
  left : Int
  top : Int
  right : Int
  bottom : Int

def Rect.has (r : Rect) (p : Pixel) : Bool :=
  decide (r.left ≤ p.1 ∧ p.1 < r.right ∧ r.top ≤ p.2 ∧ p.2 < r.bottom)

/-- `MovedPixels`. -/
structure Move where
  area : Rect
  by_ : Pixel

/-- The place a pixel has its copy from. -/
def Move.before (m : Move) (p : Pixel) : Pixel := (p.1 - m.by_.1, p.2 - m.by_.2)

/-- `MovedPixels::kept`. -/
def Move.kept (m : Move) : Rect :=
  ⟨max m.area.left (m.area.left + m.by_.1), max m.area.top (m.area.top + m.by_.2),
   min m.area.right (m.area.right + m.by_.1), min m.area.bottom (m.area.bottom + m.by_.2)⟩

/-- The clip of a copy has the pixels of the rectangle that come from inside of it, and no others. -/
theorem the_clip_is_what_is_kept (m : Move) (p : Pixel) :
    m.kept.has p = (m.area.has p && m.area.has (m.before p)) := by
  unfold Move.kept Move.before Rect.has
  rw [← Bool.decide_and]
  apply decide_eq_decide.mpr
  constructor
  · rintro ⟨a, b, c, d⟩
    simp only at *
    omega
  · rintro ⟨⟨a, b, c, d⟩, e, f, g, h⟩
    simp only at *
    omega

/-- One copy drawn: it is of the layer as it was before any was. -/
def Move.draw {Color : Type} (old now : Pixel → Color) (m : Move) (p : Pixel) : Color :=
  if m.kept.has p then old (m.before p) else now p

/-- The layer after all of them. -/
def drawn {Color : Type} (old now : Pixel → Color) (moves : List Move) : Pixel → Color :=
  moves.foldl (fun now m => m.draw old now) now

/-- What is in no kept part is not drawn on. -/
theorem other_pixels_stay {Color : Type} (old : Pixel → Color) (moves : List Move) (now : Pixel → Color) (p : Pixel)
    (out : ∀ m ∈ moves, m.kept.has p = false) : drawn old now moves p = now p := by
  induction moves generalizing now with
  | nil => rfl
  | cons first rest ih =>
    have here := out first List.mem_cons_self
    have there : drawn old (first.draw old now) rest p = first.draw old now p :=
      ih (first.draw old now) (fun m inRest => out m (List.mem_cons_of_mem _ inRest))
    show drawn old (first.draw old now) rest p = now p
    rw [there, Move.draw, here]
    rfl

/-- A pixel of a kept part is the one that was at its place before the move, whatever the other moves are. -/
theorem a_kept_pixel_is_the_one_that_was_there {Color : Type} (old : Pixel → Color) (moves : List Move)
    (now : Pixel → Color) (apart : moves.Pairwise (fun a b => ∀ p, a.area.has p = true → b.area.has p = false))
    (m : Move) (isOne : m ∈ moves) (p : Pixel) (kept : m.kept.has p = true) :
    drawn old now moves p = old (m.before p) := by
  induction moves generalizing now with
  | nil => cases isOne
  | cons first rest ih =>
    obtain ⟨fromFirst, restApart⟩ := List.pairwise_cons.mp apart
    show drawn old (first.draw old now) rest p = old (m.before p)
    rcases List.mem_cons.mp isOne with same | inRest
    · subst same
      have inArea : m.area.has p = true := by
        rw [the_clip_is_what_is_kept, Bool.and_eq_true] at kept
        exact kept.1
      rw [other_pixels_stay old rest _ p (fun other inRest => by
        rw [the_clip_is_what_is_kept, fromFirst other inRest p inArea, Bool.false_and])]
      rw [Move.draw, kept]
      rfl
    · exact ih (first.draw old now) restApart inRest

end FerroLean.Src.Skia.FerroUISkiaCore.MovedPixels
