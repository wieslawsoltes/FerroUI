/-!
  # FerroLean.Src.FerroUIBase.WalkedPlaces

  Why one walk of the scene can draw into many rectangles
  (`src/FerroUI.Base/rendering/composition/server/dirty_rects/places.rs`).

  1. `what_is_left_of_a_rectangle`: `cut`. The pieces hold the pixels of the rectangle that are not in the other one,
     and no others.
  2. `no_two_pieces_have_a_pixel_in_common`: `cut`. So the rectangles of a frame, each without what is in one before
     it, hold every pixel once.
  3. `a_walk_for_all_of_them_draws_each_pixel_as_a_whole_frame_does`: `InPlaces::draw`. Each drawing is drawn in each
     rectangle it touches, in the order of the scene. Where no two of them have a pixel in common, every pixel of
     them gets the drawings a whole frame has there, once and in the same order, and no other pixel changes.
-/

namespace FerroLean.Src.FerroUIBase.WalkedPlaces

/-- A rectangle of whole pixels, without its right and its bottom edge. -/
structure Place where
  left : Int
  top : Int
  right : Int
  bottom : Int

def Place.has (place : Place) (x y : Int) : Prop :=
  place.left ≤ x ∧ x < place.right ∧ place.top ≤ y ∧ y < place.bottom

def Place.meets (a b : Place) : Prop := a.left < b.right ∧ b.left < a.right ∧ a.top < b.bottom ∧ b.top < a.bottom

instance (a b : Place) : Decidable (a.meets b) := by unfold Place.meets; infer_instance

/-- What of `rect` is not in `other`: above it, on its left, on its right and below it. -/
def cut (rect other : Place) : List Place :=
  if rect.meets other then
    let top := max rect.top other.top
    let bottom := min rect.bottom other.bottom
    (if rect.top < top then [{ rect with bottom := top }] else [])
      ++ (if rect.left < other.left then [{ rect with top := top, bottom := bottom, right := other.left }] else [])
      ++ (if other.right < rect.right then [{ rect with top := top, bottom := bottom, left := other.right }] else [])
      ++ (if bottom < rect.bottom then [{ rect with top := bottom }] else [])
  else [rect]

theorem what_is_left_of_a_rectangle (rect other : Place) (x y : Int) :
    (∃ piece ∈ cut rect other, piece.has x y) ↔ rect.has x y ∧ ¬ other.has x y := by
  unfold cut
  by_cases meet : rect.meets other
  · simp only [meet, ite_true, List.mem_append]
    simp only [Place.meets, Place.has] at *
    constructor
    · rintro ⟨piece, ((isOne | isOne) | isOne) | isOne, has⟩ <;> split at isOne <;>
        simp only [List.mem_singleton, List.not_mem_nil] at isOne <;> subst isOne <;> simp only at has <;> omega
    · intro has
      by_cases above : y < max rect.top other.top
      · exact ⟨{ rect with bottom := max rect.top other.top },
          Or.inl (Or.inl (Or.inl (by rw [ite_eq_left (by omega)]; exact List.mem_singleton.mpr rfl))), by simp only; omega⟩
      by_cases below : min rect.bottom other.bottom ≤ y
      · exact ⟨{ rect with top := min rect.bottom other.bottom },
          Or.inr (by rw [ite_eq_left (by omega)]; exact List.mem_singleton.mpr rfl), by simp only; omega⟩
      by_cases before : x < other.left
      · exact ⟨{ rect with top := max rect.top other.top, bottom := min rect.bottom other.bottom, right := other.left },
          Or.inl (Or.inl (Or.inr (by rw [ite_eq_left (by omega)]; exact List.mem_singleton.mpr rfl))), by simp only; omega⟩
      · exact ⟨{ rect with top := max rect.top other.top, bottom := min rect.bottom other.bottom, left := other.right },
          Or.inl (Or.inr (by rw [ite_eq_left (by omega)]; exact List.mem_singleton.mpr rfl)), by simp only; omega⟩
  · simp only [meet, ite_false, List.mem_singleton, exists_eq_left]
    simp only [Place.meets, Place.has] at *
    omega

theorem no_two_pieces_have_a_pixel_in_common (rect other : Place)
    (hasPixels : rect.left < rect.right ∧ rect.top < rect.bottom ∧ other.left < other.right ∧ other.top < other.bottom) :
    (cut rect other).Pairwise fun a b => ∀ x y, ¬ (a.has x y ∧ b.has x y) := by
  unfold cut
  by_cases meet : rect.meets other
  · simp only [meet, ite_true]
    simp only [Place.meets, Place.has] at *
    split <;> split <;> split <;> split <;>
      simp only [List.nil_append, List.append_nil, List.cons_append, List.pairwise_cons, List.mem_cons, List.not_mem_nil,
        List.Pairwise.nil, or_false, forall_eq_or_imp, forall_eq, false_implies, implies_true, and_true, true_and] <;>
      (try refine ⟨⟨?_, ?_, ?_⟩, ⟨?_, ?_⟩, ?_⟩) <;> (try refine ⟨⟨?_, ?_⟩, ?_⟩) <;> intros <;> omega
  · simp [meet]

variable {Pixel Color : Type}

/-- A drawing: where it is, and what it makes of the color of a pixel there. -/
structure Drawing (Pixel Color : Type) where
  has : Pixel → Prop
  paint : Pixel → Color → Color

