/-!
  # FerroUI.VisualBasic.Runtime: the places of elements

  The model of `Array::place` in `array.rs`. A dimension is the index, counted from its lowest one, and
  its number of indexes.
-/

namespace FerroLean.Src.VisualBasic.FerroUIVisualBasicRuntime.Arrays

/-- `Array::place`: the first index counts the fastest. -/
def place : List (Nat × Nat) → Nat
  | [] => 0
  | (at_, count) :: rest => at_ + count * place rest

/-- The number of all elements. -/
def size : List (Nat × Nat) → Nat
  | [] => 1
  | (_, count) :: rest => count * size rest

/-- The same place as the loop of the source finds it, with the steps of the dimensions. -/
def placeWith (sum step : Nat) : List (Nat × Nat) → Nat
  | [] => sum
  | (at_, count) :: rest => placeWith (sum + at_ * step) (step * count) rest

/-- `Array::place`: the loop gives the place of the model. -/
theorem basic_array_loop_finds_the_place (indexes : List (Nat × Nat)) (sum step : Nat) :
    placeWith sum step indexes = sum + step * place indexes := by
  induction indexes generalizing sum step with
  | nil => simp [placeWith, place]
  | cons first rest ih =>
    obtain ⟨at_, count⟩ := first
    simp only [placeWith, place, ih, Nat.mul_add, Nat.mul_assoc, Nat.mul_comm at_ step]
    omega

/-- `Array::place`: an element with indexes that are in their dimensions is one of the array. -/
theorem basic_array_place_is_inside (indexes : List (Nat × Nat)) (h : ∀ one ∈ indexes, one.1 < one.2) :
    place indexes < size indexes := by
  induction indexes with
  | nil => simp [place, size]
  | cons first rest ih =>
    obtain ⟨at_, count⟩ := first
    have h_first : at_ < count := h (at_, count) (by simp)
    have h_rest := ih (fun one m => h one (by simp [m]))
    have h_mul : count * (place rest + 1) ≤ count * size rest := Nat.mul_le_mul_left count h_rest
    simp only [place, size]
    rw [Nat.mul_add] at h_mul
    omega

/-- `Array::place`: no two elements of an array share a place. -/
theorem basic_array_places_differ (counts a b : List Nat) (h_a : a.length = counts.length)
    (h_b : b.length = counts.length) (i_a : ∀ one ∈ a.zip counts, one.1 < one.2)
    (i_b : ∀ one ∈ b.zip counts, one.1 < one.2) (h : place (a.zip counts) = place (b.zip counts)) : a = b := by
  induction counts generalizing a b with
  | nil => rw [List.eq_nil_of_length_eq_zero h_a, List.eq_nil_of_length_eq_zero h_b]
  | cons count counts ih =>
    cases a with
    | nil => simp at h_a
    | cons x a =>
      cases b with
      | nil => simp at h_b
      | cons y b =>
        simp only [List.zip_cons_cons, place] at h i_a i_b
        have h_x : x < count := i_a (x, count) (by simp)
        have h_y : y < count := i_b (y, count) (by simp)
        have h_first : x = y := by
          have h_mod := congrArg (· % count) h
          simpa [Nat.add_mul_mod_self_left, Nat.mod_eq_of_lt h_x, Nat.mod_eq_of_lt h_y] using h_mod
        subst h_first
        have h_rest : place (a.zip counts) = place (b.zip counts) :=
          Nat.eq_of_mul_eq_mul_left (by omega : 0 < count) (by omega)
        rw [ih a b (by simpa using h_a) (by simpa using h_b) (fun one m => i_a one (by simp [m]))
          (fun one m => i_b one (by simp [m])) h_rest]

end FerroLean.Src.VisualBasic.FerroUIVisualBasicRuntime.Arrays
