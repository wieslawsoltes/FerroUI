/-!
  # FerroLean.Src.FerroUICompositor.MovedPixels

  Why the pixels of a visual that only moved can be copied
  (`src/FerroUI.Compositor/server/server_composition_visual/moves.rs`).

  1. `a_moved_picture_is_one_drawn_whole`: `Area::drawn_again`. A pixel shows what stands still at its place, behind the
     visual and over it, and the drawing of the visual there. The strip that came into view is drawn, with what changed
     below the visual, what changed beside it, that where the copy puts it, and what stands still and is not the same
     at both places. Then every pixel of the rectangle is one of a frame that is drawn whole.
  2. `one_color_is_uneven_only_where_it_ends`: `Look::even`. One color in a rectangle is another thing only where it is
     and the moved rectangle is not, or the other way round. A background that reaches over itself costs nothing.
  3. `a_drawing_is_uneven_only_in_both_places`: `Look::uneven`. Any other drawing is the same where neither its
     rectangle nor the moved one is.
-/

namespace FerroLean.Src.FerroUICompositor.MovedPixels

/-- A pixel of the target. -/
abbrev Pixel := Int × Int

/-- The place a pixel has its copy from. -/
def before (by_ : Pixel) (p : Pixel) : Pixel := (p.1 - by_.1, p.2 - by_.2)

/-- What stands still: each drawing says what it has at a pixel, or that it is not there. -/
abbrev Still (Color : Type) := List (Pixel → Option Color)

/-- What they show at a pixel, in their order. -/
def shown {Color : Type} (still : Still Color) (p : Pixel) : List (Option Color) :=
  still.map (fun drawing => drawing p)

/-- What is known of a frame after a move by whole pixels. -/
structure Moved (Color Content : Type) where
  /-- The whole pixels the visual moved by. -/
  by_ : Pixel
  /-- The rectangle whose pixels are copied. -/
  inside : Pixel → Bool
  /-- What stands still, in the last frame at each pixel and in this one. -/
  stillBefore : Pixel → List (Option Color)
  still : Still Color
  /-- The drawing of the visual, at the places of the target. -/
  contentBefore : Pixel → Content
  content : Pixel → Content
  /-- Where something changed beside the visual, and where below it, at its new place. -/
  beside : Pixel → Bool
  below : Pixel → Bool
  /-- What did not change beside it is as it was. -/
  besideStays : ∀ p, beside p = false → stillBefore p = shown still p
  /-- What did not change below it has moved with it. -/
  belowMoves : ∀ p, below p = false → content p = contentBefore (before by_ p)

variable {Color Content Shade : Type}

/-- Whether each drawing that stands still has the same at a pixel as at the place it is copied from. -/
def Moved.Even (m : Moved Color Content) (p : Pixel) : Prop :=
  ∀ drawing ∈ m.still, drawing p = drawing (before m.by_ p)

/-- The pixels of the rectangle that are drawn: the strip that came into view, what changed below the
visual, what changed beside it, that where the copy puts it, and what is not the same at both places. -/
def Moved.Drawn (m : Moved Color Content) (p : Pixel) : Prop :=
  m.inside (before m.by_ p) = false ∨ m.below p = true ∨ m.beside p = true ∨ m.beside (before m.by_ p) = true ∨ ¬ m.Even p

/-- What a whole frame shows at a pixel, and what the last one did. -/
def Moved.whole (m : Moved Color Content) (mix : List (Option Color) → Content → Shade) (p : Pixel) : Shade :=
  mix (shown m.still p) (m.content p)

def Moved.last (m : Moved Color Content) (mix : List (Option Color) → Content → Shade) (p : Pixel) : Shade :=
  mix (m.stillBefore p) (m.contentBefore p)

/-- A pixel of the rectangle after the copy and the drawing. -/
noncomputable def Moved.after (m : Moved Color Content) (mix : List (Option Color) → Content → Shade) (p : Pixel) : Shade :=
  open Classical in if m.Drawn p then m.whole mix p else m.last mix (before m.by_ p)

/-- Every pixel of the rectangle is one of a frame that is drawn whole. -/
theorem a_moved_picture_is_one_drawn_whole (m : Moved Color Content) (mix : List (Option Color) → Content → Shade) (p : Pixel) :
    m.after mix p = m.whole mix p := by
  unfold Moved.after
  split
  · rfl
  · rename_i stays
    simp only [Moved.Drawn, not_or, Bool.not_eq_true, Classical.not_not] at stays
    obtain ⟨_, below, _, beside, even⟩ := stays
    have same : shown m.still p = shown m.still (before m.by_ p) := List.map_congr_left even
    simp only [Moved.last, Moved.whole, m.belowMoves p below, m.besideStays _ beside, same]

/-- A rectangle of whole pixels, and whether a pixel is in it. -/
structure Rect where
  left : Int
  top : Int
  right : Int
  bottom : Int

def Rect.has (r : Rect) (p : Pixel) : Bool :=
  decide (r.left ≤ p.1 ∧ p.1 < r.right ∧ r.top ≤ p.2 ∧ p.2 < r.bottom)

def Rect.moved (r : Rect) (by_ : Pixel) : Rect :=
  ⟨r.left + by_.1, r.top + by_.2, r.right + by_.1, r.bottom + by_.2⟩

theorem has_moved (r : Rect) (by_ p : Pixel) : (r.moved by_).has p = r.has (before by_ p) := by
  unfold Rect.has Rect.moved before
  apply decide_eq_decide.mpr
  constructor <;> (rintro ⟨a, b, c, d⟩; refine ⟨?_, ?_, ?_, ?_⟩ <;> simp only at * <;> omega)

/-- One color in a rectangle is another thing only where the rectangle is and the moved one is not, or
the moved one is and it is not: a background that reaches over itself costs nothing. -/
theorem one_color_is_uneven_only_where_it_ends (r : Rect) (by_ : Pixel) (color : Color) (p : Pixel)
    (first : (r.has p && !(r.moved by_).has p) = false) (second : ((r.moved by_).has p && !r.has p) = false) :
    (if r.has p then some color else none) = (if r.has (before by_ p) then some color else none) := by
  rw [has_moved] at first second
  cases here : r.has p <;> cases there : r.has (before by_ p) <;> simp_all

/-- Any other drawing is the same where neither its rectangle nor the moved one is. -/
theorem a_drawing_is_uneven_only_in_both_places (r : Rect) (by_ : Pixel) (drawing : Pixel → Option Color)
    (within : ∀ p, r.has p = false → drawing p = none) (p : Pixel)
    (here : r.has p = false) (there : (r.moved by_).has p = false) : drawing p = drawing (before by_ p) := by
  rw [has_moved] at there
  rw [within p here, within _ there]

end FerroLean.Src.FerroUICompositor.MovedPixels