open Classical in
/-- A drawing under a clip. -/
noncomputable def under (area : Pixel → Prop) (drawing : Drawing Pixel Color) (picture : Pixel → Color) : Pixel → Color :=
  fun p => if area p ∧ drawing.has p then drawing.paint p (picture p) else picture p

open Classical in
/-- A drawing in each of the areas it touches. -/
noncomputable def inEach (areas : List (Pixel → Prop)) (drawing : Drawing Pixel Color) (picture : Pixel → Color) :
    Pixel → Color :=
  (areas.filter fun area => decide (∃ p, area p ∧ drawing.has p)).foldl (fun picture area => under area drawing picture) picture

/-- One walk: the drawings in their order. -/
noncomputable def walked (areas : List (Pixel → Prop)) (scene : List (Drawing Pixel Color)) (picture : Pixel → Color) :
    Pixel → Color :=
  scene.foldl (fun picture drawing => inEach areas drawing picture) picture

/-- A frame that is drawn as a whole. -/
noncomputable def whole (scene : List (Drawing Pixel Color)) (picture : Pixel → Color) : Pixel → Color :=
  scene.foldl (fun picture drawing => under (fun _ => True) drawing picture) picture

theorem outside_of_them_nothing_changes (areas : List (Pixel → Prop)) (drawing : Drawing Pixel Color)
    (picture : Pixel → Color) (p : Pixel) (h : ¬ ∃ area ∈ areas, area p) : inEach areas drawing picture p = picture p := by
  unfold inEach
  induction areas generalizing picture with
  | nil => rfl
  | cons area rest ih =>
    have later : ¬ ∃ other ∈ rest, other p := fun ⟨other, isOne, has⟩ => h ⟨other, List.mem_cons_of_mem _ isOne, has⟩
    have here : ¬ area p := fun has => h ⟨area, List.mem_cons_self, has⟩
    rw [List.filter_cons]
    split
    · rw [List.foldl_cons, ih _ later]
      simp [under, here]
    · exact ih _ later

theorem in_one_of_them_it_is_drawn_once (areas : List (Pixel → Prop)) (drawing : Drawing Pixel Color)
    (picture : Pixel → Color) (p : Pixel) (apart : areas.Pairwise fun a b => ∀ p, ¬ (a p ∧ b p))
    (h : ∃ area ∈ areas, area p) : inEach areas drawing picture p = under (fun _ => True) drawing picture p := by
  induction areas generalizing picture with
  | nil => simp at h
  | cons area rest ih =>
    rw [List.pairwise_cons] at apart
    by_cases here : area p
    · have later : ¬ ∃ other ∈ rest, other p := fun ⟨other, isOne, has⟩ => apart.1 other isOne p ⟨here, has⟩
      by_cases touched : drawing.has p
      · have found : ∃ p, area p ∧ drawing.has p := ⟨p, here, touched⟩
        have next := outside_of_them_nothing_changes rest drawing (under area drawing picture) p later
        unfold inEach at *
        rw [List.filter_cons, ite_eq_left (by simpa using found), List.foldl_cons, next]
        simp [under, here, touched]
      · have next := fun picture => outside_of_them_nothing_changes rest drawing picture p later
        unfold inEach at *
        rw [List.filter_cons]
        split
        · rw [List.foldl_cons, next]
          simp [under, touched]
        · rw [next]
          simp [under, touched]
    · have later : ∃ other ∈ rest, other p := by
        obtain ⟨other, isOne, has⟩ := h
        rcases List.mem_cons.mp isOne with one | one
        · exact absurd (one ▸ has) here
        · exact ⟨other, one, has⟩
      have next := fun picture => ih picture apart.2 later
      unfold inEach at *
      rw [List.filter_cons]
      split
      · rw [List.foldl_cons, next]
        simp [under, here]
      · exact next picture

theorem a_walk_for_all_of_them_draws_each_pixel_as_a_whole_frame_does (areas : List (Pixel → Prop))
    (scene : List (Drawing Pixel Color)) (picture : Pixel → Color) (p : Pixel)
    (apart : areas.Pairwise fun a b => ∀ p, ¬ (a p ∧ b p)) :
    ((∃ area ∈ areas, area p) → walked areas scene picture p = whole scene picture p)
      ∧ ((¬ ∃ area ∈ areas, area p) → walked areas scene picture p = picture p) := by
  have same : ∀ (scene : List (Drawing Pixel Color)) (one other : Pixel → Color), one p = other p →
      whole scene one p = whole scene other p := by
    intro scene
    induction scene with
    | nil => exact fun _ _ h => h
    | cons drawing rest ih => exact fun one other h => ih _ _ (by simp only [under, h])
  constructor
  · intro covered
    induction scene generalizing picture with
    | nil => rfl
    | cons drawing rest ih =>
      have next := ih (inEach areas drawing picture)
      simp only [walked, whole, List.foldl_cons] at *
      rw [next]
      exact same rest _ _ (in_one_of_them_it_is_drawn_once areas drawing picture p apart covered)
  · intro outside
    induction scene generalizing picture with
    | nil => rfl
    | cons drawing rest ih =>
      have next := ih (inEach areas drawing picture)
      simp only [walked, List.foldl_cons] at *
      rw [next, outside_of_them_nothing_changes areas drawing picture p outside]

end FerroLean.Src.FerroUIBase.WalkedPlaces
