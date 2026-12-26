/-!
  # FerroLean.Src.FerroUICompositor.ChangedPlaces

  Why a frame that is drawn only where it changed shows the whole new picture
  (`src/FerroUI.Compositor/server/dirty_rects/changed_places.rs`).

  1. `the_union_keeps_every_pixel`: `Place::union`. A rectangle that takes the place of two holds what either held, so
     joining rectangles loses no change.
  2. `joined_places_cover_what_they_covered`: `join_few`, `join`. However the places of a frame are joined, a pixel in
     one of them is in one afterwards.
  3. `places_that_cover_the_change_give_the_new_picture`: each rectangle is clipped, cleared and drawn completely by
     itself. When every pixel that differs is in one of them, the picture afterwards is the new one.
  4. `the_order_of_the_places_changes_nothing`: rectangles that hold the same pixels give the same picture in any
     order, those of the cells from top to bottom like the first ones in the order they came in.
-/

namespace FerroLean.Src.FerroUICompositor.ChangedPlaces

/-- A rectangle of whole pixels, without its right and its bottom edge. -/
structure Place where
  left : Int
  top : Int
  right : Int
  bottom : Int

def Place.has (place : Place) (x y : Int) : Prop :=
  place.left ≤ x ∧ x < place.right ∧ place.top ≤ y ∧ y < place.bottom

def Place.union (a b : Place) : Place :=
  ⟨min a.left b.left, min a.top b.top, max a.right b.right, max a.bottom b.bottom⟩

theorem the_union_keeps_every_pixel (a b : Place) (x y : Int) (h : a.has x y ∨ b.has x y) : (a.union b).has x y := by
  simp only [Place.has, Place.union] at *
  omega

/-- Whether a pixel is in one of the places. -/
def Covered (places : List Place) (x y : Int) : Prop := ∃ place ∈ places, place.has x y

/-- What joining two of the places does to them, wherever the two are and wherever the new one is put. -/
inductive Joined : List Place → List Place → Prop
  | same (places) : Joined places places
  | two (a b : Place) (rest before after : List Place) (h : ∀ place ∈ rest, place ∈ before ++ after)
      (later : List Place) (next : Joined (before ++ a.union b :: after) later) (places : List Place)
      (all : ∀ place ∈ places, place = a ∨ place = b ∨ place ∈ rest) : Joined places later

theorem joined_places_cover_what_they_covered {places later : List Place} (h : Joined places later) (x y : Int)
    (covered : Covered places x y) : Covered later x y := by
  induction h with
  | same => exact covered
  | two a b rest before after inRest later _ places all ih =>
    apply ih
    obtain ⟨place, isOne, has⟩ := covered
    have union : place = a ∨ place = b → Covered (before ++ a.union b :: after) x y := fun one =>
      ⟨a.union b, by simp, the_union_keeps_every_pixel a b x y (by rcases one with rfl | rfl <;> simp [has])⟩
    rcases all place isOne with one | one | one
    · exact union (Or.inl one)
    · exact union (Or.inr one)
    · refine ⟨place, ?_, has⟩
      have := inRest place one
      simp only [List.mem_append, List.mem_cons] at *
      rcases this with this | this
      · exact Or.inl this
      · exact Or.inr (Or.inr this)

variable {Pixel Color : Type}

open Classical in
/-- The picture after the frame drew each of the areas: under a clip that is the area nothing is left of the picture
    before, and every pixel in it is that of the new one. -/
noncomputable def drawn (new : Pixel → Color) : List (Pixel → Prop) → (Pixel → Color) → Pixel → Color
  | [], picture => picture
  | area :: rest, picture => drawn new rest (fun p => if area p then new p else picture p)

open Classical in
theorem a_pixel_of_a_drawn_frame (new : Pixel → Color) (areas : List (Pixel → Prop)) (picture : Pixel → Color)
    (p : Pixel) : ((∃ area ∈ areas, area p) → drawn new areas picture p = new p)
      ∧ ((¬ ∃ area ∈ areas, area p) → drawn new areas picture p = picture p) := by
  induction areas generalizing picture with
  | nil => simp [drawn]
  | cons area rest ih =>
    have next := ih (fun p => if area p then new p else picture p)
    by_cases later : ∃ other ∈ rest, other p
    · refine ⟨fun _ => next.1 later, fun none => absurd ?_ none⟩
      obtain ⟨other, isOne, has⟩ := later
      exact ⟨other, List.mem_cons_of_mem _ isOne, has⟩
    · have value := next.2 later
      by_cases here : area p
      · refine ⟨fun _ => ?_, fun none => absurd ⟨area, List.mem_cons_self, here⟩ none⟩
        simpa [drawn, here] using value
      · refine ⟨fun some => ?_, fun _ => by simpa [drawn, here] using value⟩
        obtain ⟨other, isOne, has⟩ := some
        rcases List.mem_cons.mp isOne with one | one
        · exact absurd (one ▸ has) here
        · exact absurd ⟨other, one, has⟩ later

theorem places_that_cover_the_change_give_the_new_picture (new picture : Pixel → Color)
    (areas : List (Pixel → Prop)) (h : ∀ p, picture p ≠ new p → ∃ area ∈ areas, area p) : drawn new areas picture = new := by
  funext p
  by_cases covered : ∃ area ∈ areas, area p
  · exact (a_pixel_of_a_drawn_frame new areas picture p).1 covered
  · rw [(a_pixel_of_a_drawn_frame new areas picture p).2 covered]
    exact Classical.byContradiction fun differs => covered (h p differs)

theorem the_order_of_the_places_changes_nothing (new picture : Pixel → Color) (one other : List (Pixel → Prop))
    (h : ∀ p, (∃ area ∈ one, area p) ↔ ∃ area ∈ other, area p) :
    drawn new one picture = drawn new other picture := by
  funext p
  by_cases covered : ∃ area ∈ one, area p
  · rw [(a_pixel_of_a_drawn_frame new one picture p).1 covered,
      (a_pixel_of_a_drawn_frame new other picture p).1 ((h p).mp covered)]
  · rw [(a_pixel_of_a_drawn_frame new one picture p).2 covered,
      (a_pixel_of_a_drawn_frame new other picture p).2 (fun some => covered ((h p).mpr some))]

end FerroLean.Src.FerroUICompositor.ChangedPlaces
